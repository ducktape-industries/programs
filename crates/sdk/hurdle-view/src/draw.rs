//! What a round looks like, from where the round says things are: a white duck that moves under
//! small black letters that stand still, the cattails it jumps, and the water's edge they stand on.
use view::design::fonts::FAMILY_MONO;
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
use view::{Canvas, Div, FontWeight};

use crate::run::{Cattails, Round, Stands};
use crate::shapes::{CATTAIL, CATTAILS, Drawing, FLIES, LIES, RUNS, STANDS, STUMBLES};

pub const TALL: Pixels = px(260.);
pub const GROUND: u32 = 0x111111;
pub const INK: u32 = 0xf9f8f5;

const WATERS_EDGE: f32 = 212.;
const PAST_THE_WIDEST_PANE: f32 = 2400.;

const DUCK_AT: f32 = 146.;
const DUCK_AT_IN_A_NARROW_PANE: f32 = 92.;
const NARROW: Pixels = px(600.);

const FIELD_GONE_BY_IN_ONE_RUNNING_POSE: f32 = 26.;

const PRINT: &str = include_str!("../art/print.txt");
const PRINT_BEGINS_BEHIND_THE_DUCK: f32 = 97.;
const LETTER: f32 = 8.;
const LETTER_LINE: f32 = 9.3;

pub fn duck_at(wide: Pixels) -> f32 {
    match wide < NARROW {
        true => DUCK_AT_IN_A_NARROW_PANE,
        false => DUCK_AT,
    }
}

pub fn scene(round: &Round, duck_at: f32) -> Div {
    let feet = [duck_at, WATERS_EDGE - round.height()];
    let duck = pose(round).shape();
    let hurdles: Vec<_> = (round.hurdles_by_how_far_ahead_they_are())
        .map(|(ahead, cattails)| (duck_at + ahead, cattails))
        .collect();
    let stalks = hurdles.iter().flat_map(|(at, cattails)| {
        let stalks = drawing(*cattails)
            .shape()
            .too_thin_for_letters([*at, WATERS_EDGE]);
        [around(stalks.clone(), GROUND, 3.), filled(stalks)]
    });
    let eye = duck.eye.into_iter().flat_map(|[along, down]| {
        let center = [feet[0] + along, feet[1] + down];
        [disc(center, 3.6, INK), disc(center, 1.9, GROUND)]
    });
    let over_the_print = [
        around(duck.wide_enough_for_letters(feet), INK, 1.4),
        filled(duck.too_thin_for_letters(feet)),
    ];
    div()
        .absolute()
        .inset_0()
        .font_family(FAMILY_MONO)
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(GROUND))
        .child(layer([filled(duck.wide_enough_for_letters(feet))]))
        .child(letters(
            [duck_at - PRINT_BEGINS_BEHIND_THE_DUCK, 0.],
            LETTER,
            LETTER_LINE,
            PRINT,
        ))
        .child(layer(over_the_print.into_iter().chain(eye)))
        .child(layer(stalks))
        .children(
            hurdles
                .iter()
                .flat_map(|(at, cattails)| letters_in_the_heads(*at, *cattails)),
        )
        .child(layer(water(round.gone())))
}

fn pose(round: &Round) -> &'static Drawing {
    const FLAP: [usize; 5] = [0, 1, 2, 1, 0];
    match (round.stands(), round.share_of_a_jump_flown()) {
        (Stands::Ready, _) => &STANDS,
        (Stands::Running, Some(flown)) => &FLIES[FLAP[(flown * FLAP.len() as f32) as usize]],
        (Stands::Running, None) => {
            &RUNS[(round.gone() / FIELD_GONE_BY_IN_ONE_RUNNING_POSE) as usize % RUNS.len()]
        }
        (Stands::Falling(_), _) if round.is_dropping() => &STUMBLES,
        (Stands::Falling(_) | Stands::Over, _) => &LIES,
    }
}

fn drawing(cattails: Cattails) -> &'static Drawing {
    match cattails {
        Cattails::One => &CATTAIL,
        Cattails::Two => &CATTAILS,
    }
}

fn letters_in_the_heads(at: f32, cattails: Cattails) -> Vec<Div> {
    const LETTER: f32 = 5.4;
    const LINE: f32 = 5.9;
    let heads: &[([f32; 2], &str)] = match cattails {
        Cattails::One => &[([-3.2, -52.], as_is!("le\nt \nde\npt\nh="))],
        Cattails::Two => &[
            ([-9.7, -41.], as_is!("if\nse\nq=\n=f")),
            ([2.7, -62.], as_is!("nex\nt_w\nork\n(ct\nx, ")),
        ],
    };
    (heads.iter())
        .map(|&([along, down], said)| letters([at + along, WATERS_EDGE + down], LETTER, LINE, said))
        .collect()
}

#[expect(
    clippy::disallowed_methods,
    reason = "the letters are the picture's reeds and nobody reads them"
)]
fn letters([x, y]: [f32; 2], size: f32, line: f32, said: &'static str) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .text_size(px(size))
        .line_height(px(line))
        .whitespace_nowrap()
        .child(said)
}

fn water(gone: f32) -> impl Iterator<Item = CanvasCommand> {
    const APART: f32 = 120.;
    struct Ripple {
        along: f32,
        long: f32,
        down: f32,
        bright: f32,
    }
    let ripple = |along, long, down, bright| Ripple {
        along,
        long,
        down,
        bright,
    };
    let ripples = [
        ripple(7., 21., 6., 0.7),
        ripple(37., 22., 8., 0.62),
        ripple(0., 43., 15., 0.5),
        ripple(51., 6., 15., 0.5),
        ripple(87., 13., 24., 0.36),
        ripple(21., 36., 29., 0.28),
    ];
    let edge = line([0., WATERS_EDGE + 0.5], 1., 0.88, Vec::new());
    let ripples = ripples.map(|ripple| {
        let from = [
            ripple.along - gone.rem_euclid(APART) - APART,
            WATERS_EDGE + ripple.down,
        ];
        line(
            from,
            0.8,
            ripple.bright,
            vec![ripple.long, APART - ripple.long],
        )
    });
    std::iter::once(edge).chain(ripples)
}

fn line(from: [f32; 2], width: f32, bright: f32, dash: Vec<f32>) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Line {
            from,
            to: [PAST_THE_WIDEST_PANE, from[1]],
        },
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: rgb(INK).opacity(bright).into(),
            width,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Miter,
            dash,
            dash_offset: 0,
        }),
    }
}

fn layer(drawn: impl IntoIterator<Item = CanvasCommand>) -> Canvas {
    canvas().absolute().inset_0().draw(drawn)
}

fn filled(path: Vec<CanvasSegment>) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Path(path),
        fill: Some(rgb(INK).into()),
        even_odd: true,
        stroke: None,
    }
}

fn around(path: Vec<CanvasSegment>, color: u32, width: f32) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Path(path),
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: rgb(color).into(),
            width,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    }
}

fn disc(center: [f32; 2], radius: f32, color: u32) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Circle { center, radius },
        fill: Some(rgb(color).into()),
        even_odd: false,
        stroke: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::JUMP;

    fn nth_run(round: &Round) -> Option<usize> {
        (RUNS.iter()).position(|run| std::ptr::eq(run, pose(round)))
    }

    fn nth_flap(round: &Round) -> Option<usize> {
        (FLIES.iter()).position(|flap| std::ptr::eq(flap, pose(round)))
    }

    #[test]
    fn the_duck_stands_runs_flaps_once_a_jump_stumbles_and_lies_down() {
        let mut round = Round::new();
        round.lay_the_course(7);
        assert!(std::ptr::eq(pose(&round), &STANDS));
        round.press();
        let mut runs = Vec::new();
        while runs.len() < 40 {
            round.step();
            runs.extend(nth_run(&round));
        }
        runs.dedup();
        assert_eq!(runs[..3], [0, 1, 2]);
        round.press();
        let mut flaps = Vec::new();
        while round.moves() {
            round.step();
            flaps.extend(nth_flap(&round));
            let drops = round.is_dropping();
            assert_eq!(std::ptr::eq(pose(&round), &STUMBLES), drops);
        }
        flaps.dedup();
        assert_eq!(flaps, [0, 1, 2, 1, 0]);
        assert!(std::ptr::eq(pose(&round), &LIES));
    }

    #[test]
    fn the_letters_reach_as_far_as_the_duck_ever_does() {
        const WIDTH_OF_A_LETTER: f32 = 0.6 * LETTER;
        let columns = PRINT.lines().map(str::len).min().expect("it is printed");
        let reaches = -PRINT_BEGINS_BEHIND_THE_DUCK
            ..columns as f32 * WIDTH_OF_A_LETTER - PRINT_BEGINS_BEHIND_THE_DUCK;
        assert!(PRINT.lines().count() as f32 * LETTER_LINE >= WATERS_EDGE);
        let ducks = [&STANDS, &STUMBLES, &LIES];
        for duck in ducks.into_iter().chain(&RUNS).chain(&FLIES) {
            for corner in duck.shape().wide_enough_for_letters([0., 0.]) {
                let (CanvasSegment::Move([x, y]) | CanvasSegment::Line([x, y])) = corner else {
                    continue;
                };
                assert!(reaches.contains(&x), "{x}");
                assert!(WATERS_EDGE - JUMP + y > 0., "{y}");
            }
        }
    }
}
