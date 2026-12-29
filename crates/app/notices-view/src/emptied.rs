//! The list as its reader empties it: the rows go from the top down, and the network's duck comes up
//! in their place with two lines after it, nods once and is still. The times and the distances are the
//! approved drawing's (task 1947).
use std::sync::{Arc, LazyLock};

use view::design::{self, along, comes_from, fades_from, space};
use view::motion::{Exit, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, Image, ImageFormat, Stateful, StyleRefinement};

use crate::nod::Nod;

const EVENLY: [f32; 4] = [0., 0., 1., 1.];

const ROW_MS: u32 = 180;
const ROW_AFTER_ROW_MS: u32 = 40;
const LAST_IN_TURN: usize = 8;
const ROW_LIFTS: f32 = 10.;

const DUCK_RISES: Timing = along(420, 120, [0.05, 0.8, 0.1, 1.]);
const DUCK_FROM: f32 = 18.;
const LINES: [Timing; 2] = [
    along(250, 260, [0.05, 0.7, 0.1, 1.]),
    along(250, 370, [0.05, 0.7, 0.1, 1.]),
];
const LINE_FROM: f32 = 6.;

const GOES_DOWN: Timing = along(260, 900, [0.3, 0., 0.2, 1.]);
const COMES_UP: Timing = along(340, 1360, [0.3, 0., 0.2, 1.]);
const LOWERED: Nod = Nod {
    turns: 7. / 360.,
    neck: [0.5, 0.94],
    sinks: 0.04,
};
const EYES_SHUT: Timing = along(1, 986, EVENLY);
const EYES_OPEN: Timing = along(1, 1_472, EVENLY);

static AWAKE: LazyLock<Arc<Image>> = LazyLock::new(|| held(include_bytes!("../assets/awake.webp")));
static SHUT: LazyLock<Arc<Image>> = LazyLock::new(|| held(include_bytes!("../assets/shut.webp")));

fn held(picture: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Webp, picture.to_vec()))
}

fn unseen(translate: [f32; 2]) -> Pose {
    Pose {
        style: Some(StyleRefinement::default().opacity(0.)),
        translate: Some(translate),
        ..Pose::default()
    }
}

/// How the row `nth` from the first in sight goes.
pub(crate) fn leaves(nth: usize) -> Motion {
    let turn = nth.min(LAST_IN_TURN) as u32;
    Motion {
        exit: Some(Exit {
            pose: unseen([0., -ROW_LIFTS]),
            timing: along(ROW_MS, turn * ROW_AFTER_ROW_MS, EVENLY),
            dust: false,
        }),
        ..Motion::default()
    }
}

/// The duck, `side` across on its round ground, and `lines` under it: coming up as the rows go, or
/// simply there.
pub(crate) fn quiet(side: f64, comes: bool, lines: [Div; 2], theme: &Theme) -> Div {
    let moved = |motion: Motion| comes.then_some(motion);
    let ground = div()
        .id("notices-duck")
        .relative()
        .size(design::rem(side))
        .rounded_full()
        .bg(theme.highlight_soft)
        .child(match comes {
            true => nodding(side as f32),
            false => worn("notices-duck-worn", &AWAKE),
        })
        .when_some(
            moved(comes_from(unseen([0., DUCK_FROM]), DUCK_RISES)),
            Stateful::motion,
        );
    let lines = lines.into_iter().zip(LINES).enumerate();
    let lines = lines.map(|(nth, (line, rises))| {
        line.id(("notices-quiet", nth)).when_some(
            moved(comes_from(unseen([0., LINE_FROM]), rises)),
            Stateful::motion,
        )
    });
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(space::XXS)
        .text_center()
        .child(div().pb(space::MD).child(ground))
        .children(lines)
}

fn worn(id: &'static str, look: &Arc<Image>) -> Stateful<Div> {
    let duck = img(Arc::clone(look)).size_full().rounded_full();
    div().id(id).size_full().child(duck)
}

fn laid(id: &'static str, look: &Arc<Image>) -> Stateful<Div> {
    worn(id, look).absolute().inset_0()
}

/// The duck's one nod: the head, down from the start, is put up within a second box, which goes away
/// as the head goes down and leaves the first to bring it back up. Its eyes are shut between.
fn nodding(side: f32) -> Stateful<Div> {
    let posed = |(turns, by): (f32, [f32; 2])| Pose {
        rotate_turns: Some(turns),
        translate: Some(by.map(|share| share * side)),
        ..Pose::default()
    };
    let eyes = [
        laid("notices-duck-shut", &SHUT),
        laid("notices-duck-before", &AWAKE)
            .opacity(0.)
            .motion(fades_from(1., EYES_SHUT)),
        laid("notices-duck-after", &AWAKE).motion(fades_from(0., EYES_OPEN)),
    ];
    let put_up = div()
        .id("notices-duck-up")
        .size_full()
        .relative()
        .children(eyes)
        .motion(comes_from(posed(LOWERED.undone()), GOES_DOWN));
    div()
        .id("notices-duck-nods")
        .size_full()
        .child(put_up)
        .motion(comes_from(posed(LOWERED.done()), COMES_UP))
}
