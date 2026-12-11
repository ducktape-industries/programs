//! Mermaid code blocks drawn in the page: each source laid out once for the theme with the label
//! sizes the host measured, and each block's choice of its source or its drawing, while the page is open.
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

#[derive(Default)]
pub(crate) struct Diagrams {
    laid_for: Option<Theme>,
    sizes: Sizes,
    shown: HashMap<String, Shown>,
    sources_chosen: BTreeSet<(pages::PageId, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Diagram {
    pub(crate) source_chosen: bool,
    pub(crate) shown: Option<Shown>,
}

fn shown_of(laid: Laid) -> Result<Shown, Vec<Run>> {
    match laid {
        Laid::Drawn(drawing) => Ok(Shown::Drawn(Rc::new(drawing))),
        Laid::Failed(why) => Ok(Shown::Failed(why)),
        Laid::Missing(runs) => Err(runs),
    }
}

impl Pages {
    pub(crate) fn diagram(&self, row: u64, source: &str) -> Diagram {
        let page = self.doc.as_ref().map(|doc| doc.page.id);
        let chosen = &self.diagrams.sources_chosen;
        Diagram {
            source_chosen: page.is_some_and(|page| chosen.contains(&(page, row))),
            shown: self.diagrams.shown.get(source).cloned(),
        }
    }

    pub(crate) fn toggle_diagram_source(&mut self, row: u64, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let chosen = &mut self.diagrams.sources_chosen;
        if !chosen.remove(&(page, row)) {
            chosen.insert((page, row));
        }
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
