//! A place pulled down from its start by a finger: the page goes after the finger, and what the
//! magnifier beside its title opens comes down in the room over that title, its field first. Once the
//! field stands whole, letting go opens that. The host draws the way back.
use view::design::{self, Ladder, space};
use view::motion::{Exit, Motion, Moves, Pose};
use view::prelude::*;
use view::wire::{Pans, Timing};
use view::{Div, Rems, Stateful, StyleRefinement, TouchPhase};

use super::find::blank;
use super::{column, page};
use crate::{NAMING, Sidebar};

/// How the page goes after the finger, as a list pulled past its end does on iOS: this much of the
/// finger's way at first, and never further than a phone is tall.
const GIVES: f32 = 0.55;
const TALL: Rems = design::rem(700.);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Pull {
    #[default]
    Rests,
    /// How far down the finger is from where it began, in rems.
    Held(f32),
    /// Let go of, the page on its way back.
    Returns,
    /// Let go of where it opens: the field over the title is the field of the page that opened.
    Opened,
}

impl Pull {
    fn next(self, phase: TouchPhase, by: f32) -> Pull {
        match (phase, self) {
            (TouchPhase::Started, _) => Pull::Held(by),
            (TouchPhase::Moved | TouchPhase::Ended, Pull::Held(down)) => Pull::Held(down + by),
            _ => self,
        }
    }

    /// How far down the page stands, in rems.
    fn shift(self) -> f32 {
        let Pull::Held(down) = self else {
            return 0.;
        };
        let gives = GIVES * down.max(0.);
        gives * TALL.0 / (gives + TALL.0)
    }

    fn opens(self, ladder: &Ladder) -> bool {
        self.shift() >= ladder.header.0
    }
}

/// How a row of Desk moves: as the others come and go, but at once where it rides with the page.
pub(crate) fn rows_rest(rides: bool) -> Motion {
    match rides {
        true => design::slides_in(Timing::default()),
        false => design::slides(),
    }
}

impl Sidebar {
    /// The rows of Desk go with the page while a finger has that, and on the way back too, whose end
    /// no one tells: until Desk stands as anything else.
    pub(crate) fn settle_pull(&mut self) {
        let was = self.phone.pulled_with.take();
        self.phone.pulled_with = match self.phone.pull {
            Pull::Rests => None,
            Pull::Held(_) | Pull::Opened => Some(self.stands_as()),
            Pull::Returns => was.filter(|was| *was == self.stands_as()),
        };
    }

    /// The rows over Desk's own and Desk's, by the ids they are drawn under, and the field a name is
    /// written in.
    fn stands_as(&self) -> Vec<String> {
        let lines = self.desk.rows.lines(&self.phone_rows());
        let lines = lines.iter().flat_map(|line| {
            let named = self.named_by(line).map(|_| NAMING.to_owned());
            named.into_iter().chain([line.id()])
        });
        self.waits_drawn().into_iter().chain(lines).collect()
    }

    pub(crate) fn rows_ride(&self) -> bool {
        self.phone.pulled_with.is_some()
    }

    fn pulled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ladder = window.ladder();
        let moved = f32::from(event.delta.pixel_delta(px(1.)).y);
        let phase = event.touch_phase;
        let was = self.phone.pull;
        let pull = was.next(phase, moved / f32::from(window.rem_size()));
        let opens = pull.opens(&ladder);
        if opens && !was.opens(&ladder) {
            cx.haptic(Haptic::Catch);
        }
        let is_held = matches!(pull, Pull::Held(_));
        let next = match phase {
            TouchPhase::Ended if is_held & opens => {
                self.finds(true, window, cx);
                Pull::Opened
            }
            TouchPhase::Ended | TouchPhase::Cancelled if is_held => Pull::Returns,
            _ => pull,
        };
        if next != was {
            self.phone.pull = next;
            cx.notify();
        }
    }

    /// The page of a place of the dock, which a finger pulls down where the host tells of it.
    pub(super) fn place(
        &self,
        id: &'static str,
        column: Stateful<Div>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pulled = div()
            .id("sidebar-pull")
            .size_full()
            .when(self.phone.hears_pulls, |page| {
                page.on_scroll_wheel(cx.listener(Self::pulled))
                    .pans(Pans::Down)
            })
            .child(column);
        page(id, 0, pulled, theme)
    }

    /// The column of such a page. Pulled down, all it holds stands lower, and the field comes down
    /// in the room that opens over the title.
    pub(super) fn pulled_column(
        &self,
        title: Stateful<Div>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Stateful<Div> {
        let shift = self.phone.pull.shift();
        let room = (shift > 0.).then(|| room_over(shift, theme, ladder));
        let column = column(title.children(room)).pt(Rems(shift));
        match self.phone.pull {
            Pull::Returns => column.motion(goes_back()),
            Pull::Rests | Pull::Held(_) | Pull::Opened => column,
        }
    }
}

/// The room over the title of a page pulled down by `shift`, as tall as what shows in it of the row
/// the field has on the page it opens. It starts where the title stands at rest, wherever the host
/// has that, so the field comes out from under what is above the title.
fn room_over(shift: f32, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let row = ladder.header;
    let is_whole = shift >= row.0;
    let lit = is_whole.then(|| {
        div()
            .id("sidebar-pull-lit")
            .absolute()
            .inset_0()
            .border_1()
            .border_color(theme.accent)
            .motion(design::fades_in())
    });
    let field = design::field(blank("sidebar-pull-text"), ladder, theme).lead("search");
    let line = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(row)
        .px(space::BLOCK)
        .flex()
        .items_center()
        .child(opened(field).relative().children(lit));
    div()
        .id("sidebar-pull-over")
        .absolute()
        .top(Rems(-shift))
        .left_0()
        .right_0()
        .h(Rems(shift.min(row.0)))
        .overflow_hidden()
        .child(line)
        .motion(closes())
}

/// The field of the page a pull opened, which is the one that was pulled down.
pub(super) fn opened(field: impl IntoElement) -> Stateful<Div> {
    let moves = Moves {
        timing: design::CARRY,
        name: Some("sidebar-find-field".to_owned()),
        ..Default::default()
    };
    let motion = Motion {
        moves: Some(moves),
        ..Default::default()
    };
    div()
        .id("sidebar-find-field")
        .flex_1()
        .min_w_0()
        .child(field)
        .motion(motion)
}

fn goes_back() -> Motion {
    Motion {
        change: Some(design::CHANGE),
        ..Default::default()
    }
}

/// The room closes over the title as the page goes back.
fn closes() -> Motion {
    let shut = StyleRefinement::default().top(Rems(0.)).h(Rems(0.));
    let exit = Exit {
        pose: Pose {
            style: Some(shut),
            ..Default::default()
        },
        timing: design::CHANGE,
        ..Default::default()
    };
    Motion {
        exit: Some(exit),
        ..Default::default()
    }
}
