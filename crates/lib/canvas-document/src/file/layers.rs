//! Read a document's tree at once and a node when somebody asks for it. Grida's whole-file reader
//! decodes every node, and builds a graph of all of them for each scene. We keep the tree
//! ourselves, and need no graph until a frame is to be shown. So give Grida's single-node reader the
//! slot that is asked for, without copying any of the data it points at.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use flatbuffers::{Table, VOffsetT};
use grida::cg::{CGColor32F, ImageMaskType, LayerMaskType};
use grida::io::io_grida_fbs::decode_single_node;
use grida::math2::transform::AffineTransform;
use grida::math2::vector2::Axis;
use grida::node::schema::{ErrorNodeRec, Node as Record, Size};
use grida_editor::document::Guide;

use super::parts::{Filed, Inside, front, lead};
use super::tables::{Unsure, is_sound, nodes};
use super::{Images, Unread, fbs, pictures, sure, unpacked, unread};
use crate::document::{Document, Node, SCENES, Scene};
use crate::turned;

/// The bytes of a document of Grida's, or of a part of one. Grida's reader of a single node takes the
/// first of a document's, so before them stands a front of our own, whose one node is whichever is
/// wanted.
#[derive(Debug)]
pub(super) struct Source {
    bytes: Vec<u8>,
    /// Where the front says which node it has.
    node: usize,
    start: usize,
}

/// A node as the tree has it.
struct Layer {
    id: String,
    name: Option<String>,
    is_locked: bool,
    /// The source it is in, and where its slot lies there.
    part: usize,
    slot: usize,
}

/// What the single-node reader leaves for us to read.
struct Rest {
    luminance: bool,
    rotation: Option<(f32, f32)>,
}

impl Source {
    /// The bytes `fill` puts there.
    pub fn of(fill: impl FnOnce(&mut Vec<u8>) -> Result<(), Unread>) -> Result<Source, Unread> {
        let (mut bytes, node) = front(&[], 1);
        let start = bytes.len();
        fill(&mut bytes)?;
        Ok(Source { bytes, node, start })
    }

    pub fn canvas(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    /// The scenes in their order, where it says one.
    pub fn scenes(&self) -> Option<Vec<&str>> {
        let document = Unsure::document(self.canvas())?;
        let scenes = document.tables(fbs::CanvasDocument::VT_SCENES);
        scenes.map(|id| id?.text(ID)).collect()
    }

    fn scene(&self, slot: usize) -> Result<fbs::SceneNode<'_>, Unread> {
        is_sound(self.canvas(), slot)?;
        // SAFETY: it was checked just now.
        let slot = unsafe { fbs::NodeSlot::init_from_table(Table::new(self.canvas(), slot)) };
        let scene = slot.node_as_scene_node();
        scene.ok_or_else(|| unread("no scene where it says one is"))
    }

    /// The node whose slot lies there, and Grida's word for one that is broken where its bytes are
    /// none.
    fn decoded(&mut self, slot: usize) -> Record {
        self.read(slot).unwrap_or_else(|Unread(error)| {
            Record::Error(ErrorNodeRec {
                active: true,
                transform: AffineTransform::identity(),
                size: Size {
                    width: 0.,
                    height: 0.,
                },
                error,
                opacity: 1.,
            })
        })
    }

    fn read(&mut self, slot: usize) -> Result<Record, Unread> {
        is_sound(self.canvas(), slot)?;
        lead(&mut self.bytes, self.node, self.start + slot);
        let mut record = decode_single_node(&self.bytes).map_err(unread)?.node;
        // SAFETY: the front is a document of ours, and its one node was checked just now.
        let one = unsafe { sure(&self.bytes) };
        let one = one.and_then(|one| traits(one.nodes()?.iter().next()?));
        if let Some((_, _, layer)) = one {
            Rest::of(layer).fill_in(&mut record);
        }
        Ok(record)
    }
}

impl Document {
    /// What `file` holds. A node and a picture that `known` has as well are shared with it.
    pub fn read(file: &[u8], known: &Document) -> Result<Document, Unread> {
        let (mut read, images) = Document::layers_in(file, known)?;
        read.pictures = pictures(images, known, |_| true)?;
        Ok(read)
    }

    pub(super) fn layers_in<'a>(
        file: &'a [u8],
        known: &Document,
    ) -> Result<(Document, Images<'a>), Unread> {
        let (sources, parts, images) = unpacked(file)?;
        let mut read = Document::default();
        let (layers, frames) = read.tree_of(&sources)?;
        // A part that the file of `known` has too is known with its nodes: none is decoded to compare.
        let insides = known.filed.insides.iter();
        let knows: HashMap<&str, _> = insides.map(|one| (one.frame.as_str(), one)).collect();
        let mut stand = HashMap::new();
        let insides = frames.into_iter().zip(parts.into_iter().skip(1));
        let insides = insides.map(|(frame, part)| {
            let same = knows.get(frame.as_str());
            match same.filter(|same| same.part.is_the_same(&part)) {
                Some(same) => {
                    stand.extend(same.nodes.iter().map(|(id, node)| (id.as_str(), node)));
                    Ok(Arc::clone(same))
                }
                None => Err(Inside {
                    frame,
                    nodes: Vec::new(),
                    part,
                }),
            }
        });
        let mut insides: Vec<Result<Arc<Inside>, Inside>> = insides.collect();
        let sources = sources.into_iter().map(|one| Arc::new(Mutex::new(one)));
        let sources: Vec<_> = sources.collect();
        let nodes = layers.into_iter().map(|layer| {
            if let Some(same) = stand.get(layer.id.as_str()) {
                return (layer.id, Node::clone(same));
            }
            let (source, slot) = (Arc::clone(&sources[layer.part]), layer.slot);
            let decodes = move || {
                // Whoever failed in here left the bytes as they were.
                let mut source = source.lock().unwrap_or_else(PoisonError::into_inner);
                Box::new(source.decoded(slot))
            };
            let node = Node::decoded_by(Box::new(decodes), layer.name, layer.is_locked);
            let same = known.nodes.get(&layer.id).filter(|known| **known == node);
            let node = same.cloned().unwrap_or(node);
            let inside = layer.part.checked_sub(1);
            if let Some(Err(inside)) = inside.and_then(|index| insides.get_mut(index)) {
                inside.nodes.push((layer.id.clone(), node.clone()));
            }
            (layer.id, node)
        });
        read.nodes = nodes.collect();
        let insides = insides.into_iter();
        read.filed = Arc::new(Filed {
            tree: Arc::clone(&read.tree),
            insides: insides.map(|one| one.unwrap_or_else(Arc::new)).collect(),
        });
        Ok((read, images))
    }

    /// The scenes, then the nodes that stand in them in the order Grida draws them (by their
    /// position strings, in file order where equal). Do not follow a detached subtree or cycle,
    /// and do not let an edit throw such nodes away. Beside the nodes, the frame each part after
    /// the first is the inside of, and none where somebody parted the document otherwise.
    fn tree_of<'s>(&mut self, sources: &'s [Source]) -> Result<(Vec<Layer>, Vec<String>), Unread> {
        let nodes_of = |one: &'s Source| nodes(one.canvas());
        let mut ids = HashSet::with_capacity(sources.iter().flat_map(nodes_of).count());
        let mut children = HashMap::<_, Vec<_>>::new();
        let mut scenes = Vec::new();
        let mut frames = vec![None; sources.len()];
        let mut count = 0;
        let slots = sources.iter().enumerate();
        let slots = slots.flat_map(|(part, one)| nodes_of(one).map(move |slot| (part, slot)));
        for (part, slot) in slots {
            let slot = slot.ok_or_else(|| unread("a node of it is not there"))?;
            let node = slot.table(fbs::NodeSlot::VT_NODE);
            let kind = kind(&slot);
            if kind == fbs::Node::SceneNode {
                let scene = node.and_then(|node| named(node, fbs::SceneNode::VT_NODE));
                let id = scene.map(|(_, id)| id);
                // Grida's writer took the frame for a scene, to write its inside alone.
                if part > 0 {
                    frames[part] = id;
                    continue;
                }
                let id = id.filter(|id| ids.insert(*id));
                let id = id.ok_or_else(|| unread("no unique scene id"))?;
                scenes.push(id);
                let scene = sources[part].scene(slot.at)?;
                if scene.edges().is_some_and(|edges| !edges.is_empty()) {
                    self.unknown += 1;
                }
                self.scenes.insert(id.to_owned(), scene_of(scene)?);
                continue;
            }
            count += 1;
            let Some([head, layer]) = fields(kind) else {
                continue;
            };
            let head = node.and_then(|node| named(node, head));
            let head = head.filter(|(_, id)| ids.insert(*id));
            let (head, id) = head.ok_or_else(|| unread("no unique node id"))?;
            let stands = node.and_then(|node| stands(node, layer));
            let (parent, position) =
                stands.ok_or_else(|| unread(format!("{id} stands in nothing")))?;
            let children: &mut Vec<_> = children.entry(parent).or_default();
            children.push((position, id, part, slot.at, head));
        }
        let order = sources.first().and_then(Source::scenes);
        let order = order.ok_or_else(|| unread("it has no list of scenes that can be read"))?;
        if !order.is_empty() {
            let mut listed = HashSet::new();
            if order
                .iter()
                .any(|id| !self.scenes.contains_key(*id) || !listed.insert(*id))
            {
                return Err(unread("the scene list does not match the scenes"));
            }
            self.unknown += scenes.len() - order.len();
            scenes = order;
        }
        if scenes.is_empty() {
            return Err(unread("it has no scene"));
        }
        let order = scenes.iter().map(|id| (*id).to_owned()).collect();
        let mut links = vec![(SCENES.to_owned(), order)];
        let mut layers = Vec::with_capacity(count);
        let mut insides = HashSet::new();
        let mut is_ours =
            (frames.iter().skip(1)).all(|frame| frame.is_some() && insides.insert(*frame));
        // Each with the frame that what stands in it is inside of.
        let mut parents: Vec<_> = scenes.into_iter().map(|scene| (scene, None)).collect();
        while let Some((parent, frame)) = parents.pop() {
            let Some(mut below) = children.remove(parent) else {
                continue;
            };
            below.sort_by_key(|(position, ..)| *position);
            let mut ids = Vec::with_capacity(below.len());
            for (_, id, part, slot, head) in below {
                is_ours &= frames[part] == frame;
                parents.push((id, frame.or(Some(id))));
                ids.push(id.to_owned());
                layers.push(Layer {
                    id: id.to_owned(),
                    name: head.text(fbs::SystemNodeTrait::VT_NAME).map(str::to_owned),
                    is_locked: head.byte(fbs::SystemNodeTrait::VT_LOCKED) == Some(1),
                    part,
                    slot,
                });
            }
            links.push((parent.to_owned(), ids));
        }
        self.tree = Arc::new(links.into_iter().collect());
        self.unknown += count - layers.len();
        let frames = frames.into_iter().flatten().filter(|_| is_ours);
        Ok((layers, frames.map(str::to_owned).collect()))
    }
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

const ID: VOffsetT = fbs::NodeIdentifier::VT_ID;

/// The kind of the node that lies in a slot.
pub(super) fn kind(slot: &Unsure<'_>) -> fbs::Node {
    fbs::Node(slot.byte(fbs::NodeSlot::VT_NODE_TYPE).unwrap_or_default())
}

/// What a node says of itself in its field `head`, and its id.
pub(super) fn named<'b>(node: Unsure<'b>, head: VOffsetT) -> Option<(Unsure<'b>, &'b str)> {
    let head = node.table(head)?;
    let id = head.table(fbs::SystemNodeTrait::VT_ID)?.text(ID)?;
    (!id.is_empty()).then_some((head, id))
}

/// What a node stands in, as its field `layer` says it, and its place among what stands there.
fn stands<'b>(node: Unsure<'b>, layer: VOffsetT) -> Option<(&'b str, &'b str)> {
    let stands = node.table(layer)?.table(fbs::LayerTrait::VT_PARENT)?;
    let parent = stands.table(fbs::ParentReference::VT_PARENT_ID)?;
    let position = stands.text(fbs::ParentReference::VT_POSITION);
    Some((parent.text(ID)?, position.unwrap_or_default()))
}

/// What every node says of itself, and what one that is drawn does, with the table that has both.
type Traits<'n> = (Table<'n>, fbs::SystemNodeTrait<'n>, fbs::LayerTrait<'n>);

macro_rules! of_kinds {
    ($($kind:ident $of_kind:ident)*) => {
        pub(super) fn traits(slot: fbs::NodeSlot<'_>) -> Option<Traits<'_>> {
            None$(.or_else(|| slot.$of_kind().map(|n| (n._tab, n.node(), n.layer()))))*
        }

        /// Where the table of a node of each kind that `traits` knows has them.
        pub(super) fn fields(kind: fbs::Node) -> Option<[VOffsetT; 2]> {
            match kind {
                $(fbs::Node::$kind => Some([fbs::$kind::VT_NODE, fbs::$kind::VT_LAYER]),)*
                _ => None,
            }
        }
    };
}

of_kinds! {
    ContainerNode node_as_container_node
    TextSpanNode node_as_text_span_node
    VectorNode node_as_vector_node
    BasicShapeNode node_as_basic_shape_node
    AttributedTextNode node_as_attributed_text_node
    PathNode node_as_path_node
    LineNode node_as_line_node
    GroupNode node_as_group_node
    TrayNode node_as_tray_node
    BooleanOperationNode node_as_boolean_operation_node
    InitialContainerNode node_as_initial_container_node
    MarkdownEmbedNode node_as_markdown_embed_node
}

impl Rest {
    fn of(layer: fbs::LayerTrait<'_>) -> Rest {
        Rest {
            rotation: layer.post_layout_transform().map(|t| (t.m10(), t.m00())),
            luminance: layer
                .mask_type_as_layer_mask_type_image()
                .is_some_and(|image| image.image_mask_type() == fbs::ImageMaskType::Luminance),
        }
    }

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
