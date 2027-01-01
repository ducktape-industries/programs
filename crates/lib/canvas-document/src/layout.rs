//! One frame laid out by Grida's own layout and geometry, with words measured by `letters`: where
//! each of its nodes stands and how large it is, and what lies under a point or a box.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use grida::cache::geometry::GeometryCache;
use grida::cache::paragraph::ParagraphCache;
use grida::layout::cache::LayoutResult;
use grida::layout::engine::LayoutEngine;
use grida::layout::tree::TextMeasureProvider;
use grida::math2::rect::{self, Rectangle};
use grida::math2::vector2;
use grida::node::scene_graph::{Parent, SceneGraph};
use grida::node::schema::{Node, NodeId, NodeTrait, Scene, Size};
use grida::runtime::font_repository::FontRepository;
use grida_editor::document::Fragment;

use crate::letters::{self, Lines};
use crate::read::Read;

pub struct Layout {
    pub scene: Scene,
    pub laid: LayoutResult,
    pub geometry: GeometryCache,
    pub frame: NodeId,
    pub ids: HashMap<NodeId, String>,
    pub by_name: HashMap<String, NodeId>,
    /// The lines each text is broken into, once they were asked for.
    lines: RefCell<HashMap<NodeId, Rc<Lines>>>,
}

/// What a walk over a frame's nodes is asked of each.
#[derive(Clone, Copy)]
pub enum Under {
    Point([f32; 2]),
    Box(Rectangle),
}

impl Layout {
    /// The first of the nodes read that stands by itself, and all under it.
    pub fn of(read: Read) -> Option<Layout> {
        let Read { scene, ids } = read;
        let frame = *scene.graph.roots().first()?;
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
        Some(Layout {
            scene,
            laid,
            geometry,
            frame,
            ids,
            by_name,
            lines: RefCell::default(),
        })
    }

    /// A node as an editor has it now, by the ids it goes by there.
    pub fn of_fragment(fragment: &Fragment) -> Option<Layout> {
        let mut graph = SceneGraph::new();
        let mut ids = HashMap::new();
        stand(&mut graph, Parent::Root, fragment, &mut ids);
        let scene = Scene {
            name: String::new(),
            graph,
            background_color: None,
        };
        Layout::of(Read { scene, ids })
    }

    /// The box round one of its nodes, on the canvas.
    pub fn bounds(&self, name: &str) -> Option<Rectangle> {
        self.geometry.get_world_bounds(self.by_name.get(name)?)
    }

    /// Where the space of one of its nodes begins, if it is only moved there and not turned.
    pub fn origin(&self, name: &str) -> Option<[f32; 2]> {
        let [[a, c, x], [b, d, y]] = self
            .geometry
            .get_world_transform(self.by_name.get(name)?)?
            .matrix;
        let is = |part: f32, whole: f32| (part - whole).abs() < 1e-4;
        let is_moved_only = is(a, 1.) && is(c, 0.) && is(b, 0.) && is(d, 1.);
        is_moved_only.then_some([x, y])
    }

    /// The lines the text `id` is broken into, which are the same at every scale.
    pub fn lines(&self, id: NodeId) -> Option<Rc<Lines>> {
        if let Some(lines) = self.lines.borrow().get(&id) {
            return Some(Rc::clone(lines));
        }
        let lines = match self.scene.graph.get_node(&id).ok()? {
            Node::TextSpan(rec) => {
                let words = letters::cased(&rec.text, rec.text_style.text_transform);
                let style = &rec.text_style;
                letters::lines(&words, style, rec.width, rec.max_lines)
            }
            Node::AttributedText(rec) => {
                let words = &rec.attributed_string;
                letters::attributed(words, rec.width, rec.max_lines)
            }
            _ => return None,
        };
        let lines = Rc::new(lines);
        self.lines.borrow_mut().insert(id, Rc::clone(&lines));
        Some(lines)
    }

    /// The names of what is drawn under `under` in the order it is drawn; under a box, the outermost
    /// nodes it meets.
    pub fn under(&self, under: Under) -> Vec<String> {
        let mut found = Vec::new();
        self.find(self.frame, under, &mut found);
        found
    }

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
