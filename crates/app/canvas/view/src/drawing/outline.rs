//! A shape's outline as a canvas's segments: Grida's path in the node's own space, put through the
//! node's transform and scaled to the screen.
use grida::cg::types::StrokeMarkerPreset as Mark;
use grida::math2::bezier::{CubicBezierWithTangents as Curve, subdivide};
use grida::math2::transform::AffineTransform;
use grida::math2::vector2::{add, distance, is_zero, normalize, sub};
use skia_safe::{Path, Point, path::Verb};
use view::wire::CanvasSegment;

/// The outline, and the box it stands in: its left and top edge, its right and bottom one.
pub struct Outline {
    pub segments: Vec<CanvasSegment>,
    pub from: [f32; 2],
    pub to: [f32; 2],
}

pub fn of(path: &Path, transform: &AffineTransform, scale: f32) -> Option<Outline> {
    let [[a, c, e], [b, d, f]] = transform.matrix;
    let mut from = [f32::INFINITY; 2];
    let mut to = [f32::NEG_INFINITY; 2];
    let mut at = |point: Point| {
        let placed = [
            (a * point.x + c * point.y + e) * scale,
            (b * point.x + d * point.y + f) * scale,
        ];
        for axis in 0..2 {
            from[axis] = from[axis].min(placed[axis]);
            to[axis] = to[axis].max(placed[axis]);
        }
        placed
    };
    let mut segments = Vec::new();
    let mut steps = path.iter();
    while let Some((verb, points)) = steps.next() {
        match (verb, points.as_slice()) {
            (Verb::Move, [to]) => segments.push(CanvasSegment::Move(at(*to))),
            (Verb::Line, [_, to]) => segments.push(CanvasSegment::Line(at(*to))),
            (Verb::Quad, [_, control, end]) => segments.push(CanvasSegment::Quadratic {
                control: at(*control),
                end: at(*end),
            }),
            (Verb::Conic, [start, control, end]) => {
                let weight = steps.conic_weight().unwrap_or(1.);
                let mut quads = [Point::default(); 9];
                Path::convert_conic_to_quads(*start, *control, *end, weight, &mut quads, 2)?;
                segments.extend(quads[1..].chunks(2).map(|quad| CanvasSegment::Quadratic {
                    control: at(quad[0]),
                    end: at(quad[1]),
                }));
            }
            (Verb::Cubic, [_, one, two, end]) => segments.push(CanvasSegment::Bezier {
                a: at(*one),
                b: at(*two),
                end: at(*end),
            }),
            (Verb::Close, _) => segments.push(CanvasSegment::Close),
            _ => {}
        }
    }
    (!segments.is_empty()).then_some(Outline { segments, from, to })
}

/// The outline moved by `by`.
pub fn moved(segments: Vec<CanvasSegment>, by: [f32; 2]) -> Vec<CanvasSegment> {
    let to = |[x, y]: [f32; 2]| [x + by[0], y + by[1]];
    let moved = |segment| match segment {
        CanvasSegment::Move(end) => CanvasSegment::Move(to(end)),
        CanvasSegment::Line(end) => CanvasSegment::Line(to(end)),
        CanvasSegment::Quadratic { control, end } => CanvasSegment::Quadratic {
            control: to(control),
            end: to(end),
        },
        CanvasSegment::Bezier { a, b, end } => CanvasSegment::Bezier {
            a: to(a),
            b: to(b),
            end: to(end),
        },
        other => other,
    };
    segments.into_iter().map(moved).collect()
}

fn segment(c: Curve) -> CanvasSegment {
    let straight = is_zero(c.ta) && is_zero(c.tb);
    match straight {
        true => CanvasSegment::Line(c.b),
        false => CanvasSegment::Bezier {
            a: add(&[c.a, c.ta]),
            b: add(&[c.b, c.tb]),
            end: c.b,
        },
    }
}

/// Grida's terminal markers (`shape/marker.rs`), in screen points. The tip and its
/// direction belong to the original path, not to the shaft cut short below it.
pub struct Ends {
    pub shaft: Vec<CanvasSegment>,
    pub tips: Vec<Tip>,
}

/// What stands at one end of a line.
pub struct Tip {
    pub path: Vec<CanvasSegment>,
    /// Whether it is lines as wide as the shaft, undashed, and not a shape that is filled.
    pub is_open: bool,
}

pub fn marked(path: &[CanvasSegment], presets: [Mark; 2], width: f32) -> Option<Ends> {
    let mut curves = contour(path);
    let first = *curves.first()?;
    let last = *curves.last()?;
    let mut tips = Vec::new();
    let mut cuts = [0.; 2];
    for (i, end) in [first, reversed(last)].into_iter().enumerate() {
        if !presets[i].has_marker() {
            continue;
        }
        let (path, cut) = terminal(end, presets[i], width)?;
        cuts[i] = cut;
        let is_open = presets[i].is_open();
        tips.push(Tip { path, is_open });
    }
    for cut in cuts {
        trim(&mut curves, cut);
        curves.reverse();
        for curve in &mut curves {
            *curve = reversed(*curve);
        }
    }
    let shaft = match curves.first() {
        None => path.to_vec(),
        Some(start) => std::iter::once(CanvasSegment::Move(start.a))
            .chain(curves.into_iter().map(segment))
            .collect(),
    };
    Some(Ends { shaft, tips })
}

fn terminal(end: Curve, preset: Mark, width: f32) -> Option<(Vec<CanvasSegment>, f32)> {
    use CanvasSegment::{Circle, Close, Line, Move};
    let delta = sub(&[end.b, end.a]);
    let direction = [end.ta, add(&[delta, end.tb]), delta]
        .into_iter()
        .find(|v| !is_zero(*v))?;
    let [x, y] = normalize(direction);
    let at = |back: f32, side: f32| {
        [
            end.a[0] + back * x + side * y,
            end.a[1] + back * y - side * x,
        ]
    };
    let rectangle = |depth, half: f32| {
        vec![
            Move(at(0., -half)),
            Line(at(depth, -half)),
            Line(at(depth, half)),
            Line(at(0., half)),
            Close,
        ]
    };
    let size = 3. * width;
    let half = 0.5 * width;
    Some(match preset {
        Mark::None => return None,
        Mark::RightTriangleOpen => (
            vec![Move(at(size, -size)), Line(end.a), Line(at(size, size))],
            half,
        ),
        Mark::EquilateralTriangle => {
            let depth = size * 0.8 * 1.5;
            let height = size * 0.8 * 0.866;
            (
                vec![
                    Move(end.a),
                    Line(at(depth, -height)),
                    Line(at(depth, height)),
                    Close,
                ],
                depth * half / height,
            )
        }
        Mark::Circle => {
            let radius = size * 0.6;
            (
                vec![Circle {
                    center: at(radius, 0.),
                    radius,
                }],
                radius - (radius * radius - half * half).sqrt(),
            )
        }
        Mark::Square => (rectangle(size * 1.2, size * 0.6), size * 1.2),
        Mark::Diamond => {
            let s = size * 0.85;
            (
                vec![
                    Move(end.a),
                    Line(at(s, -s)),
                    Line(at(2. * s, 0.)),
                    Line(at(s, s)),
                    Close,
                ],
                half,
            )
        }
        Mark::VerticalBar => (rectangle(width, width * 2.5), width),
    })
}

/// The first contour measured by Grida. A zero handle at either end of a line
/// keeps it a line; a quadratic has an exact cubic representation.
fn contour(path: &[CanvasSegment]) -> Vec<Curve> {
    let mut edges = Vec::new();
    let mut origin = [0.; 2];
    let mut a = origin;
    for segment in path {
        let (b, ta, tb) = match *segment {
            CanvasSegment::Move(p) if edges.is_empty() => {
                origin = p;
                a = p;
                continue;
            }
            CanvasSegment::Line(p) => (p, [0.; 2], [0.; 2]),
            CanvasSegment::Quadratic { control, end } => {
                let handle = |p| sub(&[control, p]).map(|x| x * 2. / 3.);
                (end, handle(a), handle(end))
            }
            CanvasSegment::Bezier {
                a: first,
                b: second,
                end,
            } => (end, sub(&[first, a]), sub(&[second, end])),
            CanvasSegment::Close => (origin, [0.; 2], [0.; 2]),
            _ => break,
        };
        let empty = a == b && is_zero(ta) && is_zero(tb);
        if !empty {
            edges.push(Curve { a, b, ta, tb });
        }
        a = b;
    }
    edges
}

fn reversed(c: Curve) -> Curve {
    Curve {
        a: c.b,
        b: c.a,
        ta: c.tb,
        tb: c.ta,
    }
}

fn trim(curves: &mut Vec<Curve>, mut cut: f32) {
    if cut <= 0. {
        return;
    }
    let mut consumed = 0;
    for c in curves.iter_mut() {
        let straight = is_zero(c.ta) && is_zero(c.tb);
        if straight {
            let length = distance(c.a, c.b);
            if length > cut {
                c.a = add(&[c.a, sub(&[c.b, c.a]).map(|x| x * (cut / length))]);
                break;
            }
            cut -= length;
        } else if let Some(t) = at_length(*c, &mut cut, 0., 1.) {
            *c = subdivide(c, t).1;
            break;
        }
        consumed += 1;
    }
    curves.drain(..consumed);
}

/// Locate a cut along a curve to a hundredth of a screen point. The chord and
/// control polygon bound the length, so whole pieces can be skipped.
fn at_length(c: Curve, left: &mut f32, start: f32, stop: f32) -> Option<f32> {
    let lower = distance(c.a, c.b);
    let u = add(&[c.a, c.ta]);
    let v = add(&[c.b, c.tb]);
    let upper = distance(c.a, u) + distance(u, v) + distance(v, c.b);
    let middle = (start + stop) * 0.5;
    let resolved = !upper.is_finite()
        || upper <= 0.01
        || (upper <= *left && upper - lower <= 0.01)
        || middle == start
        || middle == stop;
    if resolved {
        let length = (lower + upper) * 0.5;
        if length > *left {
            return Some(start + (stop - start) * (*left / length));
        }
        *left -= length;
        return None;
    }
    let (a, b) = subdivide(&c, 0.5);
    at_length(a, left, start, middle).or_else(|| at_length(b, left, middle, stop))
}
