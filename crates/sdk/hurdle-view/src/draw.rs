//! The moonlit crossing. The round supplies both poses and the wind that bends each reed.
use view::design::fonts::FAMILY_MONO;
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
use view::{Canvas, Div, FontWeight};

use crate::run::{Round, Stands};
use crate::shapes::Wind;

pub const TALL: Pixels = px(208.);
pub const GROUND: u32 = 0x111111;
pub const INK: u32 = 0xf9f8f5;
const EDGE: f32 = 156.;
const PRINT: &str = include_str!("../art/print.txt");
const LEFT: f32 = 52.;
const TOP: f32 = 30.;
const LETTER: f32 = 4.4;
const LEADING: f32 = 5.5;

pub fn scene(round: &Round, wide: f32) -> Div {
    let at = (0.16 * wide).clamp(54., 124.);
    let feet = [at, EDGE - round.height()];
    let duck = round.pose().shape();
    let body = duck.wide_enough_for_letters(feet);
    let thin = duck.too_thin_for_letters(feet, Wind::default());
    let mut behind = pond(wide, at);
    let mut plants = Vec::new();
    for (ahead, reeds) in round.hurdles_by_how_far_ahead_they_are() {
        let root = at + ahead;
        if root > wide + 16. {
            break;
        }
        if root < -16. {
            continue;
        }
        let plant = reeds
            .drawing()
            .shape()
            .too_thin_for_letters([root, EDGE], round.wind(ahead));
        plants.push(around(plant.clone(), GROUND, 1.8));
        plants.push(filled(plant, INK));
        behind.extend(reflection(root));
    }
    behind.extend(reflection(at));
    if matches!(round.stands(), Stands::Falling(_) | Stands::Over) {
        behind.append(&mut plants);
        behind.push(around(body.clone(), GROUND, 3.));
        behind.push(around(thin.clone(), GROUND, 2.));
    }
    behind.push(filled(body.clone(), INK));
    let mut over = vec![around(body, INK, 0.85), filled(thin, INK)];
    if let Some([x, y]) = duck.eye {
        let center = [feet[0] + x, feet[1] + y];
        over.extend([disc(center, 2., INK), disc(center, 1.12, GROUND)]);
    }
    over.extend(plants);
    over.extend(water(wide, round.gone()));
    div()
        .absolute()
        .inset_0()
        .child(layer(behind))
        .child(letters(at))
        .child(layer(over))
}

#[expect(
    clippy::disallowed_methods,
    reason = "the letters are the duck's plumage and nobody reads them"
)]
fn letters(at: f32) -> Div {
    div()
        .absolute()
        .left(px(at - LEFT))
        .top(px(TOP))
        .w(px(LEFT * 2.))
        .h(px(EDGE - TOP))
        .overflow_hidden()
        .font_family(FAMILY_MONO)
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(GROUND))
        .text_size(px(LETTER))
        .line_height(px(LEADING))
        .whitespace_nowrap()
        .child(PRINT)
}

fn pond(wide: f32, at: f32) -> Vec<CanvasCommand> {
    let moon = (wide * 0.68).round();
    let mut sky = Vec::new();
    let mut start = 0.;
    while start < wide {
        for (x, y, r) in [
            (28., 51., 0.8),
            (68., 26., 1.),
            (117., 58., 0.8),
            (142., 95., 0.7),
            (161., 49., 0.8),
            (209., 73., 1.),
            (243., 45., 0.6),
            (272., 91., 0.8),
            (91., 78., 0.5),
        ] {
            let x = x + start;
            let clear = (x - moon).abs() > 23. && (x - at).abs() > 60.;
            if clear {
                sky.push(disc([x, y], r, 0x777777));
            }
        }
        start += 298.;
    }
    sky.push(disc([moon, 80.], 14., 0xc7c7c7));
    for (dx, y, len) in [(-15., 89., 42.), (4., 92., 38.), (-22., 94., 28.)] {
        sky.push(stroke([moon + dx, y], len, 1.6, GROUND, Vec::new()));
    }
    let ridge = |y, color, peaks: &[(f32, f32)]| {
        let left = at + 64.;
        let mut path = vec![CanvasSegment::Move([left, y])];
        for &(dx, height) in peaks {
            let x = moon + dx;
            if x > left {
                path.push(CanvasSegment::Line([x, y - height]));
            }
        }
        path.push(CanvasSegment::Line([wide.max(moon + 305.), y]));
        path.push(CanvasSegment::Close);
        filled(path, color)
    };
    sky.push(ridge(
        141.,
        0x2e2e2e,
        &[
            (-188., 13.),
            (-140., 6.),
            (-113., 13.),
            (-102., 12.),
            (-80., 25.),
            (-73., 23.),
            (-65., 28.),
            (-43., 19.),
            (-37., 19.),
            (-22., 12.),
            (-3., 8.),
            (13., 13.),
            (18., 12.),
            (39., 21.),
            (61., 23.),
            (75., 30.),
            (99., 34.),
            (110., 30.),
            (122., 34.),
            (165., 12.),
            (222., 19.),
            (305., 4.),
        ],
    ));
    sky.push(ridge(
        142.,
        0x202020,
        &[
            (-190., 3.),
            (-127., 11.),
            (-112., 14.),
            (-82., 7.),
            (-72., 8.),
            (-58., 4.),
            (-20., 0.),
            (5., 0.),
            (33., 5.),
            (52., 12.),
            (66., 10.),
            (98., 21.),
            (120., 18.),
            (128., 22.),
            (205., 7.),
            (245., 9.),
        ],
    ));
    for (y, dx, long, tint) in [
        (86., -42., 21., 0x353535),
        (142., -17., 38., 0x5a5a5a),
        (144., -10., 18., 0x545454),
        (147., -24., 35., 0x666666),
        (150., 0., 24., 0x5e5e5e),
        (153., -14., 23., 0x4b4b4b),
        (160., -19., 21., 0xb4b4b4),
        (163., -10., 35., 0x969696),
        (168., -21., 33., 0x9a9a9a),
        (173., -8., 15., 0x6a6a6a),
        (181., -24., 44., 0x5b5b5b),
        (186., -2., 15., 0x464646),
        (196., -12., 18., 0x333333),
    ] {
        sky.push(stroke([moon + dx, y], long, 1., tint, Vec::new()));
    }
    sky
}

fn reflection(at: f32) -> impl Iterator<Item = CanvasCommand> {
    [
        (-15., 4., 26., 0x9c9c9c),
        (-6., 7., 17., 0x808080),
        (-20., 11., 24., 0x6f6f6f),
        (-7., 15., 14., 0x5b5b5b),
        (-15., 21., 20., 0x404040),
        (-10., 27., 7., 0x343434),
    ]
    .into_iter()
    .map(move |(dx, down, long, tint)| stroke([at + dx, EDGE + down], long, 1., tint, Vec::new()))
}

fn water(wide: f32, gone: f32) -> impl Iterator<Item = CanvasCommand> {
    const APART: f32 = 131.;
    let edge = stroke([0., EDGE + 0.5], wide, 1., 0x939393, Vec::new());
    let ripples = [
        (12., 5., 15., 0x989898),
        (36., 8., 41., 0x747474),
        (87., 4., 8., 0x7a7a7a),
        (103., 9., 22., 0x5a5a5a),
        (6., 15., 31., 0x444444),
        (74., 20., 17., 0x535353),
        (36., 30., 19., 0x3d3d3d),
        (103., 34., 26., 0x353535),
        (18., 42., 8., 0x2b2b2b),
    ]
    .map(|(along, down, long, tint)| {
        let x = along - gone.rem_euclid(APART) - APART;
        stroke(
            [x, EDGE + down],
            wide - x,
            0.85,
            tint,
            vec![long, APART - long],
        )
    });
    std::iter::once(edge).chain(ripples)
}

fn stroke(from: [f32; 2], long: f32, width: f32, color: u32, dash: Vec<f32>) -> CanvasCommand {
    outlined(
        CanvasShape::Line {
            from,
            to: [from[0] + long, from[1]],
        },
        color,
        width,
        dash,
    )
}

fn layer(drawn: impl IntoIterator<Item = CanvasCommand>) -> Canvas {
    canvas().absolute().inset_0().draw(drawn)
}

fn filled(path: Vec<CanvasSegment>, color: u32) -> CanvasCommand {
    CanvasCommand::Draw {
        shape: CanvasShape::Path(path),
        fill: Some(rgb(color).into()),
        even_odd: true,
        stroke: None,
    }
}

fn around(path: Vec<CanvasSegment>, color: u32, width: f32) -> CanvasCommand {
    outlined(CanvasShape::Path(path), color, width, Vec::new())
}

fn outlined(shape: CanvasShape, color: u32, width: f32, dash: Vec<f32>) -> CanvasCommand {
    CanvasCommand::Draw {
        shape,
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: rgb(color).into(),
            width,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Round,
            dash,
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
    use crate::shapes::{FLIES, LIES, RUNS, STANDS, STUMBLES};

    #[test]
    fn the_duck_stands_runs_flaps_once_a_jump_stumbles_and_lies_down() {
        let mut round = Round::new();
        round.lay_the_course(7);
        assert!(std::ptr::eq(round.pose(), &STANDS));
        round.press();
        let mut runs = Vec::new();
        for _ in 0..60 {
            round.step();
            runs.extend(RUNS.iter().position(|run| std::ptr::eq(run, round.pose())));
        }
        runs.dedup();
        assert_eq!(runs[..3], [0, 1, 2]);
        round.press();
        let mut flaps = Vec::new();
        while round.moves() {
            round.step();
            flaps.extend(
                FLIES
                    .iter()
                    .position(|flap| std::ptr::eq(flap, round.pose())),
            );
            assert_eq!(std::ptr::eq(round.pose(), &STUMBLES), round.is_dropping());
        }
        flaps.dedup();
        assert_eq!(flaps, [0, 1, 2, 1, 0]);
        assert!(std::ptr::eq(round.pose(), &LIES));
    }

    #[test]
    fn the_letters_reach_as_far_as_the_duck_ever_does() {
        let columns = PRINT.lines().map(str::len).min().expect("it is printed");
        let reaches = -LEFT..columns as f32 * 0.6 * LETTER - LEFT;
        assert!(TOP + PRINT.lines().count() as f32 * LEADING >= EDGE);
        for duck in [&STANDS, &STUMBLES, &LIES]
            .into_iter()
            .chain(&RUNS)
            .chain(&FLIES)
        {
            for corner in duck.shape().wide_enough_for_letters([0., 0.]) {
                let (CanvasSegment::Move([x, y]) | CanvasSegment::Line([x, y])) = corner else {
                    continue;
                };
                assert!(reaches.contains(&x), "{x}");
                assert!(EDGE - JUMP + y > TOP, "{y}");
            }
        }
    }
}
