use crate::{PathBuilder, PathDirection, PathFillType, Point, RRect, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move,
    Line,
    Quad,
    Conic,
    Cubic,
    Close,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    verbs: Vec<Verb>,
    points: Vec<Point>,
    weights: Vec<f32>,
    fill: PathFillType,
}

impl AsRef<RRect> for RRect {
    fn as_ref(&self) -> &RRect {
        self
    }
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn rect(rect: impl AsRef<Rect>, dir: impl Into<Option<PathDirection>>) -> Self {
        PathBuilder::new().add_rect(rect, dir, None).detach()
    }
    pub fn oval(rect: impl AsRef<Rect>, dir: impl Into<Option<PathDirection>>) -> Self {
        PathBuilder::new().add_oval(rect, dir, None).detach()
    }
    pub fn rrect(rrect: impl AsRef<RRect>, dir: impl Into<Option<PathDirection>>) -> Self {
        PathBuilder::new().add_rrect(rrect, dir, None).detach()
    }
    pub fn circle(center: impl Into<Point>, radius: f32, dir: impl Into<Option<PathDirection>>) -> Self {
        let c = center.into();
        Self::oval(Rect::new(c.x - radius, c.y - radius, c.x + radius, c.y + radius), dir)
    }
    pub fn polygon(
        points: &[Point],
        closed: bool,
        fill: impl Into<Option<PathFillType>>,
        _volatile: impl Into<Option<bool>>,
    ) -> Self {
        let mut b = PathBuilder::new();
        for (i, p) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(*p);
            } else {
                b.line_to(*p);
            }
        }
        if closed && !points.is_empty() {
            b.close();
        }
        b.set_fill_type(fill.into().unwrap_or_default());
        b.detach()
    }
    pub fn from_svg(svg: impl AsRef<str>) -> Option<Self> {
        use svgtypes::SimplePathSegment as S;
        let mut b = PathBuilder::new();
        for segment in svgtypes::SimplifyingPathParser::from(svg.as_ref()) {
            let p = |x: f64, y: f64| Point::new(x as f32, y as f32);
            match segment.ok()? {
                S::MoveTo { x, y } => b.move_to(p(x, y)),
                S::LineTo { x, y } => b.line_to(p(x, y)),
                S::Quadratic { x1, y1, x, y } => b.quad_to(p(x1, y1), p(x, y)),
                S::CurveTo { x1, y1, x2, y2, x, y } => b.cubic_to(p(x1, y1), p(x2, y2), p(x, y)),
                S::ClosePath => b.close(),
            };
        }
        Some(b.detach())
    }
    pub fn fill_type(&self) -> PathFillType {
        self.fill
    }
    pub fn set_fill_type(&mut self, fill: PathFillType) -> &mut Self {
        self.fill = fill;
        self
    }
    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }
    pub fn count_points(&self) -> usize {
        self.points.len()
    }
    pub fn count_verbs(&self) -> usize {
        self.verbs.len()
    }
    pub fn points(&self) -> &[Point] {
        &self.points
    }
    pub fn verbs(&self) -> &[Verb] {
        &self.verbs
    }
    pub fn is_last_contour_closed(&self) -> bool {
        self.verbs.last() == Some(&Verb::Close)
    }
    pub fn bounds(&self) -> Rect {
        let mut it = self.points.iter();
        let Some(first) = it.next() else {
            return Rect::default();
        };
        it.fold(Rect::new(first.x, first.y, first.x, first.y), |r, p| {
            Rect::new(r.left.min(p.x), r.top.min(p.y), r.right.max(p.x), r.bottom.max(p.y))
        })
    }
    /// The box the outline itself stands in, which the points that bend it may stand out of.
    pub fn compute_tight_bounds(&self) -> Rect {
        let mut reach: Option<Rect> = None;
        let mut meets = |p: Point| {
            let at = Rect::new(p.x, p.y, p.x, p.y);
            reach = Some(reach.map_or(at, |r| {
                Rect::new(r.left.min(p.x), r.top.min(p.y), r.right.max(p.x), r.bottom.max(p.y))
            }));
        };
        let mut steps = self.iter();
        while let Some((verb, points)) = steps.next() {
            match (verb, points.as_slice()) {
                (Verb::Conic, &[start, bend, end]) => {
                    let mut quads = [Point::default(); 9];
                    let weight = steps.conic_weight().unwrap_or(1.);
                    Self::convert_conic_to_quads(start, bend, end, weight, &mut quads, 2);
                    for at in (0..8).step_by(2) {
                        turns(&quads[at..at + 3]).for_each(&mut meets);
                    }
                }
                (_, points) => turns(points).for_each(&mut meets),
            }
        }
        reach.unwrap_or_default()
    }
    pub fn move_to(&mut self, p: impl Into<Point>) -> &mut Self {
        self.verbs.push(Verb::Move);
        self.points.push(p.into());
        self
    }
    pub fn line_to(&mut self, p: impl Into<Point>) -> &mut Self {
        self.verbs.push(Verb::Line);
        self.points.push(p.into());
        self
    }
    pub fn quad_to(&mut self, c: impl Into<Point>, p: impl Into<Point>) -> &mut Self {
        self.verbs.push(Verb::Quad);
        self.points.extend([c.into(), p.into()]);
        self
    }
    pub fn conic_to(&mut self, c: impl Into<Point>, p: impl Into<Point>, w: f32) -> &mut Self {
        self.verbs.push(Verb::Conic);
        self.points.extend([c.into(), p.into()]);
        self.weights.push(w);
        self
    }
    pub fn cubic_to(&mut self, c1: impl Into<Point>, c2: impl Into<Point>, p: impl Into<Point>) -> &mut Self {
        self.verbs.push(Verb::Cubic);
        self.points.extend([c1.into(), c2.into(), p.into()]);
        self
    }
    pub fn close(&mut self) -> &mut Self {
        if !self.verbs.is_empty() && self.verbs.last() != Some(&Verb::Close) {
            self.verbs.push(Verb::Close);
        }
        self
    }
    pub fn add_path(&mut self, other: &Path, _mode: impl Into<Option<()>>) -> &mut Self {
        self.verbs.extend_from_slice(&other.verbs);
        self.points.extend_from_slice(&other.points);
        self.weights.extend_from_slice(&other.weights);
        self
    }
    pub fn iter(&self) -> Iter<'_> {
        Iter::new(self, false)
    }
    pub fn convert_conic_to_quads(
        p0: impl Into<Point>,
        p1: impl Into<Point>,
        p2: impl Into<Point>,
        w: f32,
        pts: &mut [Point],
        pow2: usize,
    ) -> Option<usize> {
        let mut quads = vec![(p0.into(), p1.into(), p2.into(), w)];
        for _ in 0..pow2 {
            quads = quads.into_iter().flat_map(|q| chop(q)).collect();
        }
        if pts.len() < 1 + 2 * quads.len() {
            return None;
        }
        pts[0] = quads[0].0;
        for (i, q) in quads.iter().enumerate() {
            pts[1 + 2 * i] = q.1;
            pts[2 + 2 * i] = q.2;
        }
        Some(quads.len())
    }
}

/// Both ends of a line or a curve, and where between them it turns back across or down.
fn turns(points: &[Point]) -> impl Iterator<Item = Point> + '_ {
    let along = |axis: fn(&Point) -> f32| {
        let p: Vec<f32> = points.iter().map(axis).collect();
        // The curve's slope is a t² + b t + c.
        let (a, b, c) = match p.as_slice() {
            [p0, p1, p2] => (0., p0 - 2. * p1 + p2, p1 - p0),
            [p0, p1, p2, p3] => {
                (p3 - 3. * p2 + 3. * p1 - p0, 2. * (p2 - 2. * p1 + p0), p1 - p0)
            }
            _ => (0., 0., 0.),
        };
        let root = (b * b - 4. * a * c).max(0.).sqrt();
        match a.abs() > 1e-6 {
            true => [(-b - root) / (2. * a), (-b + root) / (2. * a)],
            false => [-c / b, f32::NAN],
        }
    };
    let stops = along(|p| p.x).into_iter().chain(along(|p| p.y)).filter(|t| *t > 0. && *t < 1.);
    let mix = |t: f32, from: Point, to: Point| {
        Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
    };
    let at = move |t: f32| {
        let mut left = points.to_vec();
        while left.len() > 1 {
            left = left.windows(2).map(|two| mix(t, two[0], two[1])).collect();
        }
        left.first().copied()
    };
    let ends = points.first().into_iter().chain(points.last()).copied();
    ends.chain(stops.filter_map(at))
}

fn chop((p0, p1, p2, w): (Point, Point, Point, f32)) -> [(Point, Point, Point, f32); 2] {
    let s = 1. / (1. + w);
    let a = Point::new((p0.x + w * p1.x) * s, (p0.y + w * p1.y) * s);
    let b = Point::new((w * p1.x + p2.x) * s, (w * p1.y + p2.y) * s);
    let m = Point::new((p0.x + 2. * w * p1.x + p2.x) * 0.5 * s, (p0.y + 2. * w * p1.y + p2.y) * 0.5 * s);
    let nw = (0.5 + w * 0.5).sqrt();
    [(p0, a, m, nw), (m, b, p2, nw)]
}

pub struct Iter<'a> {
    path: &'a Path,
    verb: usize,
    point: usize,
    weight: usize,
    last: Point,
    start: Point,
    conic: Option<f32>,
}

impl<'a> Iter<'a> {
    pub fn new(path: &'a Path, _force_close: bool) -> Self {
        Self { path, verb: 0, point: 0, weight: 0, last: Point::default(), start: Point::default(), conic: None }
    }
    pub fn conic_weight(&self) -> Option<f32> {
        self.conic
    }
    fn take(&mut self, n: usize) -> Vec<Point> {
        let mut out = vec![self.last];
        out.extend_from_slice(&self.path.points[self.point..self.point + n]);
        self.point += n;
        self.last = *out.last().unwrap();
        out
    }
}

impl Iterator for Iter<'_> {
    type Item = (Verb, Vec<Point>);
    fn next(&mut self) -> Option<Self::Item> {
        let verb = *self.path.verbs.get(self.verb)?;
        self.verb += 1;
        self.conic = None;
        let pts = match verb {
            Verb::Move => {
                let p = self.path.points[self.point];
                self.point += 1;
                self.last = p;
                self.start = p;
                vec![p]
            }
            Verb::Line => self.take(1),
            Verb::Quad => self.take(2),
            Verb::Conic => {
                self.conic = Some(self.path.weights[self.weight]);
                self.weight += 1;
                self.take(2)
            }
            Verb::Cubic => self.take(3),
            Verb::Close | Verb::Done => {
                self.last = self.start;
                vec![]
            }
        };
        Some((verb, pts))
    }
}
