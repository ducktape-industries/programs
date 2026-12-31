//! Read each node once. Grida's whole-file reader builds a graph of *all* nodes for *each*
//! scene. We keep the tree ourselves, and need no graph until a frame is to be shown. So give
//! Grida's single-node reader each slot in turn, without copying any of the data it points at.
use std::collections::{HashMap, HashSet};

use flatbuffers::FlatBufferBuilder;
use grida::cg::{CGColor32F, ImageMaskType, LayerMaskType};
use grida::io::io_grida_fbs::decode_single_node;
use grida::math2::transform::AffineTransform;
use grida::math2::vector2::Axis;
use grida::node::schema::Node as Record;
use grida_editor::document::Guide;

use super::{Unread, checked, fbs, unpacked, unread};
use crate::document::{Document, Node, SCENES, Scene};
use crate::turned;

/// What the single-node reader leaves for us to read.
struct Layer {
    slot: usize,
    locked: bool,
    luminance: bool,
    rotation: Option<(f32, f32)>,
}

impl Document {
    /// What `file` holds. A node and a picture that `known` has as well are shared with it.
    pub fn read(file: &[u8], known: &Document) -> Result<Document, Unread> {
        let (mut bytes, pointer) = one_slot();
        let start = bytes.len();
        let mut read = Document {
            pictures: unpacked(file, known, &mut bytes)?,
            ..Document::default()
        };
        // Only the pointer in our header changes. Its target is always one of the slots we
        // verified in the original document, whose bytes are never touched.
        for layer in read.tree_of(&bytes[start..])? {
            let offset = u32::try_from(start + layer.slot - pointer).map_err(unread)?;
            bytes[pointer..pointer + size_of::<u32>()].copy_from_slice(&offset.to_le_bytes());
            let decoded = decode_single_node(&bytes).map_err(unread)?;
            let mut record = decoded.node;
            layer.fill_in(&mut record);
            let node = Node::of(record, decoded.name, layer.locked);
            let same = known.nodes.get(&decoded.id).filter(|known| **known == node);
            read.nodes.insert(decoded.id, same.cloned().unwrap_or(node));
        }
        Ok(read)
    }

    /// The scenes, then the nodes that stand in them in the order Grida draws them (by their
    /// position strings, in file order where equal). Do not follow a detached subtree or cycle,
    /// and do not let an edit throw such nodes away.
    fn tree_of(&mut self, bytes: &[u8]) -> Result<Vec<Layer>, Unread> {
        let document = checked(bytes)?;
        let mut ids = HashSet::with_capacity(document.nodes().map_or(0, |nodes| nodes.len()));
        let mut children = HashMap::<_, Vec<_>>::new();
        let mut scenes = Vec::new();
        let mut count = 0;
        for slot in document.nodes().into_iter().flatten() {
            if let Some(scene) = slot.node_as_scene_node() {
                let id = scene.node().id().id();
                if id.is_empty() || !ids.insert(id) {
                    return Err(unread("no unique scene id"));
                }
                if scene.edges().is_some_and(|edges| !edges.is_empty()) {
                    self.unknown += 1;
                }
                scenes.push(id);
                self.scenes.insert(id.to_owned(), scene_of(scene)?);
                continue;
            }
            count += 1;
            let Some((_, head, layer)) = traits(slot) else {
                continue;
            };
            let id = head.id().id();
            if id.is_empty() || !ids.insert(id) {
                return Err(unread("no unique node id"));
            }
            let parent = layer.parent();
            let position = parent.position().unwrap_or_default();
            let layer = Layer {
                slot: slot._tab.loc(),
                locked: head.locked(),
                rotation: layer.post_layout_transform().map(|t| (t.m10(), t.m00())),
                luminance: layer
                    .mask_type_as_layer_mask_type_image()
                    .is_some_and(|image| image.image_mask_type() == fbs::ImageMaskType::Luminance),
            };
            children
                .entry(parent.parent_id().id())
                .or_default()
                .push((position, id, layer));
        }
        if let Some(order) = document.scenes().filter(|order| !order.is_empty()) {
            let mut listed = HashSet::new();
            let ordered: Vec<_> = order.iter().map(|scene| scene.id()).collect();
            if ordered
                .iter()
                .any(|id| !self.scenes.contains_key(*id) || !listed.insert(*id))
            {
                return Err(unread("the scene list does not match the scenes"));
            }
            self.unknown += scenes.len() - ordered.len();
            scenes = ordered;
        }
        if scenes.is_empty() {
            return Err(unread("it has no scene"));
        }
        let tree = std::sync::Arc::make_mut(&mut self.tree);
        tree.insert(
            SCENES.to_owned(),
            scenes.iter().map(|id| (*id).to_owned()).collect(),
        );
        let mut layers = Vec::with_capacity(count);
        while let Some(parent) = scenes.pop() {
            let Some(mut below) = children.remove(parent) else {
                continue;
            };
            below.sort_by_key(|(position, _, _)| *position);
            let mut ids = Vec::with_capacity(below.len());
            for (_, id, layer) in below {
                scenes.push(id);
                ids.push(id.to_owned());
                layers.push(layer);
            }
            tree.insert(parent.to_owned(), ids);
        }
        self.unknown += count - layers.len();
        Ok(layers)
    }
}

/// A Grida file header naming just one slot, and the place its offset is written. FlatBuffers
/// builds from the end; a vector holds its length, then its items, here one relative offset.
fn one_slot() -> (Vec<u8>, usize) {
    let mut new = FlatBufferBuilder::new();
    let slot = fbs::NodeSlot::create(&mut new, &fbs::NodeSlotArgs::default());
    let nodes = new.create_vector(&[slot]);
    let document = fbs::CanvasDocument::create(
        &mut new,
        &fbs::CanvasDocumentArgs {
            nodes: Some(nodes),
            ..Default::default()
        },
    );
    let file = fbs::GridaFile::create(
        &mut new,
        &fbs::GridaFileArgs {
            document: Some(document),
        },
    );
    fbs::finish_grida_file_buffer(&mut new, file);
    let mut header = new.finished_data().to_vec();
    let pointer = header.len() - nodes.value() as usize + size_of::<u32>();
    header.resize(header.len().next_multiple_of(16), 0);
    (header, pointer)
}

fn scene_of(scene: fbs::SceneNode<'_>) -> Result<Scene, Unread> {
    let name = scene.node().name().unwrap_or_default().to_owned();
    let ground = scene
        .scene_background_color()
        .map(|rgba| {
            CGColor32F::new(rgba.r(), rgba.g(), rgba.b(), rgba.a()).map(CGColor32F::to_rgba8)
        })
        .transpose()
        .map_err(unread)?;
    let guides = scene
        .guides()
        .into_iter()
        .flatten()
        .map(|guide| {
            let axis = match guide.axis() {
                fbs::Axis::Vertical => Axis::Y,
                _ => Axis::X,
            };
            Guide {
                axis,
                offset: guide.guide_offset(),
            }
        })
        .collect();
    Ok(Scene {
        name,
        ground,
        guides,
    })
}

pub(super) fn traits(
    slot: fbs::NodeSlot<'_>,
) -> Option<(
    flatbuffers::Table<'_>,
    fbs::SystemNodeTrait<'_>,
    fbs::LayerTrait<'_>,
)> {
    macro_rules! of {
        ($($kind:ident)*) => {
            None$(.or_else(|| slot.$kind().map(|n| (n._tab, n.node(), n.layer()))))*
        };
    }
    of!(node_as_container_node node_as_text_span_node node_as_vector_node
        node_as_basic_shape_node node_as_attributed_text_node node_as_path_node
        node_as_line_node node_as_group_node node_as_tray_node node_as_boolean_operation_node
        node_as_initial_container_node node_as_markdown_embed_node)
}

impl Layer {
    fn fill_in(&self, record: &mut Record) {
        if let Record::Group(group) = record
            && self.rotation.is_none()
            && group.transform == Some(AffineTransform::identity())
        {
            group.transform = None;
        }
        turned::written(record, self.rotation);
        // Grida decodes the tag (image) but not its value (alpha or luminance).
        if self.luminance {
            let mask = Some(LayerMaskType::Image(ImageMaskType::Luminance));
            match record {
                Record::Group(n) => n.mask = mask,
                Record::Tray(n) => n.mask = mask,
                Record::Container(n) => n.mask = mask,
                Record::Rectangle(n) => n.mask = mask,
                Record::Ellipse(n) => n.mask = mask,
                Record::RegularPolygon(n) => n.mask = mask,
                Record::RegularStarPolygon(n) => n.mask = mask,
                Record::Line(n) => n.mask = mask,
                Record::TextSpan(n) => n.mask = mask,
                Record::AttributedText(n) => n.mask = mask,
                Record::Path(n) => n.mask = mask,
                Record::Vector(n) => n.mask = mask,
                Record::BooleanOperation(n) => n.mask = mask,
                Record::MarkdownEmbed(n) => n.mask = mask,
                _ => {}
            }
        }
    }
}
