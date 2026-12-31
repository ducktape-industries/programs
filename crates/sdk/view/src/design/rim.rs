//! What an agent is at, as a line round its face: it breathes while the agent thinks, goes round while
//! it runs something, stands broken where a person's answer is waited for, closes on a check once the
//! work the reader watched is over, and is whole and still where work stopped on an error.
use super::ring::{Arc, Ring, arc, dashed, swept};
use super::{Face, ROOT, icon, letter, of_px, pops_in, pulses, turns};
use crate::motion::Motion;
use crate::prelude::*;
use crate::{Div, Stateful};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rim {
    Thinks,
    Runs,
    AsksAPerson,
    /// Finished before the reader's eyes, this many times by now.
    Finished(u64),
    /// Its work stopped on an error in the time that is shown.
    Stopped,
}

// Whole pixels, each of them: the app puts a box's edge on one and a line's where it falls, so by half a
// pixel the line would stand nearer the face on one side than on the other.
const LINE: f32 = 2.;
const CLEAR_OF_THE_FACE: f32 = 2.;
const BREATHES_OUT: f32 = 1.;
const UNDER_THE_ARC: f32 = 0.18;
pub(super) const ARC: Arc = Arc { from: 0., to: 0.3 };
const RIM_REACHES: f32 = CLEAR_OF_THE_FACE + LINE;
const DASHES: f32 = 9.;
const DASH_SHARE: f32 = 0.6;
const BADGE: f32 = 14.;
const BADGE_EDGE: f32 = 2.;
const BADGE_REACHES: f32 = BADGE / 2.;

const ONCE_THE_RIM_CLOSES_MS: u32 = 200;

impl Rim {
    pub fn reaches_past_the_face(self) -> Pixels {
        px(match self {
            Self::Thinks => RIM_REACHES + BREATHES_OUT,
            Self::Runs | Self::Stopped => RIM_REACHES,
            Self::AsksAPerson | Self::Finished(_) => RIM_REACHES.max(BADGE_REACHES),
        })
    }
}

fn breathes(side: f32) -> Motion {
    let mut breath = pulses();
    if let Some(leg) = breath.repeat.as_mut() {
        leg.pose.scale = Some((side + 2. * BREATHES_OUT) / side);
    }
    breath
}

fn whole(ring: Ring, tone: Hsla) -> crate::Canvas {
    arc(Arc { from: 0., to: 1. }, ring, tone)
}

fn broken(ring: Ring, tone: Hsla) -> crate::Canvas {
    let radius = (ring.side - ring.width) / 2.;
    let step = std::f32::consts::TAU * radius / DASHES;
    dashed(
        ring,
        tone,
        vec![step * DASH_SHARE, step * (1. - DASH_SHARE)],
    )
}

fn badge(id: impl Into<ElementId>, tone: Hsla, holds: impl IntoElement, theme: &Theme) -> Div {
    let mark = div()
        .id(id)
        .size(px(BADGE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(tone)
        .text_color(theme.primary_foreground)
        .motion(pops_in(ONCE_THE_RIM_CLOSES_MS))
        .child(holds);
    div()
        .absolute()
        .right(px(-BADGE_REACHES))
        .bottom(px(-BADGE_REACHES))
        .p(px(BADGE_EDGE))
        .rounded_full()
        .bg(theme.background)
        .child(mark)
}

pub fn goes_round(ring: Ring, tone: Hsla) -> Stateful<Div> {
    goes_round_on(ring, tone, tone.opacity(UNDER_THE_ARC))
}

pub(super) fn goes_round_on(ring: Ring, tone: Hsla, ground: Hsla) -> Stateful<Div> {
    let ground = whole(ring, ground);
    let round = div()
        .id("round")
        .absolute()
        .inset_0()
        .motion(turns())
        .child(arc(ARC, ring, tone));
    div()
        .id("goes-round")
        .relative()
        .flex_none()
        .size(px(ring.side))
        .child(ground.absolute().inset_0())
        .child(round)
}

fn round_it(rim: Rim, side: f32, theme: &Theme) -> Stateful<Div> {
    let ring = Ring { side, width: LINE };
    match rim {
        Rim::Thinks => div()
            .id("thinks")
            .motion(breathes(side))
            .child(whole(ring, theme.highlight)),
        Rim::Runs => goes_round(ring, theme.highlight),
        Rim::AsksAPerson => div().id("asks").child(broken(ring, theme.warning)),
        Rim::Finished(times) => {
            let ground = theme.success.opacity(UNDER_THE_ARC);
            let closes = swept(1., Some(ARC.to), ring, theme.success, ground);
            div().id(("finished", times)).child(closes)
        }
        Rim::Stopped => div().id("stopped").child(whole(ring, theme.danger)),
    }
}

pub fn rimmed(
    id: impl Into<ElementId>,
    face: impl IntoElement,
    size: impl Into<Face>,
    rim: Option<Rim>,
    theme: &Theme,
) -> Stateful<Div> {
    let side = size.into().side;
    let round = side.0 * ROOT as f32 + 2. * RIM_REACHES;
    let mark = match rim {
        Some(Rim::AsksAPerson) => {
            let asks = div().text_type(letter(10., None)).child("?");
            Some(badge("asks-mark", theme.warning, asks, theme))
        }
        Some(Rim::Finished(times)) => {
            let check = icon("check", of_px(px(9.))).text_color(theme.primary_foreground);
            Some(badge(("finished-mark", times), theme.success, check, theme))
        }
        Some(Rim::Thinks | Rim::Runs | Rim::Stopped) | None => None,
    };
    let line = rim.map(|rim| {
        div()
            .absolute()
            .top(px(-RIM_REACHES))
            .left(px(-RIM_REACHES))
            .child(round_it(rim, round, theme))
    });
    div()
        .id(id)
        .relative()
        .flex_none()
        .size(side)
        .child(face)
        .children(line)
        .children(mark)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire;

    fn repeats(node: &wire::Node) -> bool {
        let motion = node.interactivity().and_then(|own| own.motion.as_ref());
        let own = motion.is_some_and(|motion| motion.repeat.is_some());
        own || node.children().iter().any(repeats)
    }

    fn furthest_out(rimmed: &wire::Node, styles: &wire::Styles) -> f32 {
        let laid_round_the_face = rimmed.children().iter().filter_map(wire::Node::style);
        let insets = laid_round_the_face.flat_map(|id| {
            let inset = &styles[id].inset;
            [inset.top, inset.right, inset.bottom, inset.left]
        });
        let past_the_face = insets
            .filter_map(crate::testing::drawn_px)
            .map(|inset| -inset);
        past_the_face.fold(0., f32::max)
    }

    #[test]
    fn what_goes_round_a_face_is_whole_pixels_from_it() {
        let theme = Theme::light();
        for rim in [Rim::Runs, Rim::Stopped, Rim::AsksAPerson, Rim::Finished(1)] {
            let drawn = |_: &mut Context<()>| rimmed("face", div(), px(32.), Some(rim), &theme);
            let (node, styles, _) = crate::testing::lower(drawn);
            let round_it = node.children().iter().filter_map(wire::Node::style);
            let lengths = round_it.flat_map(|id| {
                let (inset, padding) = (&styles[id].inset, &styles[id].padding);
                let insets = [inset.top, inset.right, inset.bottom, inset.left];
                let paddings = [padding.top, padding.left].map(|length| length.map(Into::into));
                insets.into_iter().chain(paddings)
            });
            let lengths: Vec<f32> = lengths.filter_map(crate::testing::drawn_px).collect();
            assert!(!lengths.is_empty(), "{rim:?}");
            assert!(
                lengths.iter().all(|px| px.fract() == 0.),
                "{rim:?}: {lengths:?}"
            );
        }
    }

    #[test]
    fn a_rim_says_how_far_past_the_face_it_and_its_mark_are_drawn() {
        let theme = Theme::light();
        for rim in [Rim::Runs, Rim::Stopped, Rim::AsksAPerson, Rim::Finished(1)] {
            let drawn = |_: &mut Context<()>| rimmed("face", div(), px(32.), Some(rim), &theme);
            let (node, styles, _) = crate::testing::lower(drawn);
            let says = f32::from(rim.reaches_past_the_face());
            assert_eq!(furthest_out(&node, &styles), says, "{rim:?}");
        }
    }

    #[test]
    fn a_rim_repeats_only_while_the_agent_is_at_work() {
        let theme = Theme::light();
        let moves = |rim| {
            let drawn = |_: &mut Context<()>| rimmed("face", div(), px(32.), Some(rim), &theme);
            repeats(&crate::testing::lower(drawn).0)
        };
        assert_eq!([Rim::Thinks, Rim::Runs].map(moves), [true, true]);
        assert_eq!(
            [Rim::AsksAPerson, Rim::Finished(1), Rim::Stopped].map(moves),
            [false, false, false]
        );
    }
}
