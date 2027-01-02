//! How each shape of a board looks, as tldraw draws it, and the glyphs that show a fill and a dash.
//! What the scale makes smaller than a pixel is left out. `runs` lays the drawing on the paper.
mod runs;

use crate::*;
use design::{fonts, ink as sizes, spacing};
use sketch_contract::{Color, Dash, Font, Object, Shade};
use view::wire::{
    CanvasCommand as Draw, CanvasLineCap as Cap, CanvasLineJoin as Join, CanvasSegment as Seg,
    CanvasShape as Shape, CanvasStroke as Stroke,
};

type XY = [f32; 2];

const UNSEEN: f32 = 0.5;
const THREAD: f32 = 0.0625;
const STEADY: f32 = 0.125;
pub const LINE: f32 = 1.35;
const LETTER: f32 = 0.5;
const MARK: f32 = 2.;
const INKED: f32 = 0.2;

pub fn ink(t: &Theme, c: Color) -> Hsla {
    let inks = if t.dark { sizes::DARK } else { sizes::LIGHT };
    let [r, g, b, a] = inks[c as usize];
    let mut rgba = view::rgb(0);
    (rgba.r, rgba.g, rgba.b, rgba.a) = (r, g, b, a);
    Hsla::from(rgba)
}
fn faded(mut c: Hsla, a: f32) -> Hsla {
    c.a = a;
    c
}
fn step(obj: &Object, field: Field) -> usize {
    match obj.value(field) {
        Some(Value::Weight(n) | Value::Size(n)) => (*n as usize).clamp(1, 4) - 1,
        _ => 0,
    }
}
pub fn stroke_width(obj: &Object) -> f32 {
    sizes::STROKE[step(obj, Field::Weight)] as f32
}
pub fn text_size(obj: &Object) -> f32 {
    sizes::TEXT[step(obj, Field::Size)] as f32
}
pub fn text_family(obj: &Object) -> &'static str {
    match obj.value(Field::Font) {
        Some(Value::Font(Font::Mono)) => fonts::FAMILY_MONO,
        _ => fonts::FAMILY_UI,
    }
}
fn color(obj: &Object) -> Color {
    match obj.value(Field::Color) {
        Some(Value::Color(c)) => *c,
        _ => Color::Ink,
    }
}
fn stroke(ink: Hsla, width: f32, dash: Dash) -> Stroke {
    let dash = match dash {
        Dash::Dashed => vec![width * 2., width * 2.],
        Dash::Dotted => vec![width * 0.25, width * 2.],
        Dash::Draw | Dash::Solid => vec![],
    };
    Stroke {
        color: ink,
        width,
        cap: Cap::Round,
        join: Join::Round,
        dash,
        dash_offset: 0,
    }
}
fn at_least_a_pixel(mut line: Stroke) -> Stroke {
    let covers = line.width.min(1.);
    line.color.a *= covers;
    line.width = line.width.max(1.);
    line
}
fn draw(shape: Shape, stroke: Option<Stroke>, fill: Option<Hsla>) -> Draw {
    let is_a_box = matches!(shape, Shape::Rectangle { .. });
    let stroke = stroke.map(|line| match is_a_box && line.dash.is_empty() {
        true => at_least_a_pixel(line),
        false => line,
    });
    Draw::Draw {
        shape,
        fill,
        even_odd: false,
        stroke,
    }
}
fn add(a: XY, b: XY) -> XY {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: XY, b: XY) -> XY {
    [a[0] - b[0], a[1] - b[1]]
}
fn times(a: XY, k: f32) -> XY {
    [a[0] * k, a[1] * k]
}
fn length(a: XY) -> f32 {
    a[0].hypot(a[1])
}

#[derive(Clone, Copy)]
pub struct Turn {
    center: XY,
    cos: f32,
    sin: f32,
    pub radians: f32,
}
impl Turn {
    pub fn of(lo: XY, hi: XY, millidegrees: i32) -> Self {
        let radians = (millidegrees as f32 / 1000.).to_radians();
        Self {
            center: [lo[0].midpoint(hi[0]), lo[1].midpoint(hi[1])],
            cos: radians.cos(),
            sin: radians.sin(),
            radians,
        }
    }
    pub fn at(&self, p: XY) -> XY {
        let [x, y] = sub(p, self.center);
        add(
            self.center,
            [x * self.cos - y * self.sin, x * self.sin + y * self.cos],
        )
    }
}

fn wobble(seed: &mut u64, amount: f32) -> f32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*seed >> 40) as f32 / (1u64 << 24) as f32 * 2. - 1.) * amount
}
fn sketched(corners: &[XY], amount: f32, mut seed: u64, close: bool) -> Shape {
    let points: Vec<XY> = corners
        .iter()
        .map(|&p| add(p, [wobble(&mut seed, amount), wobble(&mut seed, amount)]))
        .collect();
    let Some(&first) = points.first() else {
        return Shape::Path(vec![]);
    };
    let mut parts = vec![Seg::Move(first)];
    let edges = if close {
        points.len()
    } else {
        points.len() - 1
    };
    for i in 0..edges {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let d = sub(b, a);
        let normal = times([-d[1], d[0]], 1. / length(d).max(1.));
        let bend = |k: f32, s: &mut u64| add(add(a, times(d, k)), times(normal, wobble(s, amount)));
        let (c1, c2) = (bend(1. / 3., &mut seed), bend(2. / 3., &mut seed));
        parts.push(Seg::Bezier {
            a: c1,
            b: c2,
            end: b,
        });
    }
    Shape::Path(parts)
}
fn polygon(corners: &[XY]) -> Shape {
    let mut parts: Vec<Seg> = corners.iter().map(|&p| Seg::Line(p)).collect();
    if let Some(first) = corners.first() {
        parts[0] = Seg::Move(*first);
    }
    parts.push(Seg::Close);
    Shape::Path(parts)
}
fn ellipse(turn: &Turn, radius: XY) -> Shape {
    Shape::Path(vec![Seg::Ellipse {
        center: turn.center,
        radius,
        rotation: turn.radians,
        start: 0.,
        end: std::f32::consts::TAU,
    }])
}
fn corners(kind: Kind, lo: XY, hi: XY, turn: &Turn) -> Vec<XY> {
    let [x, y] = lo;
    let [r, b] = hi;
    let (u, v) = (x.midpoint(r), y.midpoint(b));
    let points = match kind {
        Kind::Diamond => vec![[u, y], [r, v], [u, b], [x, v]],
        _ => vec![[x, y], [r, y], [r, b], [x, b]],
    };
    points.into_iter().map(|p| turn.at(p)).collect()
}
fn outline(kind: Kind, lo: XY, hi: XY, turn: &Turn) -> Shape {
    match kind {
        Kind::Ellipse => ellipse(turn, times(sub(hi, lo), 0.5)),
        Kind::Diamond => polygon(&corners(kind, lo, hi, turn)),
        _ if turn.radians != 0. => polygon(&corners(kind, lo, hi, turn)),
        _ => Shape::Rectangle {
            position: lo,
            size: sub(hi, lo),
            radius: [0.; 4],
        },
    }
}
fn ink_line(kind: Kind, lo: XY, hi: XY, turn: &Turn, amount: f32, seed: u64) -> Shape {
    if amount < STEADY {
        return outline(kind, lo, hi, turn);
    }
    match kind {
        Kind::Ellipse => {
            let mut seed = seed;
            let radius = times(sub(hi, lo), 0.5);
            let r = add(
                radius,
                [wobble(&mut seed, amount), wobble(&mut seed, amount)],
            );
            ellipse(turn, r)
        }
        _ => sketched(&corners(kind, lo, hi, turn), amount, seed, true),
    }
}
fn smoothed(points: &[XY]) -> Vec<XY> {
    let mut smooth: Vec<XY> = Vec::with_capacity(points.len() + 1);
    for &p in points {
        let next = smooth.last().map_or(p, |&q| add(q, times(sub(p, q), 0.5)));
        smooth.push(next);
    }
    smooth.extend(points.last());
    smooth
}
fn swell(moved: f32, size: f32) -> f32 {
    let speed = (moved / (size * 4.)).min(1.);
    size * (1.2 - 0.6 * speed)
}
fn thread(points: &[XY], size: f32, pen: Hsla) -> Draw {
    let smooth = smoothed(points);
    let long: f32 = smooth.windows(2).map(|w| length(sub(w[1], w[0]))).sum();
    let moved = 2. * long / smooth.len().max(1) as f32;
    let mut parts: Vec<Seg> = smooth.iter().map(|&p| Seg::Line(p)).collect();
    if let Some(&first) = smooth.first() {
        parts[0] = Seg::Move(first);
    }
    let line = Stroke {
        cap: Cap::Butt,
        join: Join::Miter,
        ..stroke(pen, swell(moved, size), Dash::Solid)
    };
    draw(Shape::Path(parts), Some(line), None)
}
fn pencil(mut points: Vec<XY>, size: f32, pen: Hsla) -> Draw {
    let is_fine = size < THREAD;
    if is_fine {
        points.dedup_by(|next, kept| length(sub(*next, *kept)) < UNSEEN);
    }
    let is_a_thread = is_fine && points.len() > 1;
    match is_a_thread {
        true => thread(&points, size, pen),
        false => draw(freehand(&points, size), None, Some(pen)),
    }
}
pub fn freehand(points: &[XY], size: f32) -> Shape {
    let smooth = smoothed(points);
    if smooth.len() < 2 {
        let c = smooth.first().copied().unwrap_or_default();
        return Shape::Circle {
            center: c,
            radius: size / 2.,
        };
    }
    let mut left = vec![];
    let mut right = vec![];
    for i in 0..smooth.len() {
        let before = smooth[i.saturating_sub(1)];
        let after = smooth[(i + 1).min(smooth.len() - 1)];
        let d = sub(after, before);
        let r = swell(length(d), size) / 2.;
        let n = times([-d[1], d[0]], r / length(d).max(0.001));
        left.push(add(smooth[i], n));
        right.push(sub(smooth[i], n));
    }
    let mut parts = vec![Seg::Move(left[0])];
    parts.extend(left[1..].iter().map(|&p| Seg::Line(p)));
    let end = smooth[smooth.len() - 1];
    let tail = sub(end, smooth[smooth.len() - 2]);
    let cap = size / 2. * 0.6;
    let reach = times(tail, cap / length(tail).max(0.001));
    parts.push(Seg::Quadratic {
        control: add(end, times(reach, 2.)),
        end: right[right.len() - 1],
    });
    parts.extend(right.iter().rev().skip(1).map(|&p| Seg::Line(p)));
    let head = sub(smooth[0], smooth[1]);
    let reach = times(head, cap / length(head).max(0.001));
    parts.push(Seg::Quadratic {
        control: add(smooth[0], times(reach, 2.)),
        end: left[0],
    });
    parts.push(Seg::Close);
    Shape::Path(parts)
}
fn arrow_head(a: XY, b: XY, width: f32) -> Vec<Seg> {
    let d = sub(a, b);
    let len = length(d).max(1.);
    let size = (width * 4. + spacing::SM as f32).min(len / 2.);
    let unit = times(d, 1. / len);
    let side = |sign: f32| {
        let (c, s) = (0.5_f32.cos(), sign * 0.5_f32.sin());
        add(
            b,
            times([unit[0] * c - unit[1] * s, unit[0] * s + unit[1] * c], size),
        )
    };
    vec![Seg::Move(side(1.)), Seg::Line(b), Seg::Line(side(-1.))]
}

/// An arrow most of the way round `center`: what turns a box is drawn so.
fn round_about(center: XY) -> Vec<Seg> {
    let way = |step: u16| {
        let (sin, cos) = (f32::from(step) * 30.).to_radians().sin_cos();
        [cos, sin]
    };
    let radius = spacing::SM as f32 / 2. + 1.;
    let at = |step| add(center, times(way(step), radius));
    let mut parts = vec![Seg::Move(at(0))];
    parts.extend((1..=10).map(|step| Seg::Line(at(step))));
    let back = times(way(1), spacing::SM as f32);
    parts.extend(arrow_head(sub(at(10), back), at(10), 1.));
    parts
}

fn between_ends(start: XY, end: XY, shake: f32, seed: u64) -> Vec<Seg> {
    let steady = vec![Seg::Move(start), Seg::Line(end)];
    if shake < STEADY {
        return steady;
    }
    match sketched(&[start, end], shake, seed, false) {
        Shape::Path(parts) => parts,
        _ => steady,
    }
}
pub fn text_box(kind: Kind, [x, y]: XY, area: sketch_contract::Area, scale: f32) -> view::Div {
    let boxed = div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(area.width as f32 * scale))
        .h(px(area.height as f32 * scale))
        .p(px(spacing::SM as f32 * scale))
        .flex()
        .flex_col()
        .overflow_hidden();
    match kind {
        Kind::Text => boxed.items_start(),
        Kind::Note => boxed.items_center().justify_start(),
        _ => boxed.items_center().justify_center(),
    }
}
pub fn fill_glyph(t: &Theme, pen: Hsla, shade: Option<Shade>) -> AnyElement {
    let n = spacing::SM as f32 * 2.;
    let (lo, hi) = ([1.5; 2], [n - 1.5; 2]);
    let flat = Turn::of(lo, hi, 0);
    let square = outline(Kind::Rectangle, lo, hi, &flat);
    let line = Some(stroke(t.foreground, 1.5, Dash::Solid));
    let mut commands = match shade {
        None => vec![],
        Some(Shade::Solid) => vec![draw(square.clone(), None, Some(faded(pen, 0.6)))],
        Some(_) => vec![draw(square.clone(), None, Some(faded(pen, 0.15)))],
    };
    if shade == Some(Shade::Pattern) {
        commands.push(draw(
            hatch(Kind::Rectangle, lo, hi, &flat, 1.),
            Some(stroke(pen, 1., Dash::Solid)),
            None,
        ));
    }
    commands.push(draw(square, line, None));
    glyph(n, commands)
}
pub fn dash_glyph(pen: Hsla, dash: Dash) -> AnyElement {
    let n = spacing::SM as f32 * 2.;
    let (a, b) = ([2., n / 2.], [n - 2., n / 2.]);
    let shape = match dash {
        Dash::Draw => Shape::Path(vec![
            Seg::Move(a),
            Seg::Bezier {
                a: [n / 3., n / 2. - 3.],
                b: [2. * n / 3., n / 2. + 3.],
                end: b,
            },
        ]),
        _ => Shape::Path(vec![Seg::Move(a), Seg::Line(b)]),
    };
    glyph(n, vec![draw(shape, Some(stroke(pen, 1.5, dash)), None)])
}
fn glyph(n: f32, commands: Vec<Draw>) -> AnyElement {
    canvas()
        .w(px(n))
        .h(px(n))
        .flex_none()
        .draw(commands)
        .into_any_element()
}
pub fn words(t: &Theme, obj: &Object, pen: Hsla) -> Hsla {
    match obj.kind {
        Kind::Text => pen,
        _ => faded(ink(t, Color::Ink), pen.a),
    }
}
fn dot(a: XY, b: XY) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
/// Whether the line from end to end passes through `area`.
pub fn crosses((a, b): (Point, Point), area: sketch_contract::Area) -> bool {
    let [a, b, lo, hi] = [a, b, area.origin, area.corner()].map(|p| [p.x as f32, p.y as f32]);
    let hull = corners(Kind::Rectangle, lo, hi, &Turn::of(lo, hi, 0));
    clip(a, b, &hull).is_some()
}
fn clip(a: XY, b: XY, hull: &[XY]) -> Option<(XY, XY)> {
    let d = sub(b, a);
    let mid = times(
        hull.iter().fold([0.; 2], |s, &p| add(s, p)),
        1. / hull.len().max(1) as f32,
    );
    let (mut t0, mut t1) = (0f32, 1f32);
    for (i, &p) in hull.iter().enumerate() {
        let e = sub(hull[(i + 1) % hull.len()], p);
        let mut n = [-e[1], e[0]];
        if dot(n, sub(mid, p)) < 0. {
            n = times(n, -1.);
        }
        let (start, rate) = (dot(n, sub(a, p)), dot(n, d));
        if rate == 0. {
            if start < 0. {
                return None;
            }
            continue;
        }
        let t = -start / rate;
        if rate > 0. {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((add(a, times(d, t0)), add(a, times(d, t1))))
}
fn hatch(kind: Kind, lo: XY, hi: XY, turn: &Turn, width: f32) -> Shape {
    let flat = Turn::of(lo, hi, 0);
    let hull: Vec<XY> = match kind {
        Kind::Ellipse => {
            let r = times(sub(hi, lo), 0.5);
            (0..48)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 48.;
                    [
                        flat.center[0] + r[0] * a.cos(),
                        flat.center[1] + r[1] * a.sin(),
                    ]
                })
                .collect()
        }
        _ => corners(kind, lo, hi, &flat),
    };
    let gap = (width * 4.).max(spacing::SM as f32);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let mut parts = vec![];
    let mut k = gap;
    while k < w + h {
        let a = [lo[0] + k.min(w), lo[1] + (k - w).max(0.)];
        let b = [lo[0] + (k - h).max(0.), lo[1] + k.min(h)];
        if let Some((a, b)) = clip(a, b, &hull) {
            parts.push(Seg::Move(turn.at(a)));
            parts.push(Seg::Line(turn.at(b)));
        }
        k += gap;
    }
    Shape::Path(parts)
}
fn handle(t: &Theme, pick: Hsla, p: XY) -> Draw {
    let r = spacing::SM as f32 / 2.;
    draw(
        Shape::Rectangle {
            position: [p[0] - r, p[1] - r],
            size: [2. * r, 2. * r],
            radius: [0.; 4],
        },
        Some(stroke(pick, 1.5, Dash::Solid)),
        Some(t.background),
    )
}
