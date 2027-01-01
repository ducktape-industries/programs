//! Canvases for tests: what stands in what, and what of a node is not as Grida makes one. A node
//! made here has no fill and cuts nothing off till it is told to.
use grida::cg::prelude::{
    Alignment, BlendMode, CGColor, CGPoint, ImageFilters, ImagePaint, ImagePaintFit, Paint, Paints,
    ResourceRef, SolidPaint,
};
use grida::math2::box_fit::BoxFit;
use grida::node::factory::NodeFactory;
use grida::node::schema::{
    ContainerNodeRec, LayoutPositioningBasis, Node as Record, RectangleNodeRec, Size,
    TextSpanNodeRec,
};

use crate::document::{Document, Node, SCENES, Scene};
use crate::fields::put_corner;
use crate::file;

/// A node and what stands in it.
#[derive(Clone)]
pub struct Stands {
    pub id: String,
    pub node: Node,
    pub under: Vec<Stands>,
}

impl Stands {
    pub fn of(id: &str, record: Record) -> Stands {
        Stands {
            id: id.to_owned(),
            node: Node::of(record, None, false),
            under: Vec::new(),
        }
    }

    pub fn called(mut self, name: &str) -> Stands {
        let name = Some(name.to_owned());
        self.node = Node::of(self.node.record().clone(), name, self.node.is_locked);
        self
    }

    pub fn locked(mut self) -> Stands {
        self.node = Node::of(self.node.record().clone(), self.node.name.clone(), true);
        self
    }

    pub fn with(mut self, under: impl IntoIterator<Item = Stands>) -> Stands {
        self.under.extend(under);
        self
    }
}

pub fn container(
    id: &str,
    [x, y, width, height]: [f32; 4],
    is: impl FnOnce(&mut ContainerNodeRec),
) -> Stands {
    let mut node = NodeFactory::new().create_container_node();
    node.position = LayoutPositioningBasis::Cartesian(CGPoint { x, y });
    node.layout_dimensions.layout_target_width = Some(width);
    node.layout_dimensions.layout_target_height = Some(height);
    node.fills = Paints::default();
    node.clip = false;
    is(&mut node);
    Stands::of(id, Record::Container(node))
}

pub fn rectangle(
    id: &str,
    [x, y, width, height]: [f32; 4],
    is: impl FnOnce(&mut RectangleNodeRec),
) -> Stands {
    let mut node = NodeFactory::new().create_rectangle_node();
    node.size = Size { width, height };
    node.fills = Paints::default();
    is(&mut node);
    let mut record = Record::Rectangle(node);
    put_corner(&mut record, [x, y]);
    Stands::of(id, record)
}

/// A box filled with a picture its canvas has.
pub fn pictured(id: &str, area: [f32; 4], picture: ResourceRef) -> Stands {
    rectangle(id, area, |node| node.fills = photo(picture))
}

/// A picture its canvas has, over the whole of what it fills.
pub fn photo(picture: ResourceRef) -> Paints {
    Paints::new([Paint::Image(ImagePaint {
        active: true,
        image: picture,
        quarter_turns: 0,
        alignement: Alignment::CENTER,
        fit: ImagePaintFit::Fit(BoxFit::Cover),
        opacity: 1.,
        blend_mode: BlendMode::default(),
        filters: ImageFilters::default(),
    })])
}

pub fn text(id: &str, at: [f32; 2], words: &str, is: impl FnOnce(&mut TextSpanNodeRec)) -> Stands {
    let mut node = NodeFactory::new().create_text_span_node();
    node.text = words.to_owned();
    is(&mut node);
    let mut record = Record::TextSpan(node);
    put_corner(&mut record, at);
    Stands::of(id, record)
}

pub fn group(id: &str) -> Stands {
    Stands::of(id, Record::Group(NodeFactory::new().create_group_node()))
}

/// A fill or a stroke of one colour, `0xRRGGBBAA`.
pub fn solid(color: u32) -> Paints {
    let [red, green, blue, alpha] = color.to_be_bytes();
    let color = CGColor::from_rgba(red, green, blue, alpha);
    Paints::new([Paint::Solid(SolidPaint::new_color(color))])
}

/// A canvas of these scenes, each with what stands in it.
pub fn canvas(scenes: impl IntoIterator<Item = (&'static str, Vec<Stands>)>) -> Document {
    let mut document = Document::default();
    let mut ids = Vec::new();
    for (id, stands) in scenes {
        let scene = Scene {
            name: id.to_owned(),
            ..Scene::default()
        };
        document.scenes.insert(id.to_owned(), scene);
        put(&mut document, id, stands);
        ids.push(id.to_owned());
    }
    document.relink([(SCENES.to_owned(), Some(ids))]);
    document
}

/// The file of `document` as a newer Grida might write it: `id` is of a kind that is not known here.
pub fn of_a_newer_grida(document: &Document, id: &str) -> Vec<u8> {
    let mut canvas = document.canvas().expect("a canvas");
    let kind = file::kind_of(&canvas, id).expect("the node");
    canvas[kind] = u8::MAX;
    canvas
}

/// Has `document` hold `stands` and all under them, in `parent` and after what stands there.
pub fn put(document: &mut Document, parent: &str, stands: impl IntoIterator<Item = Stands>) {
    let mut children = document.children(parent).to_vec();
    for Stands { id, node, under } in stands {
        document.nodes.insert(id.clone(), node);
        put(document, &id, under);
        children.push(id);
    }
    document.relink([(parent.to_owned(), Some(children))]);
}
