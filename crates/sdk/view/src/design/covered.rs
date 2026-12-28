//! A picture on its way up: the picture itself under a cover, a ring over it that fills as its bytes
//! go and goes round until they are kept, and a check that pops where the ring closed, stands a moment
//! and leaves after the cover.
use super::rim::goes_round_on;
use super::ring::{Ring, swept};
use super::{STROKE, comes_from, fades_from, icon, of_px};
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
        (Sent::Share(share), was) => {
            let was = match was {
                Some(Sent::Share(was)) => Some(was),
                Some(Sent::Gone | Sent::Whole) | None => None,
            };
            let ring = swept(share, was, RING, white, ground);
            vec![over("cover").bg(cover).child(ring).into_any_element()]
        }
        (Sent::Gone, _) => {
            let ring = goes_round_on(RING, white, ground);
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
