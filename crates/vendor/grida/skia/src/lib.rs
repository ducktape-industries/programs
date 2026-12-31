//! A geometry-only stand-in for the skia-safe calls Grida's model and shape builders make: paths as verbs and points, rects, rrects, conic arcs and the corner path effect.
//! Nothing here rasterizes, and boolean ops append instead of computing.
mod builder;
pub mod path;
mod rect;

pub use builder::PathBuilder;
pub use path::Path;
pub use rect::{RRect, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    fn lerp(self, to: Point, t: f32) -> Point {
        Point::new(self.x + (to.x - self.x) * t, self.y + (to.y - self.y) * t)
    }
    fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
}

impl std::ops::Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
}

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self { x, y }
    }
}

pub type Vector = Point;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IPoint {
    pub x: i32,
    pub y: i32,
}

impl IPoint {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PathFillType {
    #[default]
    Winding,
    EvenOdd,
    InverseWinding,
    InverseEvenOdd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathDirection {
    #[default]
    CW,
    CCW,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathOp {
    Difference,
    Intersect,
    Union,
    XOR,
    ReverseDifference,
}

pub fn op(one: &Path, two: &Path, _op: PathOp) -> Option<Path> {
    let mut builder = PathBuilder::new();
    builder.add_path(one, None);
    builder.add_path(two, None);
    builder.set_fill_type(two.fill_type());
    Some(builder.detach())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathEffect {
    corner: f32,
}

impl PathEffect {
    pub fn corner_path(radius: f32) -> Option<PathEffect> {
        (radius > 0.).then_some(PathEffect { corner: radius })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Paint {
    effect: Option<PathEffect>,
}

impl Paint {
    pub fn set_path_effect(&mut self, effect: impl Into<Option<PathEffect>>) -> &mut Self {
        self.effect = effect.into();
        self
    }
}

pub mod path_utils {
    use super::{Paint, Path, PathBuilder, Rect};

    pub fn fill_path_with_paint(
        src: &Path,
        paint: &Paint,
        dst: &mut PathBuilder,
        _cull: impl Into<Option<Rect>>,
        _matrix: impl Into<Option<()>>,
    ) -> bool {
        match paint.effect {
            Some(effect) => dst.add_path(&src.with_corners(effect.corner), None),
            None => dst.add_path(src, None),
        };
        true
    }
}

pub mod image {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CachingHint {
        Allow,
        Disallow,
    }
}
