//! Scene geometry as canvas commands: each primitive with its group's transform applied, painted in
//! a box of its own that holds every point it draws, widened by half its widest stroke, and drawn at
//! the scale its block is shown at.
use gpui::{Hsla, Rgba};
use rusty_mermaid_core::{self as mermaid, MarkerPath, PathSegment, Point};
use std::f64::consts::{FRAC_PI_2, TAU};
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    pub const IDENTITY: Self = Self {
        a: 1.,
        b: 0.,
        c: 0.,
        d: 1.,
        e: 0.,
        f: 0.,
    };

    pub fn then(self, inner: mermaid::Transform) -> Self {
        let inner = match inner {
            mermaid::Transform::Identity => Self::IDENTITY,
            mermaid::Transform::Translate(x, y) => Self {
                e: x,
                f: y,
                ..Self::IDENTITY
            },
            mermaid::Transform::Scale(x, y) => Self {
                a: x,
                d: y,
                ..Self::IDENTITY
            },
            mermaid::Transform::Rotate { degrees, cx, cy } => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                Self {
                    a: cos,
                    b: sin,
                    c: -sin,
                    d: cos,
                    e: cx - cos * cx + sin * cy,
                    f: cy - sin * cx - cos * cy,
                }
            }
        };
        Self {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    pub fn apply(self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    fn keeps_axes(self) -> bool {
        self.b == 0. && self.c == 0.
    }

    fn scale(self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    fn rotation(self) -> f64 {
        self.b.atan2(self.a)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Seg {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Quad(Point, Point),
    Ellipse {
        center: Point,
        radius: [f64; 2],
        rotation: f64,
    },
    Close,
}

#[derive(Clone, Debug, PartialEq)]
enum Geometry {
    Rect {
        at: Point,
        size: [f64; 2],
        radius: f64,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    Path(Vec<Seg>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub color: Hsla,
    pub width: f64,
    pub dash: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Mark {
    geometry: Geometry,
    fill: Option<Hsla>,
    stroke: Option<Stroke>,
}

#[derive(Clone, Debug, Default)]
pub struct Shape {
    marks: Vec<Mark>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Boxed {
    pub origin: [f32; 2],
    pub size: [f32; 2],
    marks: Vec<Mark>,
}

impl Boxed {
    pub fn outline_past(&self, scene: [f32; 2]) -> f32 {
        let outlines = self.marks.iter().filter(|mark| mark.goes_round());
        let half_outline = half_stroke(outlines) as f32;
        let [across, down] = [0, 1].map(|axis| {
            let end = self.origin[axis] + self.size[axis];
            (-self.origin[axis]).max(end - scene[axis])
        });
        across.max(down).clamp(0., half_outline)
    }

    pub fn commands(&self, scale: f32) -> Vec<CanvasCommand> {
        let origin = Point::new(f64::from(self.origin[0]), f64::from(self.origin[1]));
        let scale = f64::from(scale);
        (self.marks.iter())
            .map(|mark| mark.command(origin, scale))
            .collect()
    }
}

impl Shape {
    pub fn rect(
        &mut self,
        bbox: &mermaid::BBox,
        radius: f64,
        t: Affine,
        fill: Option<Hsla>,
        stroke: Option<Stroke>,
    ) {
        let corners = [
            Point::new(bbox.left(), bbox.top()),
            Point::new(bbox.right(), bbox.top()),
            Point::new(bbox.right(), bbox.bottom()),
            Point::new(bbox.left(), bbox.bottom()),
        ];
        let geometry = match t.keeps_axes() {
            true => {
                let (from, to) = (t.apply(corners[0]), t.apply(corners[2]));
                Geometry::Rect {
                    at: Point::new(from.x.min(to.x), from.y.min(to.y)),
                    size: [(to.x - from.x).abs(), (to.y - from.y).abs()],
                    radius: radius * t.scale(),
                }
            }
            false => Geometry::Path(polygon(&corners, t)),
        };
        self.mark(geometry, fill, stroke, t);
    }

    pub fn circle(
        &mut self,
        center: Point,
        radius: f64,
        t: Affine,
        fill: Option<Hsla>,
        stroke: Option<Stroke>,
    ) {
        let geometry = Geometry::Circle {
            center: t.apply(center),
            radius: radius * t.scale(),
        };
        self.mark(geometry, fill, stroke, t);
    }

    pub fn ellipse(
        &mut self,
        center: Point,
        radius: [f64; 2],
        t: Affine,
        fill: Option<Hsla>,
        stroke: Option<Stroke>,
    ) {
        let scale = t.scale();
        let ellipse = Seg::Ellipse {
            center: t.apply(center),
            radius: [radius[0] * scale, radius[1] * scale],
            rotation: t.rotation(),
        };
        self.mark(Geometry::Path(vec![ellipse, Seg::Close]), fill, stroke, t);
    }

    pub fn path(
        &mut self,
        segments: &[PathSegment],
        t: Affine,
        fill: Option<Hsla>,
        stroke: Option<Stroke>,
    ) {
        self.mark(Geometry::Path(path(segments, t)), fill, stroke, t);
    }

    pub fn polygon(
        &mut self,
        points: &[Point],
        t: Affine,
        fill: Option<Hsla>,
        stroke: Option<Stroke>,
    ) {
        self.mark(Geometry::Path(polygon(points, t)), fill, stroke, t);
    }

    pub fn marker(&mut self, marker: MarkerPath, t: Affine, color: Hsla, background: Hsla) {
        let line = |width: f64| Stroke {
            color,
            width,
            dash: Vec::new(),
        };
        match marker {
            MarkerPath::FillPolygon { points } => self.polygon(&points, t, Some(color), None),
            MarkerPath::StrokePolyline {
                points,
                width,
                closed,
            } => {
                let mut segments = polyline(&points, t);
                if closed {
                    segments.push(Seg::Close);
                }
                self.mark(Geometry::Path(segments), None, Some(line(width)), t);
            }
            MarkerPath::FillAndStrokePolygon {
                points,
                stroke_width,
                fill_is_marker_color,
            } => {
                let fill = match fill_is_marker_color {
                    true => color,
                    false => background,
                };
                self.polygon(&points, t, Some(fill), Some(line(stroke_width)));
            }
            MarkerPath::FillCircle { center, radius } => {
                self.circle(center, radius, t, Some(color), None)
            }
            MarkerPath::StrokeCurves { curves, width } => {
                let segments = (curves.iter())
                    .flat_map(|[from, control, to]| {
                        [
                            Seg::Move(t.apply(*from)),
                            Seg::Quad(t.apply(*control), t.apply(*to)),
                        ]
                    })
                    .collect();
                self.mark(Geometry::Path(segments), None, Some(line(width)), t);
            }
        }
    }

    fn mark(&mut self, geometry: Geometry, fill: Option<Hsla>, stroke: Option<Stroke>, t: Affine) {
        let stroke = stroke.map(|stroke| Stroke {
            width: stroke.width * t.scale(),
            dash: stroke.dash.iter().map(|dash| dash * t.scale()).collect(),
            ..stroke
        });
        self.marks.push(Mark {
            geometry,
            fill,
            stroke,
        });
    }

    pub fn boxed(self) -> Option<Boxed> {
        let points: Vec<Point> = self.marks.iter().flat_map(Mark::reach).collect();
        let half_stroke = half_stroke(self.marks.iter());
        let first = points.first()?;
        let (mut low, mut high) = (*first, *first);
        for point in &points {
            low = Point::new(low.x.min(point.x), low.y.min(point.y));
            high = Point::new(high.x.max(point.x), high.y.max(point.y));
        }
        let origin = Point::new(low.x - half_stroke, low.y - half_stroke);
        let size = [
            high.x - low.x + 2. * half_stroke,
            high.y - low.y + 2. * half_stroke,
        ];
        let paints_nothing = size[0] <= 0. || size[1] <= 0.;
        if paints_nothing {
            return None;
        }
        Some(Boxed {
            origin: [origin.x as f32, origin.y as f32],
            size: [size[0] as f32, size[1] as f32],
            marks: self.marks,
        })
    }
}

fn half_stroke<'a>(marks: impl Iterator<Item = &'a Mark>) -> f64 {
    marks
        .filter_map(|mark| mark.stroke.as_ref())
        .map(|stroke| stroke.width / 2.)
        .fold(0., f64::max)
}

impl Mark {
    fn goes_round(&self) -> bool {
        match &self.geometry {
            Geometry::Rect { .. } | Geometry::Circle { .. } => true,
            Geometry::Path(segments) => segments.last() == Some(&Seg::Close),
        }
    }

    fn reach(&self) -> Vec<Point> {
        match &self.geometry {
            Geometry::Rect { at, size, .. } => {
                vec![*at, Point::new(at.x + size[0], at.y + size[1])]
            }
            Geometry::Circle { center, radius } => around(*center, [*radius, *radius]),
            Geometry::Path(segments) => segments.iter().flat_map(Seg::reach).collect(),
        }
    }

    fn command(&self, origin: Point, scale: f64) -> CanvasCommand {
        let at = |p: Point| {
            [
                ((p.x - origin.x) * scale) as f32,
                ((p.y - origin.y) * scale) as f32,
            ]
        };
        let shape = match &self.geometry {
            Geometry::Rect {
                at: corner,
                size,
                radius,
            } => CanvasShape::Rectangle {
                position: at(*corner),
                size: [(size[0] * scale) as f32, (size[1] * scale) as f32],
                radius: [(radius * scale) as f32; 4],
            },
            Geometry::Circle { center, radius } => CanvasShape::Circle {
                center: at(*center),
                radius: (radius * scale) as f32,
            },
            Geometry::Path(segments) => {
                CanvasShape::Path(segments.iter().map(|seg| seg.canvas(&at, scale)).collect())
            }
        };
        let stroke = self.stroke.as_ref().map(|stroke| CanvasStroke {
            color: stroke.color,
            width: (stroke.width * scale) as f32,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Round,
            dash: (stroke.dash.iter())
                .map(|dash| (dash * scale) as f32)
                .collect(),
            dash_offset: 0,
        });
        CanvasCommand::Draw {
            shape,
            fill: self.fill,
            even_odd: false,
            stroke,
        }
    }
}

impl Seg {
    fn reach(&self) -> Vec<Point> {
        match self {
            Seg::Move(p) | Seg::Line(p) => vec![*p],
            Seg::Cubic(a, b, end) => vec![*a, *b, *end],
            Seg::Quad(control, end) => vec![*control, *end],
            Seg::Ellipse { center, radius, .. } => {
                let most = radius[0].max(radius[1]);
                around(*center, [most, most])
            }
            Seg::Close => Vec::new(),
        }
    }

    fn canvas(&self, at: &impl Fn(Point) -> [f32; 2], scale: f64) -> CanvasSegment {
        match self {
            Seg::Move(p) => CanvasSegment::Move(at(*p)),
            Seg::Line(p) => CanvasSegment::Line(at(*p)),
            Seg::Cubic(a, b, end) => CanvasSegment::Bezier {
                a: at(*a),
                b: at(*b),
                end: at(*end),
            },
            Seg::Quad(control, end) => CanvasSegment::Quadratic {
                control: at(*control),
                end: at(*end),
            },
            Seg::Ellipse {
                center,
                radius,
                rotation,
            } => CanvasSegment::Ellipse {
                center: at(*center),
                radius: [(radius[0] * scale) as f32, (radius[1] * scale) as f32],
                rotation: *rotation as f32,
                start: 0.,
                end: TAU as f32,
            },
            Seg::Close => CanvasSegment::Close,
        }
    }
}

fn around(center: Point, radius: [f64; 2]) -> Vec<Point> {
    vec![
        Point::new(center.x - radius[0], center.y - radius[1]),
        Point::new(center.x + radius[0], center.y + radius[1]),
    ]
}

fn polyline(points: &[Point], t: Affine) -> Vec<Seg> {
    (points.iter().enumerate())
        .map(|(at, point)| match at {
            0 => Seg::Move(t.apply(*point)),
            _ => Seg::Line(t.apply(*point)),
        })
        .collect()
}

fn polygon(points: &[Point], t: Affine) -> Vec<Seg> {
    let mut segments = polyline(points, t);
    segments.push(Seg::Close);
    segments
}

fn path(segments: &[PathSegment], t: Affine) -> Vec<Seg> {
    let mut drawn = Vec::new();
    let mut pen = Point::new(0., 0.);
    let mut start = pen;
    for segment in segments {
        match *segment {
            PathSegment::MoveTo(p) => {
                (pen, start) = (p, p);
                drawn.push(Seg::Move(t.apply(p)));
            }
            PathSegment::LineTo(p) => {
                pen = p;
                drawn.push(Seg::Line(t.apply(p)));
            }
            PathSegment::CubicTo { cp1, cp2, to } => {
                pen = to;
                drawn.push(Seg::Cubic(t.apply(cp1), t.apply(cp2), t.apply(to)));
            }
            PathSegment::QuadTo { cp, to } => {
                pen = to;
                drawn.push(Seg::Quad(t.apply(cp), t.apply(to)));
            }
            PathSegment::ArcTo {
                rx,
                ry,
                rotation,
                large_arc,
                sweep,
                to,
            } => {
                let arc = Arc {
                    from: pen,
                    radius: [rx, ry],
                    rotation,
                    large_arc,
                    sweep,
                    to,
                };
                for [a, b, end] in arc.cubics() {
                    drawn.push(Seg::Cubic(t.apply(a), t.apply(b), t.apply(end)));
                }
                pen = to;
            }
            PathSegment::Close => {
                pen = start;
                drawn.push(Seg::Close);
            }
        }
    }
    drawn
}

struct Arc {
    from: Point,
    radius: [f64; 2],
    rotation: f64,
    large_arc: bool,
    sweep: bool,
    to: Point,
}

impl Arc {
    fn cubics(&self) -> Vec<[Point; 3]> {
        let (from, to) = (self.from, self.to);
        let (mut rx, mut ry) = (self.radius[0].abs(), self.radius[1].abs());
        let no_turn = rx == 0. || ry == 0.;
        if no_turn {
            return vec![[from, to, to]];
        }
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        let (dx, dy) = ((from.x - to.x) / 2., (from.y - to.y) / 2.);
        let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        let stretch = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
        if stretch > 1. {
            rx *= stretch.sqrt();
            ry *= stretch.sqrt();
        }
        let (rx2, ry2) = (rx * rx, ry * ry);
        let spread = (rx2 * y1 * y1 + ry2 * x1 * x1).max(f64::MIN_POSITIVE);
        let reach = ((rx2 * ry2 - rx2 * y1 * y1 - ry2 * x1 * x1).max(0.) / spread).sqrt();
        let side = match self.large_arc == self.sweep {
            true => -reach,
            false => reach,
        };
        let (cx1, cy1) = (side * rx * y1 / ry, -side * ry * x1 / rx);
        let center = Point::new(
            cos * cx1 - sin * cy1 + (from.x + to.x) / 2.,
            sin * cx1 + cos * cy1 + (from.y + to.y) / 2.,
        );
        let angle =
            |ux: f64, uy: f64, vx: f64, vy: f64| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        let (ux, uy) = ((x1 - cx1) / rx, (y1 - cy1) / ry);
        let (vx, vy) = ((-x1 - cx1) / rx, (-y1 - cy1) / ry);
        let first = angle(1., 0., ux, uy);
        let turned = angle(ux, uy, vx, vy);
        let turned = match (self.sweep, turned > 0.) {
            (false, true) => turned - TAU,
            (true, false) => turned + TAU,
            _ => turned,
        };
        let quarters = (turned.abs() / FRAC_PI_2).ceil().max(1.) as usize;
        let step = turned / quarters as f64;
        let handle = 4. / 3. * (step / 4.).tan();
        let on = |theta: f64| {
            let (s, c) = theta.sin_cos();
            Point::new(
                center.x + rx * c * cos - ry * s * sin,
                center.y + rx * c * sin + ry * s * cos,
            )
        };
        let along = |theta: f64| {
            let (s, c) = theta.sin_cos();
            (-rx * s * cos - ry * c * sin, -rx * s * sin + ry * c * cos)
        };
        (0..quarters)
            .map(|quarter| {
                let (start, end) = (
                    first + step * quarter as f64,
                    first + step * (quarter + 1) as f64,
                );
                let (p0, p1) = (on(start), on(end));
                let (d0, d1) = (along(start), along(end));
                [
                    Point::new(p0.x + handle * d0.0, p0.y + handle * d0.1),
                    Point::new(p1.x - handle * d1.0, p1.y - handle * d1.1),
                    p1,
                ]
            })
            .collect()
    }
}

pub fn color(color: mermaid::Color, opacity: Option<f64>) -> Hsla {
    let channel = |value: u8| f32::from(value) / 255.;
    Hsla::from(Rgba {
        r: channel(color.r),
        g: channel(color.g),
        b: channel(color.b),
        a: channel(color.a) * opacity.unwrap_or(1.) as f32,
    })
}

#[cfg(test)]
#[path = "shapes/tests.rs"]
mod tests;
