//! A mermaid block's diagram: its source laid out once for the theme with the label sizes the host
//! measured, and the scale it is shown at (its room's width unless zoomed, between that and its true
//! size).
mod layout;
mod palette;
mod shapes;

use std::collections::BTreeSet;
use std::rc::Rc;

use view::methods::{MeasureText, TextSize};
use view::prelude::*;

pub(crate) use layout::{Drawing, Label, Piece};
use layout::{Laid, Run, Sizes};

use crate::{Fences, Held};

const UNMEASURED: &str = "the host measured fewer labels than were asked";

#[derive(Clone, Debug)]
pub(crate) enum Shown {
    Measuring,
    Drawn(Rc<Drawing>),
    Failed(String),
}

struct LaidOut {
    source: String,
    theme: Theme,
    shown: Shown,
}

#[derive(Default)]
pub(crate) struct Diagram {
    laid_out: Option<LaidOut>,
    room: Option<f32>,
    chosen_scale: Option<f32>,
}

#[derive(Default)]
pub(crate) struct Labels {
    sizes: Sizes,
    unmeasured: Unmeasured,
}

/// The labels the next measure asks for, and the places of the diagrams that wait on it.
#[derive(Default)]
struct Unmeasured {
    runs: BTreeSet<Run>,
    waiting: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Zoom {
    pub(crate) scale: f32,
    pub(crate) fit: f32,
}

impl Zoom {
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

impl Diagram {
    pub(crate) fn heard_room(&mut self, room: f32) -> bool {
        let was = self.zoom();
        self.room = Some(room);
        self.zoom() != was
    }

    pub(crate) fn zoom(&self) -> Option<Zoom> {
        let Shown::Drawn(drawing) = &self.laid_out.as_ref()?.shown else {
            return None;
        };
        let fit = (self.room? / drawing.width).min(1.);
        let scale = self
            .chosen_scale
            .map_or(fit, |chosen| chosen.clamp(fit, 1.));
        Some(Zoom { scale, fit })
    }

    pub(crate) fn zoom_by(&mut self, by: f32) -> bool {
        let Some(zoom) = self.zoom() else {
            return false;
        };
        let scale = (zoom.scale * by).clamp(zoom.fit, 1.);
        self.chosen_scale = (scale > zoom.fit).then_some(scale);
        scale != zoom.scale
    }

    fn stands(&self, source: &str, theme: &Theme) -> Option<Shown> {
        let laid_out = self.laid_out.as_ref()?;
        let same = laid_out.source == source && laid_out.theme == *theme;
        same.then(|| laid_out.shown.clone())
    }
}

fn lay_out(source: &str, theme: &Theme, sizes: &Sizes) -> Result<Shown, Vec<Run>> {
    match layout::lay_out(source, &palette::diagram_theme(theme), sizes) {
        Laid::Drawn(drawing) => Ok(Shown::Drawn(Rc::new(drawing))),
        Laid::Failed(why) => Ok(Shown::Failed(why)),
        Laid::Missing(runs) => Err(runs),
    }
}

impl Fences {
    pub(crate) fn laid_out(&self, place: &str, source: &str, theme: &Theme) -> Option<Shown> {
        let held = self.held.borrow();
        held.blocks.get(place)?.diagram.stands(source, theme)
    }

    pub(crate) fn lay_out<V: View>(
        &self,
        place: &str,
        source: &str,
        theme: &Theme,
        cx: &mut Context<V>,
    ) -> Shown {
        if let Some(shown) = self.laid_out(place, source, theme) {
            return shown;
        }
        let mut held = self.held.borrow_mut();
        let Held { blocks, labels } = &mut *held;
        let shown = lay_out(source, theme, &labels.sizes).unwrap_or_else(|missing| {
            if labels.unmeasured.runs.is_empty() {
                self.measure(cx);
            }
            labels.unmeasured.runs.extend(missing);
            labels.unmeasured.waiting.insert(place.to_owned());
            Shown::Measuring
        });
        blocks.entry(place.to_owned()).or_default().diagram.laid_out = Some(LaidOut {
            source: source.to_owned(),
            theme: *theme,
            shown: shown.clone(),
        });
        shown
    }

    fn measure<V: View>(&self, cx: &mut Context<V>) {
        let fences = self.clone();
        cx.spawn(async move |view, cx| {
            let Unmeasured { runs, waiting } =
                std::mem::take(&mut fences.held.borrow_mut().labels.unmeasured);
            let runs: Vec<Run> = runs.into_iter().collect();
            let Ok(ask) = view.update(cx, |_, cx| {
                cx.host()
                    .ask::<MeasureText>(runs.iter().map(Run::asked).collect())
            }) else {
                return;
            };
            let answer = ask.await.map_err(|refusal| refusal.to_string());
            let _ = view.update(cx, |_, cx| {
                fences.measured(&runs, &waiting, answer);
                cx.notify();
            });
        })
        .detach();
    }

    fn measured(
        &self,
        asked: &[Run],
        waiting: &BTreeSet<String>,
        answer: Result<Vec<TextSize>, String>,
    ) {
        let mut held = self.held.borrow_mut();
        let Held { blocks, labels } = &mut *held;
        let unanswered = match answer {
            Ok(sizes) => {
                labels.sizes.extend(asked.iter().cloned().zip(sizes));
                UNMEASURED.to_owned()
            }
            Err(refusal) => refusal,
        };
        for place in waiting {
            let Some(block) = blocks.get_mut(place) else {
                continue;
            };
            let Some(laid_out) = &mut block.diagram.laid_out else {
                continue;
            };
            if !matches!(laid_out.shown, Shown::Measuring) {
                continue;
            }
            laid_out.shown = match lay_out(&laid_out.source, &laid_out.theme, &labels.sizes) {
                Ok(shown) => shown,
                Err(missing) if missing.iter().any(|run| asked.contains(run)) => {
                    Shown::Failed(unanswered.clone())
                }
                Err(_) => continue,
            };
            block.revision += 1;
        }
    }
}
