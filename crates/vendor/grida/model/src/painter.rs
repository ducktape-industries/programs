//! The one thing the editor asks of Grida's painter: the outline a node is drawn along.
pub mod compile {
    use crate::node::schema::{Node, NodeShapeMixin};
    use math2::rect::Rectangle;
    use skia_safe::{Path, PathBuilder};

    /// An outline, in the node's own space.
    pub struct Outline(Path);

    impl Outline {
        pub fn to_path(&self) -> Path {
            self.0.clone()
        }
    }

    pub fn build_shape(node: &Node, _bounds: &Rectangle) -> Outline {
        let path = match node {
            Node::Polygon(node) => Path::from(&node.to_shape()),
            Node::RegularPolygon(node) => Path::from(&node.to_shape()),
            Node::RegularStarPolygon(node) => Path::from(&node.to_shape()),
            Node::Ellipse(node) => Path::from(&node.to_shape()),
            Node::Rectangle(node) => Path::from(&node.to_shape()),
            Node::Line(node) => {
                let mut line = PathBuilder::new();
                line.move_to((0., 0.)).line_to((node.size.width, 0.));
                line.detach()
            }
            Node::Path(node) => Path::from_svg(&node.data).unwrap_or_default(),
            Node::Vector(node) => node.to_path(),
            _ => Path::default(),
        };
        Outline(path)
    }
}
