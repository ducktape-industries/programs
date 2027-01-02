//! Pictures a person puts on the canvas, each as a box of its own size filled with it, and one put in
//! the place of another. The canvas keeps the picture itself.
use canvas_document::document;
use grida::cg::prelude::{Paint, Paints};
use grida::cg::types::ResourceRef;
use grida::node::factory::NodeFactory;
use grida::node::schema::{Node, Size};
use grida_editor::document::Fragment;

use super::*;

/// How far pictures that come together stand from each other.
const APART: f32 = 20.;

/// A picture in a format Grida opens, as its file has it.
pub struct Photo {
    pub name: String,
    pub extension: &'static str,
    pub bytes: Vec<u8>,
    pub size: [f32; 2],
}

/// Where a picture goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Its middle on this point of the canvas.
    At([f32; 2]),
    /// In the middle of what is seen.
    Seen,
    /// Into the paint some nodes have another picture in.
    Instead {
        nodes: Vec<Id>,
        target: PaintTarget,
        index: usize,
    },
}

impl Editing {
    /// Puts `photos` down as one step: the first at `place`, the others in a row after it.
    pub fn puts(&mut self, photos: &[Photo], place: Place, stage: &Stage) {
        let sources = photos
            .iter()
            .map(|photo| (self.changes).keeps_picture(photo.extension, &photo.bytes));
        let sources: Vec<ResourceRef> = sources.collect();
        (self.sheet).furnish(self.changes.pictures(), self.changes.locked());
        let middle = match place {
            Place::At(at) => at,
            Place::Seen => {
                let seen = stage.seen_area();
                std::array::from_fn(|axis| seen.at[axis] + seen.size[axis] / 2.)
            }
            Place::Instead {
                nodes,
                target,
                index,
            } => {
                if let Some(source) = sources.first() {
                    self.repaints(nodes, target, index, source);
                }
                return self.settle();
            }
        };
        self.takes_tool(Tool::Cursor);
        let first = photos.first().map_or([0., 0.], |photo| photo.size);
        let mut at = [0, 1].map(|axis| (middle[axis] - first[axis] / 2.).round());
        let mut chosen = Vec::new();
        let mut batch = Vec::new();
        for (photo, source) in photos.iter().zip(sources) {
            let id = self.tools.mint_id(&self.editor);
            chosen.push(id.clone());
            batch.push(Mutation::Insert {
                parent: None,
                index: self.editor.children(None).len() + batch.len(),
                fragment: Box::new(framed(id, photo, source, at)),
            });
            at[0] += photo.size[0] + APART;
        }
        if self.does(batch, as_is!("put pictures")) {
            self.editor.set_selection(chosen);
        }
        self.settle();
    }

    fn repaints(
        &mut self,
        nodes: Vec<Id>,
        target: PaintTarget,
        index: usize,
        source: &ResourceRef,
    ) {
        let painted = nodes.into_iter().filter_map(|id| {
            let paints = match target {
                PaintTarget::Fill => self.editor.node_fills(&id),
                PaintTarget::Stroke => self.editor.node_strokes(&id),
            };
            let mut paints = paints?.as_slice().to_vec();
            let Some(Paint::Image(shown)) = paints.get_mut(index) else {
                return None;
            };
            shown.image = source.clone();
            let paints = Some(Paints::new(paints));
            let set = match target {
                PaintTarget::Fill => PropPatch {
                    fills: paints,
                    ..PropPatch::default()
                },
                PaintTarget::Stroke => PropPatch {
                    strokes: paints,
                    ..PropPatch::default()
                },
            };
            let set = Box::new(set);
            Some(Mutation::Patch { id, set })
        });
        let batch: Vec<Mutation> = painted.collect();
        if !batch.is_empty() {
            self.does(batch, as_is!("replace a picture"));
        }
    }
}

fn framed(id: Id, photo: &Photo, source: ResourceRef, at: [f32; 2]) -> Fragment {
    let [width, height] = photo.size;
    let mut frame = NodeFactory::new().create_rectangle_node();
    frame.size = Size { width, height };
    frame.fills = document::photo(source);
    let mut node = Node::Rectangle(frame);
    fields::put_corner(&mut node, at);
    Fragment {
        id,
        name: Some(photo.name.clone()),
        node,
        children: Vec::new(),
    }
}
