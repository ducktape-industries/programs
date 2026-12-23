//! The duck an agent with no picture of its own wears, and how it stirs: asleep while the agent has
//! no work, startled awake when it is called, blinking while it works. Only the blink repeats, and
//! it stands for as long as the work does.
use std::sync::Arc;

use super::faces::{cornered, ground, wears_the_duck};
use super::flight::{along, moved};
use super::looks::{ASLEEP, AWAKE, Drawn, SHUT, STARTLED};
use super::motion::{LAST_TO_WAIT, comes_from};
use super::{Face, ROOT, bumps, clears_from, face, of_px};
use crate::faces::Wearer;
use crate::motion::{Leg, Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Image, Img, Stateful};
use ::design::duck::NOD;
use gpui::{StyleRefinement, relative};

/// What an agent's face shows of its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stirs {
    /// It has none. `nods_off` is how long after its face is first drawn it begins to fall
    /// asleep before the reader's eyes; `None` where it slept already.
    Asleep { nods_off: Option<u32> },
    /// It is at work, `called` to it before the reader's eyes.
    AtWork { called: bool },
}

const EYES_SHUT_MS: u32 = 700;
const NODS: Timing = Timing {
    duration_ms: 700,
    delay_ms: 900,
    curve: along([0.45, 0., 0.35, 1.]),
};

const STARTLED_MS: u32 = 650;
const HOPS: f32 = 9. / 180.;
const LANDS: Timing = Timing {
    duration_ms: 300,
    delay_ms: 0,
    curve: along([0.45, 0., 0.35, 1.]),
};

const BLINK_STEPS: u32 = 21;
const BLINKS: Timing = Timing {
    duration_ms: 2300,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: None,
        steps: Some(BLINK_STEPS),
    },
};

const Z: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 12 12\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M3 3H9L3 9H9\"/></svg>";
const ZS: u32 = 3;
const Z_SIDE: f32 = 11.;
const Z_SMALLEST: f32 = 8. / 11.;
const Z_FROM: [f32; 2] = [-5., 13.];
const Z_BESIDE: f32 = 2.;
const Z_FIRST_MS: u32 = 1700;
const Z_APART_MS: u32 = 420;
const Z_LASTS_MS: u32 = 1200;
const Z_SHOWS: Curve = along([0.2, 0.6, 0.4, 1.]);
const Z_GOES: Curve = along([0.6, 0., 0.8, 0.4]);

const APART_MS: u32 = 160;

pub fn nods_off_in_turn(at: usize) -> Option<u32> {
    let turns = u32::try_from(at).ok().filter(|_| at < LAST_TO_WAIT)?;
    Some(turns * APART_MS)
}

pub(super) fn awake(size: Face) -> Img {
    worn(&AWAKE, size)
}

fn worn(look: &Drawn, size: Face) -> Img {
    let look: Arc<Image> = Arc::clone(look);
    cornered(img(look), size).size_full()
}

fn over(look: &Drawn, size: Face) -> Div {
    let look = worn(look, size);
    div().absolute().top_0().left_0().size_full().child(look)
}

fn seen(opacity: f32) -> StyleRefinement {
    StyleRefinement::default().opacity(opacity)
}

fn at_once(delay_ms: u32) -> Timing {
    Timing {
        duration_ms: 1,
        delay_ms,
        curve: Curve::default(),
    }
}

pub fn stirring(wearer: Wearer, size: impl Into<Face>, stirs: Option<Stirs>, theme: &Theme) -> Div {
    let size = size.into();
    let face = match stirs.filter(|_| wears_the_duck(&wearer)) {
        Some(Stirs::Asleep { nods_off }) => asleep(nods_off, size, theme),
        Some(Stirs::AtWork { called }) => at_work(called, size, theme),
        None => face(wearer, size, theme),
    };
    match stirs {
        Some(Stirs::AtWork { called: true }) => div().flex_none().child(bumps(0, face)),
        Some(Stirs::AtWork { called: false } | Stirs::Asleep { .. }) | None => face,
    }
}

fn asleep(nods_off: Option<u32>, size: Face, theme: &Theme) -> Div {
    let ground = ground(size, theme.agent_soft).relative();
    let Some(after_ms) = nods_off else {
        return ground.child(worn(&ASLEEP, size));
    };
    let side = size.side.0 * ROOT as f32;
    let (turns, by) = NOD.undone();
    let upright = Pose {
        rotate_turns: Some(turns),
        translate: Some(by.map(|share| share * side)),
        ..Default::default()
    };
    let nods = Timing {
        delay_ms: after_ms + NODS.delay_ms,
        ..NODS
    };
    let head = over(&ASLEEP, size)
        .id("nods")
        .motion(comes_from(upright, nods));
    let awake = over(&AWAKE, size)
        .id("shuts-its-eyes")
        .opacity(0.)
        .motion(clears_from(seen(1.), at_once(after_ms + EYES_SHUT_MS)));
    ground.child(head).child(awake)
}

fn at_work(called: bool, size: Face, theme: &Theme) -> Div {
    let ground = ground(size, theme.agent_soft).relative().overflow_hidden();
    let ground = match called {
        false => ground.child(worn(&AWAKE, size)),
        true => {
            let calms = clears_from(seen(0.), at_once(STARTLED_MS));
            ground
                .child(over(&AWAKE, size).id("calms").motion(calms))
                .child(startled(size))
        }
    };
    ground.child(blinks(size))
}

fn startled(size: Face) -> Stateful<Div> {
    let hop = moved([0., -HOPS * size.side.0 * ROOT as f32]);
    let startled = over(&STARTLED, size)
        .id("startled")
        .opacity(0.)
        .motion(clears_from(seen(1.), at_once(STARTLED_MS)));
    div()
        .id("hops")
        .absolute()
        .inset_0()
        .motion(comes_from(hop, LANDS))
        .child(startled)
}

fn blinks(size: Face) -> Stateful<Div> {
    let mut past = StyleRefinement::default();
    past.inset.top = Some(relative(1.).into());
    let round = Leg {
        pose: Pose {
            style: Some(past),
            ..Default::default()
        },
        timing: BLINKS,
        alternate: false,
    };
    over(&SHUT, size)
        .id("blinks")
        .top(relative(1. - BLINK_STEPS as f32))
        .motion(Motion {
            repeat: Some(round),
            ..Default::default()
        })
}

pub fn snores(after_ms: u32, size: impl Into<Face>, theme: &Theme) -> Div {
    let side = size.into().side.0 * ROOT as f32;
    let z = |nth: u32| {
        let delay_ms = after_ms + Z_FIRST_MS + nth * Z_APART_MS;
        let along = |curve| Timing {
            duration_ms: Z_LASTS_MS,
            delay_ms,
            curve,
        };
        let small = Pose {
            style: Some(seen(0.)),
            scale: Some(Z_SMALLEST),
            translate: Some(Z_FROM),
            ..Default::default()
        };
        let glyph = svg()
            .data(Z)
            .size(of_px(px(Z_SIDE)))
            .text_color(theme.muted);
        let shows = div()
            .id("shows")
            .motion(comes_from(small, along(Z_SHOWS)))
            .child(glyph);
        div()
            .id(("z", nth))
            .absolute()
            .left(px(side + Z_BESIDE + 2. * nth as f32))
            .top(px(side / 6. - Z_FROM[1] - Z_SIDE / 2.))
            .opacity(0.)
            .motion(clears_from(seen(1.), along(Z_GOES)))
            .child(shows)
    };
    div().absolute().top_0().left_0().children((0..ZS).map(z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::TOUCH;
    use crate::design::looks::held;
    use crate::faces::Picture;
    use crate::wire::{self, Node};
    use ::design::duck::{Look, picture};
    use identity_contract::{Being, Standing};

    const NEW: Stirs = Stirs::AtWork { called: true };
    const BUSY: Stirs = Stirs::AtWork { called: false };
    const SLEPT: Stirs = Stirs::Asleep { nods_off: None };
    const NODS_OFF: Stirs = Stirs::Asleep { nods_off: Some(0) };

    fn drawn(stirs: Option<Stirs>, picture: Picture) -> Node {
        let agent = Being::Agent {
            standing: Standing::Active,
        };
        let theme = Theme::light();
        let wearer = Wearer::new(agent, "ada", picture);
        let face = |_: &mut Context<()>| stirring(wearer, TOUCH.avatar, stirs, &theme);
        crate::testing::lower(face).0
    }

    fn motions(node: &Node) -> Vec<wire::Motion> {
        let own = node.interactivity().and_then(|own| own.motion.as_deref());
        let below = node.children().iter().flat_map(motions);
        own.cloned().into_iter().chain(below).collect()
    }

    fn pictures(node: &Node) -> Vec<u64> {
        let own = match node {
            Node::Image { hash, .. } => Some(*hash),
            _ => None,
        };
        let below = node.children().iter().flat_map(pictures);
        own.into_iter().chain(below).collect()
    }

    #[test]
    fn every_look_is_the_square_of_one_face() {
        for look in [Look::Awake, Look::Shut, Look::Startled, Look::Asleep] {
            let size = crate::picture::picture_size(picture(look));
            assert_eq!(size, Some((256, 256)), "{look:?}");
        }
    }

    #[test]
    fn a_duck_moves_on_its_own_only_while_its_agent_is_at_work() {
        let repeats = |stirs| {
            let motions = motions(&drawn(Some(stirs), Picture::Unset));
            motions.iter().any(|motion| motion.repeat.is_some())
        };
        assert_eq!([NEW, BUSY].map(repeats), [true, true]);
        assert_eq!([SLEPT, NODS_OFF].map(repeats), [false, false]);
        assert!(motions(&drawn(Some(SLEPT), Picture::Unset)).is_empty());
    }

    #[test]
    fn an_agent_with_a_picture_of_its_own_only_swells_as_it_is_called() {
        let photo = || Picture::Drawn(held(b"a photo"));
        let still = drawn(None, photo());
        for stirs in [BUSY, SLEPT, NODS_OFF] {
            assert_eq!(drawn(Some(stirs), photo()), still);
        }
        let called = drawn(Some(NEW), photo());
        assert_eq!(pictures(&called), pictures(&still));
        let moves = motions(&called);
        assert_eq!(moves.len(), 2);
        assert!(moves.iter().all(|motion| motion.repeat.is_none()));
    }

    #[test]
    fn what_plays_once_leaves_the_look_it_ends_in() {
        let asleep = pictures(&drawn(Some(SLEPT), Picture::Unset));
        assert_eq!(
            pictures(&drawn(Some(NODS_OFF), Picture::Unset))[0],
            asleep[0]
        );
        let at_work = pictures(&drawn(Some(BUSY), Picture::Unset));
        assert_eq!(pictures(&drawn(Some(NEW), Picture::Unset))[0], at_work[0]);
        assert_eq!(pictures(&drawn(None, Picture::Unset)), at_work[..1]);
    }
}
