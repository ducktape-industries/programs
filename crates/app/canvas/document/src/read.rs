//! A frame of a document as Grida's scene, or a whole scene of it.
use std::collections::HashMap;

use grida::node::scene_graph::{Parent, SceneGraph};
use grida::node::schema::{self, NodeId};

use crate::document::Document;

/// Nodes as Grida holds them, and the name the document has for each.
pub struct Read {
    pub scene: schema::Scene,
    pub ids: HashMap<NodeId, String>,
}

/// One frame alone.
pub fn frame(document: &Document, frame: &str) -> Option<Read> {
    let roots = document.nodes.contains_key(frame).then_some(frame)?;
    Some(Read::of(document, "", None, [roots], true))
}

/// All that stands in one of the document's scenes.
pub fn scene(document: &Document, scene: &str) -> Option<Read> {
    stands_in(document, scene, true)
}

/// All that stands in a frame, by itself.
pub fn inside(document: &Document, frame: &str) -> Read {
    let roots = document.children(frame).iter().map(String::as_str);
    Read::of(document, "", None, roots, true)
}

/// The frames of a scene without what stands in them.
pub fn frames(document: &Document, scene: &str) -> Option<Read> {
    stands_in(document, scene, false)
}

fn stands_in(document: &Document, scene: &str, is_deep: bool) -> Option<Read> {
    let crate::document::Scene { name, ground, .. } = document.scenes.get(scene)?;
    let roots = document.children(scene).iter().map(String::as_str);
    Some(Read::of(document, name, *ground, roots, is_deep))
}

impl Read {
    /// Each node is made in the graph, not put there with the rest: a graph put together whole
    /// counts none of its nodes, and would give the next one the number of its first.
    fn of<'d>(
        document: &'d Document,
        name: &str,
        ground: Option<grida::cg::CGColor>,
        roots: impl IntoIterator<Item = &'d str>,
        is_deep: bool,
    ) -> Read {
        let mut graph = SceneGraph::new();
        let mut ids = HashMap::new();
        let mut unread: Vec<(&str, Parent)> =
            roots.into_iter().map(|id| (id, Parent::Root)).collect();
        unread.reverse();
        while let Some((id, parent)) = unread.pop() {
            let Some(node) = document.nodes.get(id) else {
                continue;
            };
            let made = graph.append_child(node.record().clone(), parent);
            if let Some(name) = &node.name {
                graph.set_name(made, name.clone());
            }
            ids.insert(made, id.to_owned());
            let children = document.children(id).iter().rev();
            let children = children.filter(|_| is_deep);
            unread.extend(children.map(|child| (child.as_str(), Parent::NodeId(made))));
        }
        let scene = schema::Scene {
            name: name.to_owned(),
            graph,
            background_color: ground,
        };
        Read { scene, ids }
    }
}
