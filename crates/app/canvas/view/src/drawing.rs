//! A canvas's frame drawn by gpui, in place of the Skia painter Grida has. Grida's own reader,
//! layout and geometry say what the frame holds and where each part of it stands; `paint` puts it
//! on the screen in the order Grida's painter does: a node's fills, its strokes, then its children
//! over them. The same geometry says what lies under a pointer.
mod drawn;
mod glyphs;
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
use canvas_document::letters;
use canvas_document::{Area, read};
use grida::cg::CGColor;
use grida::cg::types::Paint;
use grida::math2::rect::Rectangle;
use grida::node::schema::{Node, NodeId, NodeTrait};
use grida_editor::document::Fragment;

use crate::document::Document;

pub use drawn::Drawn;
use left_out::Around;
pub use left_out::LeftOut;
pub use paint::{Beneath, Typed, color, posed, turned};
use paint::{Kept, Lettering, Pictured, Reach, is_small};
pub use pictures::Pictures;

/// One frame, read and laid out: a node that stands in a scene by itself, and all under it.
#[derive(Clone)]
pub struct Drawing {
    laid: Rc<Laid>,
    /// How far it was moved since, whole.
    moved: [f32; 2],
}

/// What about the window changes a drawing: where large pictures are cut, and which pictures
/// of what lies under a box are still away. Moving between two such boxes changes neither.
#[derive(Clone, PartialEq)]
pub struct InSight {
    area: Option<Rectangle>,
    away: BTreeSet<NodeId>,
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
    /// Whether anything is painted past the edge of each box met so far.
    painted_past: RefCell<HashMap<NodeId, bool>>,
    /// The pictures of the gradients met so far, by the paint and the part of its box.
    gradients: RefCell<HashMap<PartOf, Option<Arc<Image>>>>,
    /// The nodes that are drawn as pictures, and those pictures, by what is in each and how.
    pictured: Pictured,
    prints: RefCell<HashMap<Vec<u32>, Kept>>,
    /// How wide the widest of those nodes is, and how high the highest.
    largest: [f32; 2],
    /// The box round all that is drawn, where it is laid out.
    reach: Option<Reach>,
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
        let pictured = paint::pictured(&layout, &pictures);
        let mut parts = HashSet::new();
        let around = Around::default();
        part(
            &layout,
            (&pictures, &pictured),
            layout.frame,
            around,
            &mut parts,
            &mut left_out,
        );
        let boxes = pictured
            .iter()
            .filter_map(|(id, _)| layout.geometry.get_world_bounds(id));
        let largest = boxes.fold([0., 0.], |[wide, high]: [f32; 2], area| {
            [wide.max(area.width), high.max(area.height)]
        });
        let drawn = layout.ids.keys();
        let drawn = drawn.filter_map(|id| layout.geometry.get_render_bounds(id));
        let reach = drawn.map(Reach::from).reduce(Reach::or);
        let laid = Laid {
            number: LAID.fetch_add(1, Ordering::Relaxed),
            layout,
            pictures,
            left_out,
            parts,
            painted_past: RefCell::default(),
            gradients: RefCell::default(),
            pictured,
            prints: RefCell::default(),
            largest,
            reach,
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
    /// names, where `seen` of it is seen ([`Drawing::seen`]) and it lies on `beneath`.
    pub fn paint(
        &self,
        scale: f32,
        hides: Option<&str>,
        seen: Option<&InSight>,
        beneath: &Beneath,
    ) -> Div {
        self.laid.paint(scale, hides, seen, beneath)
    }

    /// What it lies on, of the `ground` and of what is drawn `before` it, as far as anything in it
    /// shows that: most show none of it.
    pub fn lies_on<'a>(
        &self,
        ground: Option<CGColor>,
        before: impl IntoIterator<Item = &'a Drawing>,
    ) -> Beneath {
        let areas = self.laid.pictured.open.iter().map(|(_, area)| *area);
        let Some(area) = areas.reduce(Reach::or) else {
            return Beneath::default();
        };
        let before = before.into_iter().filter_map(|other| {
            let by = [0, 1].map(|axis| other.moved[axis] - self.moved[axis]);
            let reach = other.laid.reach?.moved(by);
            let is_near = reach.and(area).is_some();
            is_near.then(|| (Rc::clone(&other.laid), by))
        });
        let mut frames: Vec<_> = before.collect();
        let cover = paint::hidden(&frames, area);
        if let Some(cover) = cover {
            frames.drain(..cover);
        }
        Beneath {
            ground: ground.filter(|_| cover.is_none()),
            frames,
        }
    }

    /// Where the window is in the space the frame was laid out in, before it was moved.
    pub fn seen(&self, seen: Rectangle) -> Option<InSight> {
        let window = Reach::from(seen).moved(self.moved.map(|by| -by));
        let away: BTreeSet<_> = self.laid.pictured.away(window).collect();
        let area = self.crop(seen);
        (area.is_some() || !away.is_empty()).then_some(InSight { area, away })
    }

    /// Round the window out in steps, so a pan cuts a large picture anew only now and then.
    fn crop(&self, seen: Rectangle) -> Option<Rectangle> {
        const STEPS: f32 = 16.;
        let laid = &self.laid;
        let far = seen.width.max(seen.height);
        if far <= 0. || is_small(laid.largest, [seen.width, seen.height]) {
            return None;
        }
        let frame = laid.geometry.get_world_bounds(&laid.frame)?;
        let step = far / STEPS;
        let along = |from: f32, long: f32, begins: f32, moved: f32| {
            let from = from - moved - begins;
            let first = (from / step).floor() * step;
            let last = ((from + long) / step).ceil() * step;
            (begins + first, last - first)
        };
        let (x, width) = along(seen.x, seen.width, frame.x, self.moved[0]);
        let (y, height) = along(seen.y, seen.height, frame.y, self.moved[1]);
        Some(Rectangle::from_xywh(x, y, width, height))
    }

    /// Where and as the text `name` stands in the frame, with what is typed in the place of its own.
    pub fn lettered(&self, name: &str, scale: f32, typed: Typed<'_>) -> Option<Div> {
        self.laid.lettered(name, scale, typed)
    }

    /// What tells this drawing from another, however far either was moved.
    pub fn key(&self) -> usize {
        self.laid.number
    }

    /// What it is shown without where it lies on `beneath`.
    pub fn left_out(&self, beneath: &Beneath) -> BTreeSet<LeftOut> {
        let mut left_out = self.laid.left_out.clone();
        for (id, area) in &self.laid.pictured.open {
            if !beneath.can_be_told(*area)
                && let Ok(node) = self.laid.scene.graph.get_node(id)
            {
                left_out.insert(left_out::shows(node));
            }
        }
        left_out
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
    /// Whether the box of `id` takes anything away where it cuts.
    fn is_painted_past(&self, id: NodeId) -> bool {
        if let Some(is_past) = self.painted_past.borrow().get(&id) {
            return *is_past;
        }
        let is_past = paint::is_painted_past(self, id);
        self.painted_past.borrow_mut().insert(id, is_past);
        is_past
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
            .or_insert_with(|| gradient::picture(paint, area, shown, gradient::side(paint)))
            .clone()
    }
}

/// A length as it is written down: no screen shows less of one than this, and nought has no sign.
fn short(length: f32) -> f32 {
    (length * 1000.).round() / 1000. + 0.
}

/// Parts what is under `id` so that each part has some nodes of its own, and answers how many are in
/// none yet.
fn part(
    layout: &Layout,
    pictured: (&Pictures, &Pictured),
    id: NodeId,
    around: Around<'_>,
    parts: &mut HashSet<NodeId>,
    left_out: &mut BTreeSet<LeftOut>,
) -> usize {
    /// An edge that cuts a part has all the nodes that part has of its own drawn again, and a part
    /// of fewer than these takes as long to ask after as to draw.
    const MANY: usize = 3;
    let graph = &layout.scene.graph;
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return 0;
    };
    let children = graph.get_children(&id).map_or(&[][..], Vec::as_slice);
    let within = left_out::of(layout, pictured, (id, node), children, around, left_out);
    if matches!(node, Node::BooleanOperation(_)) {
        return 1;
    }
    let children = children.iter().enumerate();
    let within: usize = children
        .map(|(at, child)| part(layout, pictured, *child, within.around(at), parts, left_out))
        .sum();
    if within < MANY {
        return within + 1;
    }
    parts.insert(id);
    1
}

#[cfg(test)]
mod tests;
