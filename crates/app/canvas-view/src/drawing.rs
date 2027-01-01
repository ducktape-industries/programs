//! A canvas's frame drawn by gpui, in place of the Skia painter Grida has. Grida's own reader,
//! layout and geometry say what the frame holds and where each part of it stands; `paint` puts it
//! on the screen in the order Grida's painter does: a node's fills, its strokes, then its children
//! over them. The same geometry says what lies under a pointer.
mod drawn;
mod gradient;
mod left_out;
mod outline;
mod paint;
mod pictures;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use view::{Div, Image};

use canvas_document::layout::{Layout, Under};
use canvas_document::letters::{self, Lines};
use canvas_document::{Area, read};
use grida::cg::types::Paint;
use grida::math2::rect::Rectangle;
use grida::node::schema::{Node, NodeId, NodeTrait};
use grida_editor::document::Fragment;

use crate::document::Document;

pub use drawn::Drawn;
pub use left_out::LeftOut;
pub use paint::{Typed, color, posed, turned};
pub use pictures::Pictures;

/// One frame, read and laid out: a node that stands in a scene by itself, and all under it.
#[derive(Clone)]
pub struct Drawing {
    laid: Rc<Laid>,
    /// How far it was moved since, whole.
    moved: [f32; 2],
}

static LAID: AtomicUsize = AtomicUsize::new(0);

/// A paint, by where it stands in the scene, and which part of its box it is for.
type PartOf = (*const Paint, [u32; 8]);

struct Laid {
    number: usize,
    layout: Layout,
    pictures: Rc<Pictures>,
    left_out: BTreeSet<LeftOut>,
    /// The nodes whose drawing is kept apart from that of the rest.
    parts: HashSet<NodeId>,
    /// The lines each text is broken into, which are the same at every scale.
    lines: RefCell<HashMap<NodeId, Rc<Lines>>>,
    /// The pictures of the gradients met so far, by the paint and the part of its box.
    gradients: RefCell<HashMap<PartOf, Option<Arc<Image>>>>,
}

impl Deref for Laid {
    type Target = Layout;

    fn deref(&self) -> &Layout {
        &self.layout
    }
}

impl Drawing {
    pub fn of(document: &Document, frame: &str, pictures: Rc<Pictures>) -> Option<Drawing> {
        let read = read::frame(document, frame)?;
        let unread = (document.unknown > 0).then_some(LeftOut::Unread);
        Drawing::laid_out(Layout::of(read)?, pictures, unread)
    }

    /// The frame as an editor has it now.
    pub fn of_fragment(fragment: &Fragment, pictures: Rc<Pictures>) -> Option<Drawing> {
        Drawing::laid_out(Layout::of_fragment(fragment)?, pictures, None)
    }

    fn laid_out(
        layout: Layout,
        pictures: Rc<Pictures>,
        unread: Option<LeftOut>,
    ) -> Option<Drawing> {
        let mut left_out = BTreeSet::from_iter(unread);
        let mut parts = HashSet::new();
        part(&layout, &layout.frame, None, &mut parts, &mut left_out);
        let laid = Laid {
            number: LAID.fetch_add(1, Ordering::Relaxed),
            layout,
            pictures,
            left_out,
            parts,
            lines: RefCell::default(),
            gradients: RefCell::default(),
        };
        Some(Drawing {
            laid: Rc::new(laid),
            moved: [0., 0.],
        })
    }

    /// The same drawing, all of it moved by `by`.
    pub fn moved(&self, by: [f32; 2]) -> Drawing {
        let mut moved = self.clone();
        moved.moved = [self.moved[0] + by[0], self.moved[1] + by[1]];
        moved
    }

    /// The frame as it looks, `scale` screen pixels to one of the canvas's, without the node `hides`
    /// names.
    pub fn paint(&self, scale: f32, hides: Option<&str>) -> Div {
        self.laid.paint(scale, hides)
    }

    /// Where and as the text `name` stands in the frame, with what is typed in the place of its own.
    pub fn lettered(&self, name: &str, scale: f32, typed: Typed<'_>) -> Option<Div> {
        self.laid.lettered(name, scale, typed)
    }

    /// What tells this drawing from another, however far either was moved.
    pub fn key(&self) -> usize {
        self.laid.number
    }

    /// What it is shown without.
    pub fn left_out(&self) -> &BTreeSet<LeftOut> {
        &self.laid.left_out
    }

    /// What the nodes drawn are called.
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.laid.by_name.keys()
    }

    pub fn holds(&self, name: &str) -> bool {
        self.laid.by_name.contains_key(name)
    }

    /// Where the frame stands on the canvas.
    pub fn area(&self) -> Option<Area> {
        let laid = &self.laid;
        let bounds = laid.geometry.get_world_bounds(&laid.frame)?;
        Some(Area {
            at: self.out([bounds.x, bounds.y]),
            size: [bounds.width, bounds.height],
        })
    }

    /// The box round one of its nodes, on the canvas.
    pub fn bounds(&self, name: &str) -> Option<Rectangle> {
        let bounds = self.laid.bounds(name)?;
        let [x, y] = self.out([bounds.x, bounds.y]);
        Some(Rectangle { x, y, ..bounds })
    }

    /// Where the space of one of its nodes begins, if it is only moved there and not turned.
    pub fn origin(&self, name: &str) -> Option<[f32; 2]> {
        self.laid.origin(name).map(|origin| self.out(origin))
    }

    /// The nodes drawn under a point of the canvas, the topmost first.
    pub fn hits(&self, [x, y]: [f32; 2]) -> Vec<String> {
        let point = [x - self.moved[0], y - self.moved[1]];
        let mut found = self.laid.under(Under::Point(point));
        found.reverse();
        found
    }

    /// The outermost nodes any part of `area` lies on.
    pub fn within(&self, area: Rectangle) -> Vec<String> {
        let area = Rectangle {
            x: area.x - self.moved[0],
            y: area.y - self.moved[1],
            ..area
        };
        self.laid.under(Under::Box(area))
    }

    fn out(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x + self.moved[0], y + self.moved[1]]
    }
}

impl Laid {
    /// The lines of the text `id`.
    fn lines(&self, id: NodeId) -> Option<Rc<Lines>> {
        if let Some(lines) = self.lines.borrow().get(&id) {
            return Some(Rc::clone(lines));
        }
        let lines = Rc::new(self.layout.lines(id)?);
        self.lines.borrow_mut().insert(id, Rc::clone(&lines));
        Some(lines)
    }

    /// The part `shown` of what the gradient `paint` of one of the nodes looks like over `area`.
    fn gradient(&self, paint: &Paint, area: Rectangle, shown: Rectangle) -> Option<Arc<Image>> {
        let of = |part: Rectangle| [part.x, part.y, part.width, part.height].map(f32::to_bits);
        let [x, y, width, height] = of(area);
        let [shown_x, shown_y, shown_width, shown_height] = of(shown);
        let part = [
            x,
            y,
            width,
            height,
            shown_x,
            shown_y,
            shown_width,
            shown_height,
        ];
        let mut gradients = self.gradients.borrow_mut();
        let picture = gradients.entry((std::ptr::from_ref(paint), part));
        picture
            .or_insert_with(|| gradient::picture(paint, area, shown))
            .clone()
    }
}

/// Parts what is under `id` so that each part has some nodes of its own, and answers how many are in
/// none yet.
fn part(
    layout: &Layout,
    id: &NodeId,
    corners: Option<&left_out::Corners<'_>>,
    parts: &mut HashSet<NodeId>,
    left_out: &mut BTreeSet<LeftOut>,
) -> usize {
    /// Fewer than these cost less to draw than to keep apart.
    const MANY: usize = 24;
    let graph = &layout.scene.graph;
    let Ok(node) = graph.get_node(id) else {
        return 0;
    };
    if !node.active() {
        return 0;
    }
    let children = graph
        .get_children(id)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let own = left_out::of(layout, id, node, !children.is_empty(), corners, left_out);
    if matches!(node, Node::BooleanOperation(_)) {
        return 1;
    }
    let corners = own.as_ref().or(corners);
    let within: usize = children
        .iter()
        .map(|child| part(layout, child, corners, parts, left_out))
        .sum();
    if within < MANY {
        return within + 1;
    }
    parts.insert(*id);
    1
}

#[cfg(test)]
mod tests;
