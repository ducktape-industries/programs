//! A picture on its way up: the picture itself under a cover, a ring over it that nearly fills as its
//! bytes go and pulses there until they are kept, and a check that pops where the ring closed, stands a
//! moment and leaves after the cover.
use super::ring::{Ring, swept};
use super::{STROKE, comes_from, fades_from, icon, of_px, pulses};
use crate::motion::Pose;
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful};

const COVER: f32 = 0.42;
const GROUND: f32 = 0.35;
const RING: Ring = Ring {
    side: 33.,
    width: 3.,
};
const CHECK: f32 = 20.;
const BYTES_FILL: f32 = 0.9;

const POPS: Timing = Timing {
    duration_ms: 420,
    delay_ms: 0,
    curve: Curve {
        bezier: None,
        spring_damping: Some(0.45),
        steps: None,
    },
};

const LEAVES: Timing = Timing {
    delay_ms: 740,
    ..STROKE
};

/// How much of a picture is up: a share of its bytes, all of them while what is to keep it has yet to
/// say that it does, or the whole of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sent {
    Share(f32),
    Gone,
    Whole,
}

impl Sent {
    fn fills(self) -> f32 {
        match self {
            Self::Share(share) => share * BYTES_FILL,
            Self::Gone => BYTES_FILL,
            Self::Whole => 1.,
        }
    }
}

fn over(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
}

pub fn covered(sent: Sent, was: Option<Sent>, theme: &Theme) -> Vec<AnyElement> {
    let white = gpui::white();
    let cover = gpui::black().opacity(COVER);
    let ground = white.opacity(GROUND);
    match (sent, was) {
        (Sent::Share(_) | Sent::Gone, was) => {
            let fills = sent.fills();
            let fills_on = was.map(Sent::fills).filter(|was| *was <= fills);
            let ring = swept(fills, fills_on, RING, white, ground);
            let ring = div().id("goes-up").child(ring);
            let ring = ring.when(sent == Sent::Gone, |ring| ring.motion(pulses()));
            vec![over("cover").bg(cover).child(ring).into_any_element()]
        }
        (Sent::Whole, Some(Sent::Share(_) | Sent::Gone)) => {
            let small = Pose {
                scale: Some(0.),
                ..Default::default()
            };
            let check = div()
                .id("popped")
                .flex()
                .items_center()
                .justify_center()
                .size(px(RING.side))
                .rounded_full()
                .bg(theme.success)
                .motion(comes_from(small, POPS))
                .child(icon("check", of_px(px(CHECK))).text_color(theme.background));
            let cover = over("uncovered").bg(cover);
            let check = over("up").child(check);
            [(cover, STROKE), (check, LEAVES)]
                .map(|(gone, timing)| {
                    gone.opacity(0.)
                        .motion(fades_from(1., timing))
                        .into_any_element()
                })
                .into()
        }
        (Sent::Whole, Some(Sent::Whole) | None) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{self, CanvasCommand, CanvasSegment, CanvasShape, Node};
    use std::f32::consts::{FRAC_PI_2, TAU};

    fn drawn(sent: Sent, was: Option<Sent>) -> Node {
        let theme = Theme::light();
        let picture = |_: &mut Context<()>| div().children(covered(sent, was, &theme));
        crate::testing::lower(picture).0
    }

    fn motions(node: &Node) -> Vec<wire::Motion> {
        let own = node.interactivity().and_then(|own| own.motion.as_deref());
        let below = node.children().iter().flat_map(motions);
        own.cloned().into_iter().chain(below).collect()
    }

    fn white_ends(node: &Node) -> Vec<f32> {
        let Node::Canvas { commands, .. } = node else {
            return node.children().iter().flat_map(white_ends).collect();
        };
        let mut ends = Vec::new();
        for command in commands {
            let CanvasCommand::Draw {
                shape: CanvasShape::Path(path),
                stroke: Some(stroke),
                ..
            } = command
            else {
                continue;
            };
            let is_the_ring = stroke.color == gpui::white();
            ends.extend(path.iter().filter_map(|segment| match segment {
                CanvasSegment::Arc { end, .. } if is_the_ring => Some((end + FRAC_PI_2) / TAU),
                _ => None,
            }));
        }
        ends
    }

    fn filled(node: &Node) -> f32 {
        white_ends(node).into_iter().fold(0., f32::max)
    }

    fn is_about(share: f32, expected: f32) -> bool {
        (share - expected).abs() < 0.001
    }

    #[test]
    fn a_ring_fills_once_for_the_bytes_and_for_what_keeps_them() {
        let half = drawn(Sent::Share(0.5), None);
        let all_bytes = drawn(Sent::Share(1.), Some(Sent::Share(0.5)));
        let is_kept_next = drawn(Sent::Gone, Some(Sent::Share(1.)));
        assert!(is_about(filled(&half), 0.45));
        assert!(
            is_about(filled(&all_bytes), 0.9),
            "it closes once it is kept"
        );
        assert_eq!(filled(&is_kept_next), filled(&all_bytes));
        let moves = motions(&is_kept_next);
        assert_eq!(moves.len(), 1, "it stands as it stood, and pulses");
        let pulse = moves[0].repeat.as_ref().expect("it goes on");
        assert_eq!(pulse.pose.rotate_turns, None);
    }

    #[test]
    fn a_small_picture_whose_bytes_went_at_once_fills_on_from_where_it_was() {
        let gone = drawn(Sent::Gone, Some(Sent::Share(0.)));
        assert!(is_about(filled(&gone), 0.9));
        let sweeps = motions(&gone);
        let sweeps = sweeps.iter().filter(|motion| motion.enter.is_some());
        assert_eq!(sweeps.count(), 2, "each half of the ring sweeps");
    }

    #[test]
    fn one_that_goes_up_again_begins_its_ring_again() {
        let again = drawn(Sent::Share(0.), Some(Sent::Gone));
        assert_eq!(filled(&again), 0.);
        assert!(motions(&again).is_empty(), "it does not run back");
    }
}
