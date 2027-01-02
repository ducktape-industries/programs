//! Where a box lines up with those around it: by an edge, by its middle, or by a gap as wide as one
//! that stands. What shows it is read off where the box then lies, so a hand keeps nothing of it.
use sketch_contract::{Area, Point};

#[derive(Clone, Copy)]
enum Axis {
    Across,
    Down,
}

/// A box along one axis, and from where to where it lies beside it.
#[derive(Clone, Copy)]
struct Span {
    from: i64,
    to: i64,
    low: i64,
    high: i64,
}

type Gap = (i64, i64);
type Mark = fn(&Span) -> i64;

/// Two gaps of a row: how far the box is from making them as wide as each other, how wide they then
/// are, and the foot of the boxes around them.
struct Even {
    gaps: [Gap; 2],
    off: i64,
    wide: i64,
    foot: i64,
}

/// What shows that a box is in line: a line through all that are, or one of the gaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    Line(Point, Point),
    Gap(Point, Point),
}

const EDGES: [Mark; 2] = [|span| span.from, |span| span.to];
const MIDDLE: Mark = |span| (span.from + span.to).div_euclid(2);

fn clamped(at: i64) -> i32 {
    at.clamp(i32::MIN.into(), i32::MAX.into()) as i32
}

impl Axis {
    fn span(self, area: Area) -> Span {
        let (lo, hi) = (area.origin, area.corner());
        let [from, to, low, high] = match self {
            Axis::Across => [lo.x, hi.x, lo.y, hi.y],
            Axis::Down => [lo.y, hi.y, lo.x, hi.x],
        }
        .map(i64::from);
        Span {
            from,
            to,
            low,
            high,
        }
    }
    fn spans(self, areas: &[Area]) -> Vec<Span> {
        areas.iter().map(|area| self.span(*area)).collect()
    }
    fn point(self, along: i64, beside: i64) -> Point {
        let (along, beside) = (clamped(along), clamped(beside));
        let (x, y) = match self {
            Axis::Across => (along, beside),
            Axis::Down => (beside, along),
        };
        Point { x, y }
    }
}

fn wide((from, to): Gap) -> i64 {
    to - from
}

fn even(held: &Span, others: &[Span]) -> Vec<Even> {
    let is_beside = |other: &&Span| (other.low < held.high) & (held.low < other.high);
    let row: Vec<&Span> = others.iter().filter(is_beside).collect();
    let before = |at: i64| {
        let before = row.iter().filter(|other| MIDDLE(other) < at);
        before.max_by_key(|other| other.to).copied()
    };
    let after = |at: i64| {
        let after = row.iter().filter(|other| MIDDLE(other) > at);
        after.min_by_key(|other| other.from).copied()
    };
    let (left, right) = (before(MIDDLE(held)), after(MIDDLE(held)));
    let further_left = left.and_then(|left| before(left.from));
    let further_right = right.and_then(|right| after(right.to));
    let foot = |a: &Span, b: &Span| held.high.max(a.high).max(b.high);
    let between = left.zip(right).map(|(left, right)| {
        let gaps = [(left.to, held.from), (held.to, right.from)];
        let [a, b] = gaps.map(wide);
        Even {
            gaps,
            off: (b - a) / 2,
            wide: (a + b) / 2,
            foot: foot(left, right),
        }
    });
    let past_left = further_left.zip(left).map(|(further, left)| {
        let gaps = [(further.to, left.from), (left.to, held.from)];
        let [stands, now] = gaps.map(wide);
        Even {
            gaps,
            off: stands - now,
            wide: stands,
            foot: foot(further, left),
        }
    });
    let past_right = right.zip(further_right).map(|(right, further)| {
        let gaps = [(held.to, right.from), (right.to, further.from)];
        let [now, stands] = gaps.map(wide);
        Even {
            gaps,
            off: now - stands,
            wide: stands,
            foot: foot(right, further),
        }
    });
    let found = [between, past_left, past_right].into_iter().flatten();
    found.filter(|even| even.wide > 0).collect()
}

fn off_along(axis: Axis, held: Area, others: &[Area], within: i64) -> i64 {
    let (held, others) = (axis.span(held), axis.spans(others));
    let marks = EDGES.into_iter().chain([MIDDLE]);
    let lines = marks.flat_map(|mark| {
        let at = mark(&held);
        others.iter().map(move |other| mark(other) - at)
    });
    let gaps = even(&held, &others).into_iter().map(|even| even.off);
    let found = lines.chain(gaps).filter(|off| off.abs() <= within);
    found.min_by_key(|off| off.abs()).unwrap_or_default()
}

/// How far `held` is from lining up with `others`, where that is no further than `within`.
pub fn off(held: Area, others: &[Area], within: i32) -> Point {
    let off = |axis| clamped(off_along(axis, held, others, within.into()));
    Point {
        x: off(Axis::Across),
        y: off(Axis::Down),
    }
}

fn guides_along(axis: Axis, held: Area, others: &[Area], past: i64) -> Vec<Guide> {
    let (held, others) = (axis.span(held), axis.spans(others));
    let through = |mark: Mark| {
        let at = mark(&held);
        let in_line = others.iter().filter(|other| mark(other) == at);
        let reach = in_line.map(|other| (other.low, other.high));
        let (low, high) = reach.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let (low, high) = (low.min(held.low) - past, high.max(held.high) + past);
        Some(Guide::Line(axis.point(at, low), axis.point(at, high)))
    };
    let mut guides: Vec<Guide> = EDGES.into_iter().filter_map(through).collect();
    if guides.is_empty() {
        guides.extend(through(MIDDLE));
    }
    for even in even(&held, &others) {
        if even.off == 0 {
            let under = even.foot + past;
            let gaps = even.gaps.into_iter();
            guides.extend(
                gaps.map(|(from, to)| Guide::Gap(axis.point(from, under), axis.point(to, under))),
            );
        }
    }
    guides
}

/// What shows where `held` is in line with `others`, reaching `past` them.
pub fn guides(held: Area, others: &[Area], past: i32) -> Vec<Guide> {
    let axes = [Axis::Across, Axis::Down].into_iter();
    let guides = axes.flat_map(|axis| guides_along(axis, held, others, past.into()));
    guides.collect()
}
