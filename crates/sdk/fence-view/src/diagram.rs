//! A mermaid block's diagram: its source laid out once for the theme with the label sizes the host
//! measured, and the scale it is shown at (its room's width unless zoomed, between that and its true
//! size).
mod layout;
mod palette;
mod shapes;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use view::design::wanted::Wanted;
use view::methods::{MeasureText, TextSize};
use view::prelude::*;

pub(crate) use layout::{Drawing, Label, Piece};
use layout::{Laid, Run, Sizes};

const UNMEASURED: Words = Words::new(
    "the host measured fewer labels than were asked",
    "앱이 일부 레이블의 크기를 측정하지 못했습니다",
);

#[derive(Clone, Debug)]
pub(crate) enum Shown {
    Measuring,
    Drawn(Rc<Drawing>),
    Failed(String),
}

/// A source laid out for a theme, and the labels whose sizes it still lacked.
struct LaidOut {
    source: String,
    theme: Theme,
    shown: Shown,
    missing: Vec<Run>,
}

#[derive(Default)]
pub(crate) struct Diagram {
    laid_out: RefCell<Option<LaidOut>>,
    room: Option<f32>,
    chosen_scale: Option<f32>,
}

/// The sizes of every label the view's diagrams draw, as the host measured them. A draw notes the
/// ones it lacks, and one ask measures what a whole frame noted.
pub(crate) struct Labels {
    sizes: Sizes,
    unmeasured: HashMap<Run, String>,
    wanted: Wanted<BTreeSet<Run>>,
    _heard: Task<()>,
}

impl Labels {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let wanted = Wanted::default();
        let heard = cx.heed(&wanted, Self::measure);
        Self {
            sizes: Sizes::default(),
            unmeasured: HashMap::new(),
            wanted,
            _heard: heard,
        }
    }

    fn was_answered(&self, run: &Run) -> bool {
        self.sizes.contains_key(run) | self.unmeasured.contains_key(run)
    }

    fn measure(&mut self, runs: BTreeSet<Run>, cx: &mut Context<Self>) {
        for run in &runs {
            self.unmeasured.remove(run);
        }
        let ask = (cx.host()).ask::<MeasureText>(runs.iter().map(Run::asked).collect());
        cx.spawn(async move |labels, cx| {
            let answer = ask.await;
            let _ = labels.update(cx, |labels, cx| {
                labels.measured(runs, answer);
                cx.notify();
            });
        })
        .detach();
    }

    fn measured(&mut self, asked: BTreeSet<Run>, answer: Result<Vec<TextSize>, Error>) {
        let (sizes, why) = match answer {
            Ok(sizes) => (sizes, UNMEASURED.to_owned()),
            Err(refusal) => (Vec::new(), refusal.to_string()),
        };
        let mut sizes = sizes.into_iter();
        for run in asked {
            match sizes.next() {
                Some(size) => drop(self.sizes.insert(run, size)),
                None => drop(self.unmeasured.insert(run, why.clone())),
            }
        }
    }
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
        let laid_out = self.laid_out.borrow();
        let Shown::Drawn(drawing) = &laid_out.as_ref()?.shown else {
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

    /// What `source` was last laid out as, where nothing it was laid out from has moved.
    pub(crate) fn stands(&self, source: &str, theme: &Theme, labels: &Labels) -> Option<Shown> {
        let laid_out = self.laid_out.borrow();
        let laid_out = laid_out.as_ref().filter(|laid| laid.is_of(source, theme))?;
        let has_moved = laid_out.missing.iter().any(|run| labels.was_answered(run));
        (!has_moved).then(|| laid_out.shown.clone())
    }

    /// What `source` draws as: laid out once for its text, the theme and the sizes it needs.
    pub(crate) fn lay_out(&self, source: &str, theme: &Theme, labels: &Labels) -> Shown {
        if let Some(shown) = self.stands(source, theme, labels) {
            return shown;
        }
        let laid = layout::lay_out(source, &palette::diagram_theme(theme), &labels.sizes);
        let mut laid_out = self.laid_out.borrow_mut();
        let waited = laid_out.as_ref().is_some_and(|laid| {
            laid.is_of(source, theme) && matches!(laid.shown, Shown::Measuring)
        });
        let (shown, missing) = match laid {
            Laid::Drawn(drawing) => (Shown::Drawn(Rc::new(drawing)), Vec::new()),
            Laid::Failed(why) => (Shown::Failed(why), Vec::new()),
            Laid::Missing(runs) => {
                let refused = runs.iter().find_map(|run| labels.unmeasured.get(run));
                match refused.filter(|_| waited) {
                    Some(why) => (Shown::Failed(why.clone()), Vec::new()),
                    None => {
                        labels.wanted.note(|wanted| {
                            let noted = wanted.len();
                            wanted.extend(runs.iter().cloned());
                            wanted.len() > noted
                        });
                        (Shown::Measuring, runs)
                    }
                }
            }
        };
        *laid_out = Some(LaidOut {
            source: source.to_owned(),
            theme: *theme,
            shown: shown.clone(),
            missing,
        });
        shown
    }
}

impl LaidOut {
    fn is_of(&self, source: &str, theme: &Theme) -> bool {
        self.source == source && self.theme == *theme
    }
}
