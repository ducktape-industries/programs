//! Areas bounded by drawing paths, in screen points. Only operations which cut one
//! area with another turn curves into line segments. Opposite winding preserves holes.
use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::{simplify::SimplifyShape, single::SingleFloatOverlay};
use kurbo::{BezPath, Cap, Join, PathEl, Point, Stroke, flatten, stroke};
use view_wire::{CanvasLineCap, CanvasLineJoin, CanvasSegment as Segment, CanvasStroke};

pub use i_overlay::core::overlay_rule::OverlayRule as Operation;

const PRECISION: f64 = 1. / 32.;

type Ring = Vec<[f64; 2]>;

/// Closed contours whose interior follows the nonzero winding rule.
#[derive(Default)]
pub struct Area(Vec<Ring>);

fn point([x, y]: [f32; 2]) -> Point {
    Point::new(x.into(), y.into())
}

fn pair(p: Point) -> [f32; 2] {
    [p.x as f32, p.y as f32]
}

fn curves(path: &[Segment]) -> Option<BezPath> {
    let mut curves = BezPath::new();
    for step in path {
        match *step {
            Segment::Move(to) => curves.move_to(point(to)),
            Segment::Line(to) if !curves.elements().is_empty() => curves.line_to(point(to)),
            Segment::Quadratic { control, end } if !curves.elements().is_empty() => {
                curves.quad_to(point(control), point(end))
            }
            Segment::Bezier { a, b, end } if !curves.elements().is_empty() => {
                curves.curve_to(point(a), point(b), point(end))
            }
            Segment::Close if !curves.elements().is_empty() => curves.close_path(),
            _ => return None,
        }
    }
    curves.is_finite().then_some(curves)
}

fn precision(path: &BezPath) -> f64 {
    use kurbo::Shape;
    let bounds = path.bounding_box();
    PRECISION.max(bounds.width().max(bounds.height()) * f64::from(f32::EPSILON))
}

impl Area {
    pub fn of(path: &[Segment], even_odd: bool) -> Option<Self> {
        let path = curves(path)?;
        let mut rings = Vec::new();
        let mut ring = Ring::new();
        let mut finish = |points: &mut Ring| {
            if points.len() >= 3 {
                rings.push(std::mem::take(points));
            }
            points.clear();
        };
        flatten(path.iter(), precision(&path), |step| match step {
            PathEl::MoveTo(p) => {
                finish(&mut ring);
                ring.push([p.x, p.y]);
            }
            PathEl::LineTo(p) => ring.push([p.x, p.y]),
            _ => {}
        });
        finish(&mut ring);
        let normalize = even_odd && !rings.is_empty();
        if normalize {
            rings = rings
                .simplify_shape(FillRule::EvenOdd)
                .into_iter()
                .flatten()
                .collect();
        }
        Some(Self(rings))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn combine(&self, other: &Self, how: Operation) -> Self {
        if self.0.is_empty() {
            return match how {
                Operation::Union | Operation::Xor => Self(other.0.clone()),
                _ => Self::default(),
            };
        }
        if other.0.is_empty() {
            return match how {
                Operation::Intersect => Self::default(),
                _ => Self(self.0.clone()),
            };
        }
        let shapes = self.0.overlay(&other.0, how, FillRule::NonZero);
        Self(shapes.into_iter().flatten().collect())
    }

    pub fn path(&self) -> Vec<Segment> {
        let mut path = Vec::new();
        for ring in &self.0 {
            let mut points = ring.iter().map(|&[x, y]| [x as f32, y as f32]);
            if let Some(first) = points.next() {
                path.push(Segment::Move(first));
                path.extend(points.map(Segment::Line));
                path.push(Segment::Close);
            }
        }
        path
    }
}

pub fn expanded(path: &[Segment], line: &CanvasStroke, miter_limit: f32) -> Option<Vec<Segment>> {
    let path = curves(path)?;
    let cap = match line.cap {
        CanvasLineCap::Butt => Cap::Butt,
        CanvasLineCap::Round => Cap::Round,
        CanvasLineCap::Square => Cap::Square,
    };
    let join = match line.join {
        CanvasLineJoin::Miter => Join::Miter,
        CanvasLineJoin::Bevel => Join::Bevel,
        CanvasLineJoin::Round => Join::Round,
    };
    let valid = line.width.is_finite()
        && line.width > 0.
        && miter_limit.is_finite()
        && line.dash.iter().all(|d| d.is_finite() && *d >= 0.);
    if !valid {
        return None;
    }
    let mut style = Stroke::new(line.width.into())
        .with_caps(cap)
        .with_join(join)
        .with_miter_limit(miter_limit.max(1.).into());
    let tolerance = precision(&path);
    let lengths = || line.dash.iter().copied().map(f64::from);
    let period: f64 = lengths().sum();
    if period >= tolerance {
        let phase = f64::from(line.dash_offset) % period;
        style = style.with_dashes(phase, lengths());
    }
    let shape = stroke(path.iter(), &style, &Default::default(), tolerance);
    Some(
        shape
            .iter()
            .map(|step| match step {
                PathEl::MoveTo(p) => Segment::Move(pair(p)),
                PathEl::LineTo(p) => Segment::Line(pair(p)),
                PathEl::QuadTo(c, p) => Segment::Quadratic {
                    control: pair(c),
                    end: pair(p),
                },
                PathEl::CurveTo(a, b, p) => Segment::Bezier {
                    a: pair(a),
                    b: pair(b),
                    end: pair(p),
                },
                PathEl::ClosePath => Segment::Close,
            })
            .collect(),
    )
}

/// The part of a shape a stroke lies on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Inside,
    Center,
    Outside,
}

/// A shape and its border, disjoint for separate ink so opacity is applied once.
pub struct Bordered {
    pub body: Vec<Segment>,
    pub even_odd: bool,
    pub both: Vec<Segment>,
    pub edge: Vec<Segment>,
}

impl Bordered {
    pub fn stroke(
        path: Vec<Segment>,
        even_odd: bool,
        mut line: CanvasStroke,
        miter: f32,
        side: Side,
        separate: bool,
    ) -> Option<Self> {
        if side != Side::Center {
            line.width *= 2.;
        }
        let edge = expanded(&path, &line, miter)?;
        Self::of(path, even_odd, edge, side, separate)
    }

    pub fn of(
        path: Vec<Segment>,
        even_odd: bool,
        edge: Vec<Segment>,
        side: Side,
        separate: bool,
    ) -> Option<Self> {
        let direct = side == Side::Center && !separate;
        if direct {
            return Some(Self {
                body: path,
                even_odd,
                both: Vec::new(),
                edge,
            });
        }
        let body = Area::of(&path, even_odd)?;
        let edge = Area::of(&edge, false)?;
        let inside = || edge.combine(&body, Operation::Intersect).path();
        let outside = || edge.combine(&body, Operation::Difference).path();
        let split = separate && side != Side::Outside;
        Some(if split {
            Self {
                body: body.combine(&edge, Operation::Difference).path(),
                even_odd: false,
                both: inside(),
                edge: if side == Side::Inside {
                    Vec::new()
                } else {
                    outside()
                },
            }
        } else {
            Self {
                body: path,
                even_odd,
                both: Vec::new(),
                edge: if side == Side::Inside {
                    inside()
                } else {
                    outside()
                },
            }
        })
    }
}

#[cfg(test)]
mod tests;
