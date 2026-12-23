//! What a round looks like, from where the round says things are: the ground, the grit and the
//! clouds that go by with it and the reeds on one canvas, and the duck over them.
use scene_view::{Art, duck};
use view::prelude::*;
use view::wire::{CanvasCommand, CanvasShape};
use view::{Canvas, Div, Point, Size};

use crate::run::{DUCK, DUCK_AT, Hurdle, Round, Stands};

/// The ground's line, up from the panel's foot.
const GROUND: f32 = 34.;

/// How far the panel is drawn: past the widest pane, whose own edge cuts the rest off.
const WIDE: f32 = 2400.;

const REEDS: u32 = 0x5e9e57;

pub fn field(round: &Round, tall: Pixels, theme: &Theme) -> Canvas {
    let ground = f32::from(tall) - GROUND;
    let gone = round.gone();
    let sky = clouds(canvas().absolute().inset_0(), gone, theme);
    let line = bar(0., ground, WIDE, 2.);
    let floor = grit(sky.rect(line, theme.border_strong), gone, ground, theme);
    (round.hurdles()).fold(floor, |drawn, (left, hurdle)| {
        planted(drawn, left, hurdle, ground)
    })
}

fn bar(x: f32, y: f32, wide: f32, tall: f32) -> Bounds<Pixels> {
    Bounds {
        origin: at(x, y),
        size: Size {
            width: px(wide),
            height: px(tall),
        },
    }
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    Point { x: px(x), y: px(y) }
}

/// Where the `nth` of a row of things `apart` stands once the field went by `gone`: one that leaves
/// at the left comes back at the right.
fn passing(nth: usize, apart: f32, gone: f32) -> f32 {
    let round_trip = (WIDE / apart).ceil() * apart;
    (nth as f32 * apart - gone).rem_euclid(round_trip) - apart
}

fn many(apart: f32) -> std::ops::Range<usize> {
    0..(WIDE / apart).ceil() as usize
}

fn clouds(drawn: Canvas, gone: f32, theme: &Theme) -> Canvas {
    const APART: f32 = 190.;
    const SLOWER: f32 = 0.19;
    const PUFFS: [(f32, f32); 3] = [(-14., 8.), (0., 12.), (15., 9.)];
    many(APART).fold(drawn, |drawn, nth| {
        let x = passing(nth, APART, gone * SLOWER);
        let y = 34. + 16. * (nth % 2) as f32;
        PUFFS.iter().fold(drawn, |drawn, (beside, side)| {
            drawn.circle(
                at(x + beside, y + 12. - side),
                px(*side),
                theme.surface_raised,
            )
        })
    })
}

fn grit(drawn: Canvas, gone: f32, ground: f32, theme: &Theme) -> Canvas {
    const APART: f32 = 61.;
    many(APART).fold(drawn, |drawn, nth| {
        let x = passing(nth, APART, gone);
        let (down, wide) = ((nth * 7) % 15, (nth * 5) % 14);
        let speck = bar(x, ground + 8. + down as f32, 12. + wide as f32, 2.);
        drawn.rect(speck, theme.border_strong)
    })
}

fn planted(drawn: Canvas, left: f32, hurdle: &Hurdle, ground: f32) -> Canvas {
    let tall = hurdle.tall;
    (0..hurdle.reeds).fold(drawn, |drawn, nth| {
        let x = left + 15. * f32::from(nth);
        drawn.draw([
            rounded([x, ground - tall], [12., tall], 5.),
            rounded([x - 5., ground - tall * 0.68], [7., tall * 0.32], 3.),
        ])
    })
}

fn rounded(position: [f32; 2], size: [f32; 2], radius: f32) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Rectangle {
            position,
            size,
            radius: [radius; 4],
        },
        fill: Some(rgb(REEDS).into()),
        even_odd: false,
        stroke: None,
    }
}

/// Every pose the duck takes, one over another and one seen, so none is decoded only as it is first
/// taken and blinks.
pub fn runner(round: &Round, tall: Pixels) -> Div {
    let foot = f32::from(tall) - GROUND - round.height();
    let top = foot - DUCK * duck::GROUND;
    let taken = pose(round);
    let poses = POSES.iter().enumerate().map(|(nth, pose)| {
        let seen = if nth == taken { 1. } else { 0. };
        pose.at(DUCK_AT, top, DUCK, DUCK).opacity(seen)
    });
    div().absolute().inset_0().children(poses)
}

static POSES: [&Art; 5] = [
    &duck::SITS,
    &duck::RUNS[0],
    &duck::RUNS[1],
    &duck::JUMPS,
    &duck::FALLS,
];

fn pose(round: &Round) -> usize {
    const STRIDE: f32 = 24.;
    match round.stands() {
        Stands::Ready => 0,
        Stands::Running if round.aloft() => 3,
        Stands::Running => 1 + (round.gone() / STRIDE) as usize % 2,
        Stands::Falling(_) | Stands::Over => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_duck_sits_runs_on_two_legs_jumps_and_falls() {
        let mut round = Round::new(7);
        assert_eq!(pose(&round), 0);
        round.press();
        let mut taken = std::collections::BTreeSet::new();
        for _ in 0..20 {
            round.step();
            taken.insert(pose(&round));
        }
        assert_eq!(taken.into_iter().collect::<Vec<_>>(), [1, 2]);
        round.press();
        round.step();
        assert_eq!(pose(&round), 3);
        while round.moves() {
            round.step();
        }
        assert_eq!(pose(&round), 4);
    }
}
