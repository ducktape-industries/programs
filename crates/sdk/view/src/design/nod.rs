//! A duck that nods once for each nod it is given, or stands still if it was not on the screen just
//! before. Only an entrance plays by itself and it ends at rest, so a nod is two, one in the other:
//! the outer cancels the inner's lowered head until it has gone, the way down; then the inner goes.
use std::cell::Cell;
use std::sync::{Arc, LazyLock};

use ::design::duck::{Look, NOD, picture};

use super::{CHANGE, ROOT, Stood};
use crate::motion::{Leg, Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Img, Rems, Stateful};
use gpui::StyleRefinement;

const DOWN_MS: u32 = 260;
const HELD_MS: u32 = 200;
const UP_MS: u32 = 340;

type Drawn = LazyLock<Arc<Image>>;

static AWAKE: Drawn = LazyLock::new(|| held(const { picture(Look::Awake) }));
static SHUT: Drawn = LazyLock::new(|| held(const { picture(Look::Shut) }));

fn held(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))
}

#[derive(Default)]
pub struct Nods {
    stood: Cell<Stood>,
    given: Cell<u32>,
}

impl Nods {
    pub fn give(&self) {
        self.given.set(self.given.get() + 1);
    }

    pub fn duck(&self, side: Rems, cx: &App) -> Div {
        let mut stood = self.stood.get();
        let was_on_the_screen = stood.until(cx);
        self.stood.set(stood);
        if !was_on_the_screen {
            self.given.set(0);
        }
        let ground = div().relative().flex_none().size(side);
        match self.given.get() {
            0 => ground.child(drawn(&AWAKE)),
            nth => ground.child(nodding(nth, side)),
        }
    }
}

fn drawn(look: &Drawn) -> Img {
    let look: Arc<Image> = Arc::clone(look);
    img(look).size_full()
}

fn nodding(nth: u32, side: Rems) -> Stateful<Div> {
    let side = side.0 * ROOT as f32;
    let posed = |(turns, by): (f32, [f32; 2])| Pose {
        rotate_turns: Some(turns),
        translate: Some(by.map(|share| share * side)),
        ..Pose::default()
    };
    let goes_down = enters(posed(NOD.undone()), DOWN_MS, 0);
    let comes_up = enters(
        posed(nod_turned_about_the_pictures_middle()),
        UP_MS,
        DOWN_MS + HELD_MS,
    );
    let closed = Pose {
        style: Some(StyleRefinement::default().opacity(1.)),
        ..Pose::default()
    };
    let opens = enters(closed, UP_MS, DOWN_MS + HELD_MS);
    let shut = div()
        .id("shut")
        .absolute()
        .inset_0()
        .opacity(0.)
        .motion(opens)
        .child(drawn(&SHUT));
    let head = div()
        .id("up")
        .relative()
        .size_full()
        .motion(comes_up)
        .child(drawn(&AWAKE))
        .child(shut);
    div()
        .id(format!("nod-{nth}"))
        .size_full()
        .motion(goes_down)
        .child(head)
}

fn enters(pose: Pose, duration_ms: u32, delay_ms: u32) -> Motion {
    Motion {
        enter: Some(Leg {
            pose,
            timing: Timing {
                duration_ms,
                delay_ms,
                ..CHANGE
            },
            alternate: false,
        }),
        ..Motion::default()
    }
}

fn nod_turned_about_the_pictures_middle() -> (f32, [f32; 2]) {
    let (sin, cos) = (NOD.turns * std::f32::consts::TAU).sin_cos();
    let [x, y] = NOD.neck.map(|at| at - 0.5);
    let turned = [cos * x - sin * y, sin * x + cos * y];
    (NOD.turns, [x - turned[0], y - turned[1] + NOD.sinks])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posed((turns, by): (f32, [f32; 2]), at: [f32; 2]) -> [f32; 2] {
        let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
        let [x, y] = at.map(|at| at - 0.5);
        [
            cos * x - sin * y + 0.5 + by[0],
            sin * x + cos * y + 0.5 + by[1],
        ]
    }

    #[test]
    fn a_nod_starts_and_ends_with_the_head_where_it_stands() {
        for at in [[0.1, 0.2], [0.5, 0.5], [0.9, 0.7]] {
            let back = posed(
                NOD.undone(),
                posed(nod_turned_about_the_pictures_middle(), at),
            );
            let far = |axis: usize| (back[axis] - at[axis]).abs();
            assert!(far(0) < 1e-5 && far(1) < 1e-5, "{at:?} {back:?}");
        }
        let neck = posed(nod_turned_about_the_pictures_middle(), NOD.neck);
        assert!((neck[0] - NOD.neck[0]).abs() < 1e-5);
        assert!((neck[1] - NOD.neck[1] - NOD.sinks).abs() < 1e-5);
    }
}
