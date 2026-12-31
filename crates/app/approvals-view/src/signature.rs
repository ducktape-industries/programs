//! An approval's signature: its signer's name on a line, written by a pen before a reader who saw it
//! unsigned and standing written for any other. The app draws no part of a curve, so a stroke is cut
//! where it turns back, and a box that opens the way a piece runs uncovers it.
use view::design::{self, Ladder};
use view::motion::{Enter, Motion, Pose};
use view::prelude::*;
use view::wire::{self, Curve, Timing};
use view::{Canvas, Div, Stateful, StyleRefinement, relative};

mod letters;

const PEN: f32 = 3.;
const STEPS: usize = 12;
const LINE_AT: f32 = 70.;
const LIFT: f32 = 30.;
const START: f32 = 16.;
pub(crate) const NARROWEST_CARD: f32 = 256.;

const LINE_MS: u32 = 300;
const PEN_DOWN_MS: f32 = 260.;
const WRITES_MS: f32 = 1240.;
const WRITTEN_MS: u32 = 1500;

const EVEN: Curve = Curve {
    bezier: Some([0.0, 0.0, 1.0, 1.0]),
    spring_damping: None,
    steps: None,
};

struct Room {
    scale: f32,
    line: f32,
    height: f32,
}

const UNDER_A_POINTER: Room = Room {
    scale: 0.68,
    line: 66.,
    height: 92.,
};
const UNDER_A_FINGER: Room = Room {
    scale: 0.86,
    line: 76.,
    height: 104.,
};

fn room(ladder: &Ladder) -> &'static Room {
    match ladder.touch {
        true => &UNDER_A_FINGER,
        false => &UNDER_A_POINTER,
    }
}

pub(crate) fn height(ladder: &Ladder) -> Pixels {
    px(room(ladder).height)
}

type At = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Right,
    Left,
    Down,
    Up,
}

impl Way {
    const ALL: [Way; 4] = [Way::Right, Way::Left, Way::Down, Way::Up];

    fn along(self, from: At, to: At) -> f32 {
        match self {
            Way::Right => to[0] - from[0],
            Way::Left => from[0] - to[0],
            Way::Down => to[1] - from[1],
            Way::Up => from[1] - to[1],
        }
    }
}

struct Piece {
    way: Way,
    begins: f32,
    long: f32,
    points: Vec<At>,
}

struct Written {
    pieces: Vec<Piece>,
    long: f32,
    wide: f32,
    scale: f32,
}

fn curve([from, a, b, to]: [At; 4], share: f32) -> At {
    let rest = 1. - share;
    [0, 1].map(|axis| {
        rest * rest * rest * from[axis]
            + 3. * rest * rest * share * a[axis]
            + 3. * rest * share * share * b[axis]
            + share * share * share * to[axis]
    })
}

fn strokes(path: &str) -> Option<Vec<Vec<At>>> {
    let stroke = |stroke: &str| {
        let numbers = stroke.split([' ', 'C']).map(|number| number.parse().ok());
        let numbers: Vec<f32> = numbers.collect::<Option<_>>()?;
        let (ends, _) = numbers.as_chunks::<2>();
        let mut points = vec![ends[0]];
        for at in (0..ends.len().saturating_sub(1)).step_by(3) {
            let bent = [ends[at], ends[at + 1], ends[at + 2], ends[at + 3]];
            let steps = (1..=STEPS).map(|step| curve(bent, step as f32 / STEPS as f32));
            points.extend(steps);
        }
        Some(points)
    };
    path.split('M').skip(1).map(stroke).collect()
}

fn length(points: &[At]) -> f32 {
    let steps = points.windows(2);
    steps
        .map(|step| (step[1][0] - step[0][0]).hypot(step[1][1] - step[0][1]))
        .sum()
}

fn pieces(points: &[At]) -> Vec<(Way, Vec<At>)> {
    let mut cut = Vec::new();
    let mut from = 0;
    while from + 1 < points.len() {
        let runs = Way::ALL.map(|way| {
            let steps = points[from..].windows(2);
            let ahead = steps.take_while(|step| way.along(step[0], step[1]) >= 0.);
            (ahead.count(), way)
        });
        let farthest = runs
            .iter()
            .map(|(steps, _)| *steps)
            .max()
            .unwrap_or(1)
            .max(1);
        let to = from + farthest;
        let reach = |way: &Way| way.along(points[from], points[to]);
        let ways = runs.iter().filter(|(steps, _)| *steps == farthest);
        let way = ways
            .map(|(_, way)| *way)
            .max_by(|a, b| reach(a).total_cmp(&reach(b)))
            .unwrap_or(Way::Right);
        cut.push((way, points[from..=to].to_vec()));
        from = to;
    }
    cut
}

fn written(name: &str, scale: f32) -> Option<Written> {
    let mut found = Written {
        pieces: Vec::new(),
        long: 0.,
        wide: 0.,
        scale,
    };
    let mut pen = 0.;
    let last = name.chars().last()?;
    let flourish = last
        .is_ascii_lowercase()
        .then_some((40., letters::LAST_FLOURISH));
    let letters = name.chars().map(|letter| match letter {
        ' ' => Some((letters::BETWEEN_WORDS, "")),
        letter => letters::letter(letter),
    });
    for each in letters.chain(flourish.map(Some)) {
        let (advance, path) = each?;
        for stroke in strokes(path)? {
            let placed = stroke.iter().map(|[x, y]| [(x + pen) * scale, y * scale]);
            let placed: Vec<At> = placed.collect();
            for (way, points) in pieces(&placed) {
                let long = length(&points);
                found.pieces.push(Piece {
                    way,
                    begins: found.long,
                    long,
                    points,
                });
                found.long += long;
            }
            found.long += LIFT * scale;
        }
        pen += advance;
    }
    found.wide = pen * scale;
    (!found.pieces.is_empty()).then_some(found)
}

fn signs(name: &str, room: &Room) -> Option<Written> {
    let most = NARROWEST_CARD - START;
    let whole = written(name, room.scale)?;
    if whole.wide <= most {
        return Some(whole);
    }
    let first = name.split(' ').next()?;
    let full = written(first, room.scale)?;
    let fits = room.scale * (most / full.wide).min(1.);
    written(first, fits)
}

struct Ends {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

fn ends<'a>(points: impl Iterator<Item = &'a At>) -> Ends {
    let none = Ends {
        left: f32::INFINITY,
        top: f32::INFINITY,
        right: f32::NEG_INFINITY,
        bottom: f32::NEG_INFINITY,
    };
    points.fold(none, |ends, [x, y]| Ends {
        left: ends.left.min(x - PEN),
        top: ends.top.min(y - PEN),
        right: ends.right.max(x + PEN),
        bottom: ends.bottom.max(y + PEN),
    })
}

fn ink<'a>(strokes: impl Iterator<Item = &'a [At]>, within: &Ends, tone: Hsla) -> Canvas {
    let place = |at: &At| [at[0] - within.left, at[1] - within.top];
    let path = strokes.flat_map(|points| {
        let mut points = points.iter().map(place);
        let first = points.next().map(wire::CanvasSegment::Move);
        first
            .into_iter()
            .chain(points.map(wire::CanvasSegment::Line))
    });
    let drawn = canvas()
        .absolute()
        .w(px(within.right - within.left))
        .h(px(within.bottom - within.top));
    drawn.draw([wire::CanvasCommand::Draw {
        shape: wire::CanvasShape::Path(path.collect()),
        fill: None,
        even_odd: false,
        stroke: Some(wire::CanvasStroke {
            color: tone,
            width: PEN,
            cap: wire::CanvasLineCap::Round,
            join: wire::CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    }])
}

fn enters(pose: Pose, timing: Timing) -> Motion {
    Motion {
        enter: Some(Enter {
            pose,
            timing,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn opens(timing: Timing, shut: impl FnOnce(&mut StyleRefinement)) -> Motion {
    let mut style = StyleRefinement::default();
    shut(&mut style);
    let pose = Pose {
        style: Some(style),
        ..Default::default()
    };
    enters(pose, timing)
}

fn uncovered(index: usize, piece: &Piece, written: &Written, tone: Hsla) -> Stateful<Div> {
    let within = ends(piece.points.iter());
    let per_ms = WRITES_MS / written.long;
    let timing = Timing {
        duration_ms: (piece.long * per_ms).ceil() as u32,
        delay_ms: (PEN_DOWN_MS + piece.begins * per_ms) as u32,
        curve: EVEN,
    };
    let sideways = matches!(piece.way, Way::Right | Way::Left);
    let shut = Some(px(0.).into());
    let motion = opens(timing, |style| match sideways {
        true => style.size.width = shut,
        false => style.size.height = shut,
    });
    let held = ink(std::iter::once(&piece.points[..]), &within, tone);
    let held = match piece.way {
        Way::Right | Way::Down => held.left_0().top_0(),
        Way::Left => held.right_0().top_0(),
        Way::Up => held.left_0().bottom_0(),
    };
    let opened = div()
        .id(("stroke", index))
        .absolute()
        .overflow_hidden()
        .w(px(within.right - within.left))
        .h(px(within.bottom - within.top));
    let opened = match piece.way {
        Way::Left => (opened.right(px(written.wide - within.right))).top(px(within.top)),
        Way::Up => opened.left(px(within.left)).bottom(px(-within.bottom)),
        Way::Right | Way::Down => opened.left(px(within.left)).top(px(within.top)),
    };
    opened.motion(motion).child(held)
}

fn by_hand(written: &Written, is_new: bool, tone: Hsla) -> Div {
    let drawn = div().absolute().w(px(written.wide)).h(px(0.));
    match is_new {
        true => drawn.children(
            (written.pieces.iter().enumerate())
                .map(|(index, piece)| uncovered(index, piece, written, tone)),
        ),
        false => {
            let strokes = || written.pieces.iter().map(|piece| &piece.points[..]);
            let within = ends(strokes().flatten());
            let whole = ink(strokes(), &within, tone);
            drawn.child(whole.left(px(within.left)).top(px(within.top)))
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "a signature is as large as the line it stands on"
)]
fn in_type(name: &str, room: &Room, is_new: bool) -> Div {
    let size = px(room.line * 0.5);
    let words = div()
        .text_size(size)
        .line_height(px(room.line))
        .whitespace_nowrap()
        .child(name.to_owned());
    let held = div().relative().overflow_hidden().h(px(room.line));
    if !is_new {
        return held.child(words);
    }
    let timing = Timing {
        duration_ms: WRITES_MS as u32,
        delay_ms: PEN_DOWN_MS as u32,
        curve: EVEN,
    };
    held.child(design::wipes_in("name", words, timing))
}

pub(crate) struct Signed<'a> {
    pub(crate) name: &'a str,
    pub(crate) said: String,
    pub(crate) caption: String,
    pub(crate) is_new: bool,
}

pub(crate) fn signature(signed: Signed, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let room = room(ladder);
    let is_new = signed.is_new;
    let name = match signs(signed.name, room) {
        Some(written) => by_hand(&written, is_new, theme.foreground)
            .left(px(START))
            .top(px(room.line - LINE_AT * written.scale - PEN / 2.)),
        None => in_type(signed.name, room, is_new)
            .absolute()
            .top_0()
            .left(px(START))
            .right_0(),
    };
    let after = |timing: Timing| Timing {
        delay_ms: WRITTEN_MS,
        ..timing
    };
    let draws = Timing {
        duration_ms: LINE_MS,
        ..design::CHANGE
    };
    let line = div()
        .id("line")
        .absolute()
        .left_0()
        .top(px(room.line))
        .h(px(1.))
        .w(relative(1.))
        .bg(theme.border_strong)
        .when(is_new, |line| {
            line.motion(opens(draws, |style| {
                style.size.width = Some(relative(0.).into())
            }))
        });
    let caption = design::one_line(div().id("caption").min_w_0(), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .when(is_new, |caption| {
            let arrives = after(design::ARRIVE);
            caption.motion(opens(arrives, |style| style.opacity = Some(0.)))
        })
        .child(signed.caption);
    let small = Pose {
        scale: Some(0.),
        ..Default::default()
    };
    let check = div()
        .id("check")
        .flex_none()
        .when(is_new, |check| {
            check.motion(enters(small, after(design::TAP)))
        })
        .child(design::icon("check", ladder.icon_row).text_color(theme.success));
    let under = match ladder.narrow {
        true => div().pt(px(room.line)),
        false => div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(room.line))
            .bottom_0(),
    };
    let under = under
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::MD)
        .child(caption)
        .child(check);
    div()
        .id("approval-signature")
        .role(Role::Image)
        .aria_label(signed.said)
        .relative()
        .w_full()
        .map(|signature| match ladder.narrow {
            true => signature.min_h(px(room.height)),
            false => signature.h(px(room.height)),
        })
        .child(line)
        .child(under)
        .child(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_runs_one_way_and_the_next_begins_where_it_ended() {
        let every = ('a'..='z').chain('A'..='Z');
        for letter in every {
            let (_, path) = letters::letter(letter).expect("a letter of the script");
            for stroke in strokes(path).expect("moves and curves alone") {
                let cut = pieces(&stroke);
                assert_eq!(cut[0].1.first(), stroke.first(), "{letter}");
                assert_eq!(
                    cut.last().map(|(_, points)| points.last()),
                    Some(stroke.last())
                );
                assert!(
                    cut.windows(2)
                        .all(|two| two[0].1.last() == two[1].1.first())
                );
                for (way, points) in &cut {
                    let steps = points.windows(2);
                    let mut back = steps.filter(|step| way.along(step[0], step[1]) < 0.);
                    assert!(back.next().is_none(), "{letter} turns back going {way:?}");
                }
            }
        }
    }

    #[test]
    fn a_name_is_written_one_piece_after_another_in_the_same_time_whatever_its_length() {
        for name in ["Al", "Olga", "Bartholomew"] {
            let written = written(name, 1.).expect("a name in the script");
            let mut at = 0.;
            for piece in &written.pieces {
                assert!(piece.begins >= at - 0.01, "{name} is written in order");
                at = piece.begins + piece.long;
            }
            assert!(at <= written.long);
        }
    }

    #[test]
    fn a_name_too_long_for_the_narrowest_card_signs_its_first_word_as_large_as_fits() {
        let signs = |name: &str| {
            let signed = signs(name, &UNDER_A_FINGER)?;
            Some((signed.pieces.len(), signed.wide, signed.scale))
        };
        let (_, wide, scale) = signs("Olga").expect("Olga is written");
        assert!(scale == UNDER_A_FINGER.scale && wide < NARROWEST_CARD - START);
        assert_eq!(signs("Chris Papadopoulos"), signs("Chris"));
        let (_, wide, scale) = signs("Bartholomew").expect("it is written smaller");
        assert!(scale < UNDER_A_FINGER.scale);
        assert!((wide - (NARROWEST_CARD - START)).abs() < 0.1, "{wide}");
        for other in ["민준", "account 7", ""] {
            assert_eq!(signs(other), None, "{other} is not in the script");
        }
    }

    #[test]
    fn the_narrowest_card_is_the_one_the_narrowest_window_leaves() {
        let window = <crate::Requests as View>::MIN_WINDOW_WIDTH;
        let around = design::space::BLOCK.0 * 4.;
        let root = design::ROOT as f32;
        assert_eq!((window.0 - around) * root, NARROWEST_CARD);
    }
}
