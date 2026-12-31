//! A canvas's frame drawn by gpui, in place of the Skia painter Grida has. Grida's own reader,
//! layout and geometry say what the frame holds and where each part of it stands; `paint` puts it
//! on the screen in the order Grida's painter does: a node's fills, its strokes, then its children
//! over them. The same geometry says what lies under a pointer.
mod gradient;
mod left_out;
mod letters;
mod outline;
mod paint;
mod pictures;
pub mod read;
pub mod write;

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use view::{Div, Image};

use grida::cache::geometry::GeometryCache;
use grida::cache::paragraph::ParagraphCache;
use grida::cg::types::Paint;
use grida::layout::cache::LayoutResult;
use grida::layout::engine::LayoutEngine;
use grida::layout::tree::TextMeasureProvider;
use grida::math2::rect::{self, Rectangle};
use grida::math2::vector2;
use grida::node::scene_graph::{Parent, SceneGraph};
use grida::node::schema::{Node, NodeId, NodeTrait, Scene, Size};
use grida::runtime::font_repository::FontRepository;
use grida_editor::document::Fragment;

use crate::document::{Document, Links};
use crate::stage::Area;
use letters::Lines;

pub use left_out::LeftOut;
pub use paint::{Typed, color, turned};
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
    scene: Scene,
    laid: LayoutResult,
    geometry: GeometryCache,
    frame: NodeId,
    ids: HashMap<NodeId, String>,
    by_name: HashMap<String, NodeId>,
    pictures: Rc<Pictures>,
    left_out: BTreeSet<LeftOut>,
    /// The nodes whose drawing is kept apart from that of the rest.
    parts: HashSet<NodeId>,
    /// The lines each text is broken into, which are the same at every scale.
    lines: RefCell<HashMap<NodeId, Rc<Lines>>>,
    /// The pictures of the gradients met so far, by the paint and the part of its box.
    gradients: RefCell<HashMap<PartOf, Option<Arc<Image>>>>,
}

/// What a walk over a frame's nodes is asked of each.
#[derive(Clone, Copy)]
enum Under {
    Point([f32; 2]),
    Box(Rectangle),
}

impl Drawing {
    pub fn of(
        document: &Document,
        links: &Links,
        frame: &str,
        pictures: Rc<Pictures>,
        lost: &mut Vec<read::Lost>,
    ) -> Option<Drawing> {
        let were_lost = lost.len();
        let read = read::frame(document, links, frame, lost)?;
        let unread = (lost.len() > were_lost).then_some(LeftOut::Unread);
        Drawing::laid_out(read, pictures, unread)
    }

    /// The frame as an editor has it now.
    pub fn of_fragment(fragment: &Fragment, pictures: Rc<Pictures>) -> Option<Drawing> {
        let mut graph = SceneGraph::new();
        let mut ids = HashMap::new();
        stand(&mut graph, Parent::Root, fragment, &mut ids);
        let scene = Scene {
            name: String::new(),
            graph,
            background_color: None,
        };
        Drawing::laid_out(read::Read { scene, ids }, pictures, None)
    }

    fn laid_out(
        read: read::Read,
        pictures: Rc<Pictures>,
        unread: Option<LeftOut>,
    ) -> Option<Drawing> {
        let read::Read { scene, ids } = read;
        let frame = *scene.graph.roots().first()?;
        let mut left_out = BTreeSet::from_iter(unread);
        left_out::of(&scene.graph, &frame, &mut left_out);
        let mut parts = HashSet::new();
        part(&scene.graph, &frame, &mut parts);
        let viewport = Size {
            width: 0.,
            height: 0.,
        };
        let fonts = FontRepository;
        let mut paragraphs = ParagraphCache::with(Box::new(letters::Letters));
        let mut layout = LayoutEngine::new();
        let flows = scene.graph.has_flex();
        let laid = match flows {
            true => {
                let measure = TextMeasureProvider {
                    paragraph_cache: &mut paragraphs,
                    fonts: &fonts,
                };
                layout.compute(&scene, viewport, Some(measure)).clone()
            }
            false => layout.compute_schema_only(&scene).clone(),
        };
        // Without a layout the geometry measures each text by itself.
        let geometry = GeometryCache::from_scene_with_layout(
            &scene,
            &mut paragraphs,
            &fonts,
            flows.then_some(&laid),
            viewport,
        );
        let by_name = ids.iter().map(|(id, name)| (name.clone(), *id)).collect();
        let laid = Laid {
            number: LAID.fetch_add(1, Ordering::Relaxed),
            scene,
            laid,
            geometry,
            frame,
            ids,
            by_name,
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
        let laid = &self.laid;
        let bounds = laid.geometry.get_world_bounds(laid.by_name.get(name)?)?;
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
        let mut found = Vec::new();
        self.laid
            .find(self.laid.frame, Under::Point(point), &mut found);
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
        let mut found = Vec::new();
        self.laid
            .find(self.laid.frame, Under::Box(area), &mut found);
        found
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
        let lines = Rc::new(match self.scene.graph.get_node(&id).ok()? {
            Node::TextSpan(rec) => {
                let words = letters::cased(&rec.text, rec.text_style.text_transform);
                letters::lines(&words, &rec.text_style, rec.width, rec.max_lines)
            }
            Node::AttributedText(rec) => {
                letters::attributed(&rec.attributed_string, rec.width, rec.max_lines)
            }
            _ => return None,
        });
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

    fn origin(&self, name: &str) -> Option<[f32; 2]> {
        let [[a, c, x], [b, d, y]] = self
            .geometry
            .get_world_transform(self.by_name.get(name)?)?
            .matrix;
        let is = |part: f32, whole: f32| (part - whole).abs() < 1e-4;
        let is_moved_only = is(a, 1.) && is(c, 0.) && is(b, 0.) && is(d, 1.);
        is_moved_only.then_some([x, y])
    }

    /// Adds what is drawn under `under` in the order it is drawn.
    fn find(&self, id: NodeId, under: Under, found: &mut Vec<String>) {
        let graph = &self.scene.graph;
        let Ok(node) = graph.get_node(&id) else {
            return;
        };
        if !node.active() {
            return;
        }
        let is_drawn = !matches!(node, Node::Group(_));
        let is_under = self.is_under(id, under);
        if is_drawn && is_under {
            found.extend(self.ids.get(&id).cloned());
            if let Under::Box(_) = under {
                return;
            }
        }
        let cuts = matches!(node, Node::Container(rec) if rec.clip);
        if cuts && !is_under {
            return;
        }
        for child in graph.get_children(&id).into_iter().flatten() {
            self.find(*child, under, found);
        }
    }

    fn is_under(&self, id: NodeId, under: Under) -> bool {
        let Some(bounds) = self.geometry.get_world_bounds(&id) else {
            return false;
        };
        match under {
            Under::Box(area) => rect::intersects(&bounds, &area),
            Under::Point(point) => {
                let own = self.geometry.get_world_transform(&id);
                let own = own.and_then(|own| own.inverse());
                let laid = self.laid.get(&id).filter(|laid| laid.height > 0.);
                rect::contains_point(&bounds, point)
                    && own.zip(laid).is_none_or(|(own, laid)| {
                        let [x, y] = vector2::transform(point, &own);
                        (0. ..=laid.width).contains(&x) && (0. ..=laid.height).contains(&y)
                    })
            }
        }
    }
}

/// Parts what is under `id` so that each part has some nodes of its own, and answers how many are in
/// none yet.
fn part(graph: &SceneGraph, id: &NodeId, parts: &mut HashSet<NodeId>) -> usize {
    /// Fewer than these cost less to draw than to keep apart.
    const MANY: usize = 24;
    let children = graph.get_children(id).into_iter().flatten();
    let within: usize = children.map(|child| part(graph, child, parts)).sum();
    if within < MANY {
        return within + 1;
    }
    parts.insert(*id);
    1
}

fn stand(
    graph: &mut SceneGraph,
    parent: Parent,
    fragment: &Fragment,
    ids: &mut HashMap<NodeId, String>,
) {
    let id = graph.append_child(fragment.node.clone(), parent);
    ids.insert(id, fragment.id.clone());
    for child in &fragment.children {
        stand(graph, Parent::NodeId(id), child, ids);
    }
}

#[cfg(test)]
mod tests;
