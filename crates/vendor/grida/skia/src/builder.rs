use crate::path::Verb;
use crate::{Path, PathDirection, PathFillType, Point, RRect, Rect};
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, TAU};

#[derive(Clone, Debug, Default)]
pub struct PathBuilder {
    path: Path,
}

impl PathBuilder {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, p: impl Into<Point>) -> &mut Self {
        self.path.move_to(p);
        self
    }
    pub fn line_to(&mut self, p: impl Into<Point>) -> &mut Self {
        self.path.line_to(p);
        self
    }
    pub fn quad_to(&mut self, c: impl Into<Point>, p: impl Into<Point>) -> &mut Self {
        self.path.quad_to(c, p);
        self
    }
    pub fn conic_to(&mut self, c: impl Into<Point>, p: impl Into<Point>, w: f32) -> &mut Self {
        self.path.conic_to(c, p, w);
        self
    }
    pub fn cubic_to(&mut self, c1: impl Into<Point>, c2: impl Into<Point>, p: impl Into<Point>) -> &mut Self {
        self.path.cubic_to(c1, c2, p);
        self
    }
    pub fn close(&mut self) -> &mut Self {
        self.path.close();
        self
    }
    pub fn set_fill_type(&mut self, fill: PathFillType) -> &mut Self {
        self.path.set_fill_type(fill);
        self
    }
    pub fn fill_type(&self) -> PathFillType {
        self.path.fill_type()
    }
    pub fn is_empty(&self) -> bool {
        self.path.is_empty()
    }
    pub fn add_path(&mut self, other: &Path, mode: impl Into<Option<()>>) -> &mut Self {
        self.path.add_path(other, mode);
        self
    }
    pub fn add_rect(&mut self, rect: impl AsRef<Rect>, dir: impl Into<Option<PathDirection>>, _start: impl Into<Option<usize>>) -> &mut Self {
        let r = *rect.as_ref();
        let corners = [(r.left, r.top), (r.right, r.top), (r.right, r.bottom), (r.left, r.bottom)];
        self.move_to(corners[0]);
        if dir.into().unwrap_or_default() == PathDirection::CW {
            for p in &corners[1..] {
                self.line_to(*p);
            }
        } else {
            for p in corners[1..].iter().rev() {
                self.line_to(*p);
            }
        }
        self.close()
    }
    pub fn add_oval(&mut self, rect: impl AsRef<Rect>, dir: impl Into<Option<PathDirection>>, _start: impl Into<Option<usize>>) -> &mut Self {
        let sweep = if dir.into().unwrap_or_default() == PathDirection::CW { TAU } else { -TAU };
        self.arc(*rect.as_ref(), 0., sweep, true);
        self.close()
    }
    pub fn add_circle(&mut self, center: impl Into<Point>, radius: f32, dir: impl Into<Option<PathDirection>>) -> &mut Self {
        let c = center.into();
        self.add_oval(Rect::new(c.x - radius, c.y - radius, c.x + radius, c.y + radius), dir, None)
    }
    pub fn add_rrect(&mut self, rrect: impl AsRef<RRect>, dir: impl Into<Option<PathDirection>>, _start: impl Into<Option<usize>>) -> &mut Self {
        let rr = *rrect.as_ref();
        let (r, q) = (*rr.rect(), *rr.radii());
        let (l, t, rt, b) = (r.left, r.top, r.right, r.bottom);
        if dir.into().unwrap_or_default() == PathDirection::CW {
            self.move_to((l, b - q[3].y));
            self.line_to((l, t + q[0].y)).corner((l, t), (l + q[0].x, t));
            self.line_to((rt - q[1].x, t)).corner((rt, t), (rt, t + q[1].y));
            self.line_to((rt, b - q[2].y)).corner((rt, b), (rt - q[2].x, b));
            self.line_to((l + q[3].x, b)).corner((l, b), (l, b - q[3].y));
        } else {
            self.move_to((l + q[0].x, t));
            self.corner((l, t), (l, t + q[0].y)).line_to((l, b - q[3].y));
            self.corner((l, b), (l + q[3].x, b)).line_to((rt - q[2].x, b));
            self.corner((rt, b), (rt, b - q[2].y)).line_to((rt, t + q[1].y));
            self.corner((rt, t), (rt - q[1].x, t));
        }
        self.close()
    }
    pub fn add_polygon(&mut self, points: &[Point], close: bool) -> &mut Self {
        self.path.add_path(&Path::polygon(points, close, None, None), None);
        self
    }
    pub fn arc_to(&mut self, oval: impl AsRef<Rect>, start_deg: f32, sweep_deg: f32, force_move: bool) -> &mut Self {
        self.arc(*oval.as_ref(), start_deg.to_radians(), sweep_deg.to_radians(), force_move || self.is_empty());
        self
    }
    pub fn add_arc(&mut self, oval: impl AsRef<Rect>, start_deg: f32, sweep_deg: f32) -> &mut Self {
        self.arc(*oval.as_ref(), start_deg.to_radians(), sweep_deg.to_radians(), true);
        self
    }
    pub fn detach(&mut self) -> Path {
        std::mem::take(&mut self.path)
    }
    pub fn snapshot(&self) -> Path {
        self.path.clone()
    }
    fn corner(&mut self, control: (f32, f32), to: (f32, f32)) -> &mut Self {
        self.conic_to(control, to, FRAC_1_SQRT_2)
    }
    fn arc(&mut self, oval: Rect, start: f32, sweep: f32, move_first: bool) {
        let (cx, cy, rx, ry) = (oval.center_x(), oval.center_y(), oval.width() / 2., oval.height() / 2.);
        let at = |a: f32, s: f32| Point::new(cx + rx * a.cos() * s, cy + ry * a.sin() * s);
        if move_first {
            self.move_to(at(start, 1.));
        } else {
            self.line_to(at(start, 1.));
        }
        let pieces = (sweep.abs() / FRAC_PI_2).ceil().max(1.) as usize;
        let step = sweep / pieces as f32;
        for i in 0..pieces {
            let a0 = start + step * i as f32;
            let h = step / 2.;
            self.conic_to(at(a0 + h, 1. / h.cos()), at(a0 + step, 1.), h.cos());
        }
    }
}

impl Path {
    pub(crate) fn with_corners(&self, r: f32) -> Path {
        let mut out = PathBuilder::new();
        let mut contour = Vec::new();
        let mut iter = self.iter();
        while let Some((verb, pts)) = iter.next() {
            let w = iter.conic_weight();
            if verb == Verb::Move && !contour.is_empty() {
                round(&std::mem::take(&mut contour), r, &mut out);
            }
            contour.push((verb, pts, w));
            if verb == Verb::Close {
                round(&std::mem::take(&mut contour), r, &mut out);
            }
        }
        round(&contour, r, &mut out);
        out.set_fill_type(self.fill_type());
        out.detach()
    }
}

type Segment = (Verb, Vec<Point>, Option<f32>);

fn round(c: &[Segment], r: f32, out: &mut PathBuilder) {
    let closed = c.last().map(|s| s.0) == Some(Verb::Close);
    let lines = c.iter().all(|s| matches!(s.0, Verb::Move | Verb::Line | Verb::Close));
    let mut v: Vec<Point> = c
        .iter()
        .filter_map(|s| match s.0 {
            Verb::Move => Some(s.1[0]),
            Verb::Line => Some(s.1[1]),
            _ => None,
        })
        .collect();
    if closed && v.len() > 1 && v.first() == v.last() {
        v.pop();
    }
    let n = v.len();
    if !lines || n < 3 {
        return replay(c, out);
    }
    let cut = |from: Point, to: Point| {
        let len = (to - from).length();
        if len == 0. { from } else { from.lerp(to, r.min(len / 2.) / len) }
    };
    if closed {
        out.move_to(cut(v[0], v[1]));
        for i in 1..=n {
            let vi = v[i % n];
            out.line_to(cut(vi, v[i - 1]));
            out.quad_to(vi, cut(vi, v[(i + 1) % n]));
        }
        out.close();
    } else {
        out.move_to(v[0]);
        for i in 1..n - 1 {
            out.line_to(cut(v[i], v[i - 1]));
            out.quad_to(v[i], cut(v[i], v[i + 1]));
        }
        out.line_to(v[n - 1]);
    }
}

fn replay(c: &[Segment], out: &mut PathBuilder) {
    for (verb, pts, w) in c {
        match verb {
            Verb::Move => out.move_to(pts[0]),
            Verb::Line => out.line_to(pts[1]),
            Verb::Quad => out.quad_to(pts[1], pts[2]),
            Verb::Conic => out.conic_to(pts[1], pts[2], w.unwrap_or(1.)),
            Verb::Cubic => out.cubic_to(pts[1], pts[2], pts[3]),
            Verb::Close | Verb::Done => out.close(),
        };
    }
}
