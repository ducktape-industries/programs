//! Mermaid code blocks drawn in the page: each source laid out once for the theme with the label
//! sizes the host measured, and each block's choice of its source or its drawing and the scale it is
//! shown at (its room's width unless zoomed, between that and its true size), while the page is open.
mod layout;
mod palette;
mod shapes;

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use view::methods::TextSize;
use view::prelude::*;

use crate::Pages;
use crate::block::Kind;

pub(crate) use layout::{Drawing, Label, Piece};
use layout::{Laid, Run, Sizes};

const UNMEASURED: &str = "the host measured fewer labels than were asked";
pub(crate) const STEP: f32 = 2.;

pub(crate) fn draws(lang: &str) -> bool {
    lang.trim().eq_ignore_ascii_case("mermaid")
}

#[derive(Clone, Debug)]
pub(crate) enum Shown {
    Measuring,
    Drawn(Rc<Drawing>),
    Failed(String),
}

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Shown::Measuring, Shown::Measuring) => true,
            (Shown::Drawn(one), Shown::Drawn(other)) => Rc::ptr_eq(one, other),
            (Shown::Failed(one), Shown::Failed(other)) => one == other,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zoom {
    pub(crate) scale: f32,
    pub(crate) fit: f32,
}

impl Zoom {
    fn of(room: f32, width: f32, chosen: Option<f32>) -> Self {
        let fit = (room / width).min(1.);
        let scale = chosen.map_or(fit, |chosen| chosen.clamp(fit, 1.));
        Self { scale, fit }
    }

    pub(crate) fn zooms(&self) -> bool {
        self.fit < 1.
    }

    pub(crate) fn shrinks(&self) -> bool {
        self.scale > self.fit
    }

    pub(crate) fn grows(&self) -> bool {
        self.scale < 1.
    }
}

type Place = (pages_contract::PageId, u64);

#[derive(Default)]
pub(crate) struct Diagrams {
    laid_for: Option<Theme>,
    sizes: Sizes,
    shown: HashMap<String, Shown>,
    sources_chosen: BTreeSet<Place>,
    rooms: HashMap<Place, f32>,
    scales: HashMap<Place, f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Diagram {
    pub(crate) source_chosen: bool,
    pub(crate) shown: Option<Shown>,
    pub(crate) zoom: Option<Zoom>,
}

fn shown_of(laid: Laid) -> Result<Shown, Vec<Run>> {
    match laid {
        Laid::Drawn(drawing) => Ok(Shown::Drawn(Rc::new(drawing))),
        Laid::Failed(why) => Ok(Shown::Failed(why)),
        Laid::Missing(runs) => Err(runs),
    }
}

impl Pages {
    fn diagram_place(&self, row: u64) -> Option<Place> {
        self.doc.as_ref().map(|doc| (doc.page.id, row))
    }

    pub(crate) fn diagram(&self, row: u64, source: &str) -> Diagram {
        let place = self.diagram_place(row);
        let diagrams = &self.diagrams;
        let shown = diagrams.shown.get(source).cloned();
        let zoom = match (&shown, place) {
            (Some(Shown::Drawn(drawing)), Some(place)) => {
                let chosen = diagrams.scales.get(&place).copied();
                let room = diagrams.rooms.get(&place);
                room.map(|room| Zoom::of(*room, drawing.width, chosen))
            }
            _ => None,
        };
        Diagram {
            source_chosen: place.is_some_and(|place| diagrams.sources_chosen.contains(&place)),
            shown,
            zoom,
        }
    }

    pub(crate) fn toggle_diagram_source(&mut self, row: u64, cx: &mut Context<Self>) {
        let Some(place) = self.diagram_place(row) else {
            return;
        };
        let chosen = &mut self.diagrams.sources_chosen;
        if !chosen.remove(&place) {
            chosen.insert(place);
        }
        cx.notify();
    }

    pub(crate) fn heard_diagram_room(&mut self, row: u64, room: f32, cx: &mut Context<Self>) {
        let Some(place) = self.diagram_place(row) else {
            return;
        };
        let source = (self.doc.as_ref())
            .and_then(|doc| doc.row(row))
            .map(|row| row.field.text());
        let drawn = |view: &Self| source.as_ref().map(|source| view.diagram(row, source));
        let was = drawn(self);
        self.diagrams.rooms.insert(place, room);
        if drawn(self) != was {
            cx.notify();
        }
    }

    pub(crate) fn zoom_diagram(&mut self, row: u64, by: f32, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let place = (doc.page.id, row);
        let Some(source) = doc.row(row).map(|row| row.field.text()) else {
            return;
        };
        let Some(zoom) = self.diagram(row, &source).zoom else {
            return;
        };
        let scale = (zoom.scale * by).clamp(zoom.fit, 1.);
        let scales = &mut self.diagrams.scales;
        match scale > zoom.fit {
            true => scales.insert(place, scale),
            false => scales.remove(&place),
        };
        cx.notify();
    }

    fn mermaid_sources(&self) -> Vec<(u64, String)> {
        let Some(doc) = &self.doc else {
            return Vec::new();
        };
        let mermaid = |id: u64| {
            let row = doc.row(id)?;
            match &row.block.kind {
                Kind::Code { lang } if draws(lang) => Some((id, row.field.text())),
                _ => None,
            }
        };
        doc.order().into_iter().filter_map(mermaid).collect()
    }

    pub(crate) fn settle_diagrams(&mut self, cx: &mut Context<Self>) {
        let theme = *cx.global::<Theme>();
        let held = self.mermaid_sources();
        let focus = self.focus;
        let diagrams = &mut self.diagrams;
        if diagrams.laid_for != Some(theme) {
            diagrams.laid_for = Some(theme);
            diagrams.shown.clear();
        }
        let kept: BTreeSet<&str> = held.iter().map(|(_, source)| source.as_str()).collect();
        diagrams
            .shown
            .retain(|source, _| kept.contains(source.as_str()));
        let palette = palette::diagram_theme(&theme);
        let mut missing = BTreeSet::new();
        let mut measuring = Vec::new();
        for (row, source) in held {
            if Some(row) == focus || diagrams.shown.contains_key(&source) {
                continue;
            }
            let shown = match shown_of(layout::lay_out(&source, &palette, &diagrams.sizes)) {
                Ok(shown) => shown,
                Err(runs) => {
                    missing.extend(runs);
                    measuring.push(source.clone());
                    Shown::Measuring
                }
            };
            diagrams.shown.insert(source, shown);
        }
        if missing.is_empty() {
            return;
        }
        let runs: Vec<Run> = missing.into_iter().collect();
        let ask = cx
            .host()
            .ask::<MeasureText>(runs.iter().map(Run::asked).collect());
        cx.land(ask, move |view, answer, cx| {
            let answer = answer.map_err(|refusal| refusal.to_string());
            view.measured(runs, measuring, answer, cx)
        })
        .detach();
    }

    fn measured(
        &mut self,
        runs: Vec<Run>,
        sources: Vec<String>,
        answer: Result<Vec<TextSize>, String>,
        cx: &mut Context<Self>,
    ) {
        let diagrams = &mut self.diagrams;
        let sizes = match answer {
            Ok(sizes) => sizes,
            Err(why) => {
                for source in sources {
                    if let Some(shown @ Shown::Measuring) = diagrams.shown.get_mut(&source) {
                        *shown = Shown::Failed(why.clone());
                    }
                }
                return cx.notify();
            }
        };
        diagrams.sizes.extend(runs.into_iter().zip(sizes));
        let Some(theme) = diagrams.laid_for else {
            return;
        };
        let palette = palette::diagram_theme(&theme);
        for source in sources {
            let Some(shown @ Shown::Measuring) = diagrams.shown.get_mut(&source) else {
                continue;
            };
            let laid = layout::lay_out(&source, &palette, &diagrams.sizes);
            *shown = shown_of(laid).unwrap_or_else(|_| Shown::Failed(UNMEASURED.to_owned()));
        }
        cx.notify();
    }
}

#[cfg(test)]
#[path = "diagrams/tests.rs"]
mod tests;
