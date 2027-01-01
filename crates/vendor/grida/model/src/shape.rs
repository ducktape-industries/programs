#[path = "../../upstream/grida/src/shape/corner.rs"]
pub mod corner;
#[path = "../../upstream/grida/src/shape/ellipse.rs"]
pub mod ellipse;
#[path = "../../upstream/grida/src/shape/ellipse_ring.rs"]
pub mod ellipse_ring;
#[path = "../../upstream/grida/src/shape/ellipse_ring_sector.rs"]
pub mod ellipse_ring_sector;
#[path = "../../upstream/grida/src/shape/ellipse_sector.rs"]
pub mod ellipse_sector;
#[path = "../../upstream/grida/src/shape/polygon.rs"]
pub mod polygon;
#[path = "../../upstream/grida/src/shape/rect.rs"]
pub mod rect;
#[path = "../../upstream/grida/src/shape/regular_polygon.rs"]
pub mod regular_polygon;
#[path = "../../upstream/grida/src/shape/regular_star.rs"]
pub mod regular_star;
#[path = "../../upstream/grida/src/shape/rrect.rs"]
pub mod rrect;
#[path = "../../upstream/grida/src/shape/srrect_orthogonal.rs"]
pub mod srrect_orthogonal;
#[path = "../../upstream/grida/src/shape/stroke_varwidth.rs"]
pub mod stroke_varwidth;
#[path = "../../upstream/grida/src/shape/vector.rs"]
pub mod vector;

pub use corner::*;
pub use ellipse::*;
pub use ellipse_ring::*;
pub use ellipse_ring_sector::*;
pub use ellipse_sector::*;
pub use polygon::*;
pub use rect::*;
pub use regular_polygon::*;
pub use regular_star::*;
pub use rrect::*;
pub use srrect_orthogonal::*;
pub use vector::*;

use crate::vectornetwork::*;

pub enum Shape {
    Rect(RectShape),
    RRect(RRectShape),
    OrthogonalSmoothRRect(OrthogonalSmoothRRectShape),
    SimplePolygon(SimplePolygonShape),
    Ellipse(EllipseShape),
    EllipticalRingSector(EllipticalRingSectorShape),
    EllipticalSector(EllipticalSectorShape),
    EllipticalRing(EllipticalRingShape),
    RegularStarPolygon(RegularStarShape),
    RegularPolygon(RegularPolygonShape),
}

impl From<&Shape> for skia_safe::Path {
    fn from(val: &Shape) -> Self {
        match val {
            Shape::Rect(shape) => shape.into(),
            Shape::RRect(shape) => build_rrect_path(shape),
            Shape::OrthogonalSmoothRRect(shape) => build_orthogonal_smooth_rrect_path(shape),
            Shape::SimplePolygon(shape) => build_simple_polygon_path(shape),
            Shape::Ellipse(shape) => build_ellipse_path(shape),
            Shape::EllipticalRingSector(shape) => build_ring_sector_path(shape),
            Shape::EllipticalSector(shape) => build_sector_path(shape),
            Shape::EllipticalRing(shape) => build_ring_path(shape),
            Shape::RegularStarPolygon(shape) => build_star_path(shape),
            Shape::RegularPolygon(shape) => build_regular_polygon_path(shape),
        }
    }
}

impl From<&Shape> for VectorNetwork {
    fn from(val: &Shape) -> Self {
        match val {
            Shape::Rect(shape) => build_rect_vector_network(shape),
            Shape::RRect(shape) => build_rrect_vector_network(shape),
            Shape::OrthogonalSmoothRRect(shape) => {
                build_orthogonal_smooth_rrect_vector_network(shape)
            }
            Shape::SimplePolygon(shape) => build_simple_polygon_vector_geometry(shape).into(),
            Shape::Ellipse(shape) => build_ellipse_vector_network(shape),
            Shape::EllipticalRingSector(_shape) => {
                todo!("Arc shape to vector network requires manual implementation")
            }
            Shape::EllipticalSector(_shape) => {
                todo!("Arc shape to vector network requires manual implementation")
            }
            Shape::EllipticalRing(shape) => build_ring_vector_network(shape),
            Shape::RegularStarPolygon(shape) => build_star_vector_geometry(shape).into(),
            Shape::RegularPolygon(shape) => build_regular_polygon_vector_geometry(shape).into(),
        }
    }
}
