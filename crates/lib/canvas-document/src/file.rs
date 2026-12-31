//! A canvas's file, as Grida's own editor saves one: a ZIP archive of its FlatBuffers document,
//! what the archive holds, and the pictures. Grida's own reader and writer say what each node is.
//! They leave out what a node is called, whether it is locked and a scene's guides, which the format
//! has places for, as it does for a vector’s corners and a mask’s kind. Those go through the tables
//! Grida generates from its schema.
mod layers;
mod rounded;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{Display, Formatter};
use std::io::{self, Cursor, Read as _, Write as _};
use std::sync::Arc;

use flatbuffers::{FlatBufferBuilder, Table, VOffsetT, VerifierOptions};
use grida::cg::types::{Paint, ResourceRef};
use grida::io::generated::grida::grida as fbs;
use grida::io::io_grida_fbs::{SCHEMA_VERSION, encode_multi};
use grida::io::io_grida_file::{Format, detect};
use grida::math2::vector2::Axis;
use grida::node::scene_graph::SceneGraph;
use grida::node::schema::{Node as Record, NodeId, Scene as GridaScene};
use grida::runtime::invalidation::lens;
use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::document::{Document, Node, Picture, Pictures, SCENES, Scene};
use crate::read;

const DOCUMENT: &str = "document.grida";
const MANIFEST: &str = "manifest.json";
const PICTURES: &str = "images/";

/// What a paint calls a picture of its own file by, before the picture's name.
const OF_THE_FILE: &str = "res://images/";

/// Why bytes are no canvas.
#[derive(Debug, PartialEq)]
pub struct Unread(String);

impl Display for Unread {
    fn fmt(&self, out: &mut Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Unread {}

fn unread(why: impl Display) -> Unread {
    Unread(why.to_string())
}

/// What an archive says of itself.
#[derive(Serialize)]
struct Manifest<'m> {
    document_file: &'static str,
    version: &'static str,
    images: BTreeMap<&'m str, Entry<'m>>,
}

#[derive(Serialize)]
struct Entry<'m> {
    ext: &'m str,
    bytes: usize,
}

/// A scene for Grida's writer: its id, what is in it, and the id and the place of each node.
type Written<'s> = (
    &'s str,
    &'s GridaScene,
    &'s HashMap<NodeId, String>,
    &'s HashMap<NodeId, String>,
);

impl Document {
    /// The file that holds it, and none where its own file has more than this knows of.
    pub fn write(&self) -> io::Result<Vec<u8>> {
        if self.unknown > 0 {
            return Err(io::Error::other(format!(
                "{} nodes of it are of a newer Grida, and would be lost",
                self.unknown
            )));
        }
        let canvas = self.canvas()?;
        let named = self.nodes.values().flat_map(|node| named(&node.record));
        let named: HashSet<&str> = named.collect();
        let pictures = self.pictures.iter();
        let pictures: Vec<(&String, &Picture)> =
            (pictures.filter(|(name, _)| named.contains(name.as_str()))).collect();
        let manifest = Manifest {
            document_file: DOCUMENT,
            version: SCHEMA_VERSION,
            images: (pictures.iter())
                .map(|(name, Picture { ext, bytes })| {
                    let bytes = bytes.len();
                    (name.as_str(), Entry { ext, bytes })
                })
                .collect(),
        };
        let mut file = ZipWriter::new(Cursor::new(Vec::new()));
        let undated = SimpleFileOptions::default().last_modified_time(DateTime::default());
        // The lightest there is: the usual one takes as long as all else a draw does together, for a
        // file a quarter smaller.
        let packed =
            (undated.compression_method(CompressionMethod::Deflated)).compression_level(Some(1));
        let as_it_is = undated.compression_method(CompressionMethod::Stored);
        file.start_file(MANIFEST, packed)?;
        serde_json::to_writer(&mut file, &manifest)?;
        file.start_file(DOCUMENT, packed)?;
        file.write_all(&canvas)?;
        for (name, Picture { ext, bytes }) in pictures {
            file.start_file(format!("{PICTURES}{name}.{ext}"), as_it_is)?;
            file.write_all(bytes)?;
        }
        Ok(file.finish()?.into_inner())
    }

    /// Its FlatBuffers document alone.
    pub(crate) fn canvas(&self) -> io::Result<Vec<u8>> {
        let scenes = self.scene_ids().iter().filter_map(|id| {
            let read = read::scene(self, id)?;
            let places = places(&read.scene.graph);
            Some((id.as_str(), read, places))
        });
        let scenes: Vec<_> = scenes.collect();
        let scenes: Vec<_> = (scenes.iter())
            .map(|(id, read, places)| (*id, &read.scene, &read.ids, places))
            .collect();
        self.labelled(&scenes).map_err(io::Error::other)
    }

    /// `scenes` as Grida's writer writes them, with what it leaves out. A FlatBuffers table is found
    /// by how far behind its reader it lies, so what is new stands at the end, and what each node says
    /// of itself is read from there.
    fn labelled(&self, scenes: &[Written<'_>]) -> Result<Vec<u8>, Unread> {
        let mut canvas = encode_multi(scenes);
        // SAFETY: Grida's writer finished these bytes just now. To check them as those of a file, which
        // anybody may have written, costs half of what it took to write them.
        let written = unsafe { fbs::root_as_grida_file_unchecked(&canvas) };
        let slots = written.document().and_then(|document| document.nodes());
        let mut new = FlatBufferBuilder::new();
        let mut moved = Vec::new();
        for slot in slots.into_iter().flatten() {
            let Some((of, head)) = head(&slot) else {
                continue;
            };
            let id = head.id().id();
            let scene = slot.node_as_scene_node().zip(self.scenes.get(id));
            let (name, locked) = match (&scene, self.nodes.get(id)) {
                (Some((_, scene)), _) => (Some(scene.name.as_str()), false),
                (None, Some(node)) => (node.name.as_deref(), node.is_locked),
                (None, None) => continue,
            };
            let id = new.create_string(id);
            let id =
                fbs::NodeIdentifier::create(&mut new, &fbs::NodeIdentifierArgs { id: Some(id) });
            let head = fbs::SystemNodeTraitArgs {
                id: Some(id),
                active: head.active(),
                name: name.map(|name| new.create_string(name)),
                locked,
            };
            let head = fbs::SystemNodeTrait::create(&mut new, &head);
            let Some((node, scene)) = scene else {
                moved.push((field(&of, fbs::UnknownNode::VT_NODE), head.value()));
                continue;
            };
            let guides: Vec<_> = (scene.guides.iter())
                .map(|guide| {
                    let axis = match guide.axis {
                        Axis::X => fbs::Axis::Horizontal,
                        Axis::Y => fbs::Axis::Vertical,
                    };
                    let guide_offset = guide.offset;
                    fbs::Guide2D::create(&mut new, &fbs::Guide2DArgs { axis, guide_offset })
                })
                .collect();
            let guides = new.create_vector(&guides);
            let node = fbs::SceneNodeArgs {
                node: Some(head),
                constraints_children: node.constraints_children(),
                scene_background_color: node.scene_background_color(),
                guides: Some(guides),
                ..Default::default()
            };
            let node = fbs::SceneNode::create(&mut new, &node);
            moved.push((field(&slot._tab, fbs::NodeSlot::VT_NODE), node.value()));
        }
        // A builder writes from its end to its beginning, and keeps to even places from there.
        let new = new.unfinished_data();
        let end = (canvas.len() + new.len()).next_multiple_of(16);
        canvas.resize(end - new.len(), 0);
        canvas.extend(new);
        for (field, from_the_end) in moved {
            let at = end - from_the_end as usize;
            let offset = u32::try_from(at - field).map_err(unread)?;
            canvas[field..field + size_of::<u32>()].copy_from_slice(&offset.to_le_bytes());
        }
        rounded::written(self, canvas)
    }
}

/// Nodes as a file gives them back: Grida's writer says of a node what whoever made it had left to
/// the reader, so the same node would come back as another.
pub(crate) fn settled(nodes: BTreeMap<String, Node>) -> BTreeMap<String, Node> {
    if nodes.is_empty() {
        return nodes;
    }
    let mut alone = Document {
        nodes,
        ..Document::default()
    };
    let scene = alone.free_id("settled".to_owned());
    let stand = alone.nodes.keys().cloned().collect();
    alone.scenes.insert(scene.clone(), Scene::default());
    alone.relink([
        (SCENES.to_owned(), Some(vec![scene.clone()])),
        (scene, Some(stand)),
    ]);
    let canvas = alone.canvas().ok();
    let read = canvas.and_then(|canvas| Document::read(&canvas, &alone).ok());
    let mut nodes = alone.nodes;
    nodes.extend(read.into_iter().flat_map(|read| read.nodes));
    nodes
}

/// A document as its bytes have it, once it is sure that they are one: anybody writes the file, and
/// Grida's reader takes it at its word.
fn checked(canvas: &[u8]) -> Result<fbs::CanvasDocument<'_>, Unread> {
    let sure = VerifierOptions {
        max_tables: usize::MAX,
        ..VerifierOptions::default()
    };
    let file = fbs::root_as_grida_file_with_opts(&sure, canvas).map_err(unread)?;
    file.document().ok_or_else(|| unread("it has no document"))
}

/// A node's own table and what it says of itself, where Grida's reader knows its kind.
fn head<'c>(slot: &fbs::NodeSlot<'c>) -> Option<(Table<'c>, fbs::SystemNodeTrait<'c>)> {
    slot.node_as_scene_node()
        .map(|scene| (scene._tab, scene.node()))
        .or_else(|| layers::traits(*slot).map(|(table, head, _)| (table, head)))
}

/// Where in the bytes the kind of the node `id` is said.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn kind_of(canvas: &[u8], id: &str) -> Option<usize> {
    let mut slots = checked(canvas).ok()?.nodes()?.iter();
    let slot = slots.find(|slot| head(slot).is_some_and(|(_, head)| head.id().id() == id))?;
    Some(field(&slot._tab, fbs::NodeSlot::VT_NODE_TYPE))
}

/// Where in the bytes a table's field lies.
fn field(table: &Table<'_>, field: VOffsetT) -> usize {
    table.loc() + usize::from(table.vtable().get(field))
}

/// Inflate straight after the one-slot header used by Grida's single-node reader.
fn unpacked(file: &[u8], known: &Document, canvas: &mut Vec<u8>) -> Result<Pictures, Unread> {
    match detect(file) {
        Format::RawFbs => {
            canvas.extend_from_slice(file);
            return Ok(BTreeMap::new());
        }
        Format::Unknown => return Err(unread("it is no .grida file")),
        Format::Zip => {}
    }
    let mut file = ZipArchive::new(Cursor::new(file)).map_err(unread)?;
    file.by_name(DOCUMENT)
        .map_err(unread)?
        .read_to_end(canvas)
        .map_err(unread)?;
    let mut pictures = BTreeMap::new();
    for index in 0..file.len() {
        let mut entry = file.by_index(index).map_err(unread)?;
        let path = entry.name().map_err(unread)?;
        let named = path.strip_prefix(PICTURES);
        let Some((name, ext)) = named.and_then(|name| name.rsplit_once('.')) else {
            continue;
        };
        let (name, ext) = (name.to_owned(), ext.to_owned());
        // A name in a file brought from another editor need not be a digest. Only share
        // a picture when it is the same one, even if the name has not changed.
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(unread)?;
        let same = known.pictures.get(&name).filter(|p| *p.bytes == bytes[..]);
        let bytes = same.map_or_else(|| Arc::from(bytes), |p| p.bytes.clone());
        if pictures.insert(name, Picture { ext, bytes }).is_some() {
            return Err(unread("two pictures have the same name"));
        }
    }
    Ok(pictures)
}

/// The word that puts each node after the one before it: Grida sorts what stands in one node by
/// these, letter by letter.
fn places(graph: &SceneGraph) -> HashMap<NodeId, String> {
    let mut places = HashMap::new();
    let mut walked = vec![graph.roots()];
    while let Some(children) = walked.pop() {
        for (index, child) in children.iter().enumerate() {
            places.insert(*child, place(index));
            walked.extend(graph.get_children(child).map(Vec::as_slice));
        }
    }
    places
}

/// A letter for how many digits follow, then the digits.
fn place(mut index: usize) -> String {
    const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let base = DIGITS.len();
    let (mut digits, mut many) = (1, base);
    while index >= many {
        index -= many;
        many *= base;
        digits += 1;
    }
    let letter = (b'a'..=b'z').nth(digits - 1).map(char::from);
    let digits = (0..digits).rev().map(|digit| {
        let digit = index / base.pow(digit as u32) % base;
        char::from(DIGITS[digit])
    });
    letter.into_iter().chain(digits).collect()
}

/// Whether a file has a place for a node of this kind.
pub fn keeps(record: &Record) -> bool {
    !matches!(
        record,
        Record::Error(_) | Record::Image(_) | Record::Polygon(_) | Record::HTMLEmbed(_)
    )
}

/// The name a picture of the file has there, as a paint calls it.
pub fn picture_named(image: &ResourceRef) -> &str {
    let (ResourceRef::HASH(image) | ResourceRef::RID(image)) = image;
    let name = image.strip_prefix(OF_THE_FILE).unwrap_or(image);
    name.split_once('.').map_or(name, |(name, _)| name)
}

/// What a paint calls the picture `name` of its file.
pub fn picture_called(name: &str) -> ResourceRef {
    ResourceRef::RID(format!("{OF_THE_FILE}{name}"))
}

/// The pictures a node is painted with.
pub fn named(record: &Record) -> impl Iterator<Item = &str> {
    let strokes = lens::paint_of(record).strokes;
    let runs = match record {
        Record::AttributedText(text) => text.attributed_string.runs.as_slice(),
        _ => &[],
    };
    let regions = match record {
        Record::Vector(shape) => shape.network.regions.as_slice(),
        _ => &[],
    };
    let regions = regions.iter().filter_map(|region| region.fills.as_ref());
    let run_strokes = runs.iter().filter_map(|run| run.strokes.as_ref());
    let paints = record
        .fills()
        .into_iter()
        .chain(strokes)
        .chain(regions)
        .chain(run_strokes);
    let paints = paints.flat_map(|paints| paints.iter());
    let paints = paints.chain(runs.iter().flat_map(|run| run.fills.iter().flatten()));
    paints.filter_map(|paint| match paint {
        Paint::Image(paint) => Some(picture_named(&paint.image)),
        _ => None,
    })
}

#[cfg(test)]
mod tests;
