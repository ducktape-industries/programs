//! A canvas's file, as Grida's own editor saves one: a ZIP archive of its FlatBuffers document,
//! what the archive holds, and the pictures. Grida's own reader and writer say what each node is.
//! They leave out what a node is called, whether it is locked and a scene's guides, which the format
//! has places for, as it does for a vector’s corners and a mask’s kind. Those go through the tables
//! Grida generates from its schema.
mod archive;
mod layers;
mod parts;
mod rounded;
mod tables;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::{Display, Formatter};
use std::io::{self, Cursor, Read as _};
use std::sync::Arc;

use flatbuffers::{FlatBufferBuilder, Table, VOffsetT};
use grida::cg::types::{Paint, ResourceRef};
use grida::io::generated::grida::grida as fbs;
use grida::io::io_grida_fbs::{SCHEMA_VERSION, encode_multi};
use grida::io::io_grida_file::{Format, detect};
use grida::math2::vector2::Axis;
use grida::node::scene_graph::SceneGraph;
use grida::node::schema::{Node as Record, NodeId};
use grida::runtime::invalidation::lens;
use serde::Serialize;
use zip::{CompressionMethod, ZipArchive};

use self::archive::Archive;
use self::layers::Source;
use self::parts::{Inside, Part};
use crate::document::{Document, Node, Picture, Pictures, SCENES, Scene};
use crate::read::{self, Read};

pub(crate) use self::parts::Filed;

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

impl From<Unread> for io::Error {
    fn from(why: Unread) -> io::Error {
        io::Error::other(why)
    }
}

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

/// A file's document and its pictures: the bytes of each part, or of all of it where it has none.
type Unpacked<'a> = (Vec<Source>, Vec<Part>, Images<'a>);
type Images<'a> = Option<ZipArchive<Cursor<&'a [u8]>>>;

impl Document {
    pub fn cover_in(file: &[u8]) -> Result<Option<Document>, Unread> {
        let none = Document::default();
        let (document, images) = Document::layers_in(file, &none)?;
        let Some(cover) = document.cover() else {
            return Ok(None);
        };
        let mut taken = document.taken_out(&[(&cover, [0., 0.])]);
        let shown = taken.picture_names();
        taken.pictures = pictures(images, &none, |name| shown.contains(name))?;
        Ok(Some(taken))
    }

    fn picture_names(&self) -> HashSet<&str> {
        self.nodes
            .values()
            .flat_map(|node| named(node.record()))
            .collect()
    }

    /// The file that holds it, and none where its own file has more than this knows of.
    pub fn write(&self) -> io::Result<Vec<u8>> {
        self.written().map(|(file, _)| file)
    }

    /// The file that holds it, and the document as it is once that is its file: whoever goes on from
    /// that one packs only what becomes another.
    pub fn written(&self) -> io::Result<(Vec<u8>, Document)> {
        if self.unknown > 0 {
            return Err(io::Error::other(format!(
                "{} nodes of it are of a newer Grida, and would be lost",
                self.unknown
            )));
        }
        let scenes = self.scene_ids().iter().map(String::as_str);
        let scenes: Vec<&str> = scenes.filter(|id| self.scenes.contains_key(*id)).collect();
        let alone = scenes.iter();
        let alone = alone.filter_map(|id| Some((*id, read::frames(self, id)?)));
        let alone = Part::of(self.labelled(&alone.collect::<Vec<_>>())?, false)?;
        let insides = self.insides(&scenes)?;
        let parts = insides.iter().map(|inside| &inside.part);
        let parts: Vec<&Part> = std::iter::once(&alone).chain(parts).collect();
        let (document, listed) = parts::packed(&scenes, &parts)?;
        let pictures = self.shown();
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
        let mut file = Archive::default();
        file.keeps(MANIFEST, &serde_json::to_vec(&manifest)?)?;
        file.keeps(parts::LISTED, &listed)?;
        file.takes(DOCUMENT, &document)?;
        for (name, Picture { ext, bytes }) in pictures {
            file.keeps(&format!("{PICTURES}{name}.{ext}"), bytes)?;
        }
        let filed = Filed {
            tree: Arc::clone(&self.tree),
            insides,
        };
        let written = Document {
            filed: Arc::new(filed),
            ..self.clone()
        };
        Ok((file.finish()?, written))
    }

    /// The pictures its nodes show. To know them takes every node, so none is asked where there is
    /// no picture.
    fn shown(&self) -> Vec<(&String, &Picture)> {
        if self.pictures.is_empty() {
            return Vec::new();
        }
        let named = self.picture_names();
        let pictures = self.pictures.iter();
        let shown = pictures.filter(|(name, _)| named.contains(name.as_str()));
        shown.collect()
    }

    /// The inside of each frame, from the file the document is of where that has it as it is.
    fn insides(&self, scenes: &[&str]) -> Result<Vec<Arc<Inside>>, Unread> {
        let stand = self.filed.stand_in(self);
        let frames = scenes.iter().flat_map(|scene| self.children(scene));
        let insides = frames.filter(|frame| !self.children(frame).is_empty());
        let insides = insides.map(|frame| {
            if let Some(stands) = stand.get(frame.as_str()) {
                return Ok(Arc::clone(stands));
            }
            let inside = [(frame.as_str(), read::inside(self, frame))];
            let part = Part::of(self.labelled(&inside)?, true)?;
            Ok(Arc::new(Inside::of(self, frame, part)))
        });
        insides.collect()
    }

    /// Its FlatBuffers document alone, in one part.
    pub(crate) fn canvas(&self) -> Result<Vec<u8>, Unread> {
        let scenes = self.scene_ids().iter();
        let scenes = scenes.filter_map(|id| Some((id.as_str(), read::scene(self, id)?)));
        self.labelled(&scenes.collect::<Vec<_>>())
    }

    /// `scenes` as Grida's writer writes them, each under its id, with what it leaves out. A
    /// FlatBuffers table is found by how far behind its reader it lies, so what is new stands at the
    /// end, and what each node says of itself is read from there.
    fn labelled(&self, scenes: &[(&str, Read)]) -> Result<Vec<u8>, Unread> {
        let seats = scenes.iter().map(|(_, read)| places(&read.scene.graph));
        let seats: Vec<_> = seats.collect();
        let written: Vec<_> = (scenes.iter().zip(&seats))
            .map(|((id, read), places)| (*id, &read.scene, &read.ids, places))
            .collect();
        let mut canvas = encode_multi(&written);
        // SAFETY: Grida's writer finished these bytes just now. To check them as those of a file, which
        // anybody may have written, costs half of what it took to write them.
        let written = unsafe { sure(&canvas) };
        let slots = written.and_then(|document| document.nodes());
        let mut new = FlatBufferBuilder::new();
        let mut moved = Vec::new();
        for slot in slots.into_iter().flatten() {
            // What it has no place for, it writes as a node of no kind.
            let Some((of, head)) = head(&slot) else {
                return Err(unread("a file has no place for one of its nodes"));
            };
            let id = head.id().id();
            let scene = slot.node_as_scene_node();
            let scene = scene.map(|node| self.scenes.get(id).map(|scene| (node, scene)));
            let (name, locked) = match (&scene, self.nodes.get(id)) {
                (Some(Some((_, scene))), _) => (Some(scene.name.as_str()), false),
                (None, Some(node)) => (node.name.as_deref(), node.is_locked),
                // A frame whose inside this is stands in another part.
                _ => continue,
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
            let Some((node, scene)) = scene.flatten() else {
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
            parts::lead(&mut canvas, field, end - from_the_end as usize);
        }
        let ids = scenes.iter().flat_map(|(_, read)| read.ids.values());
        Ok(rounded::written(self, canvas, ids))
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

/// The document in bytes that are sure to have one.
///
/// # Safety
///
/// Grida's own writer made them, or all that is read of them was checked.
unsafe fn sure(canvas: &[u8]) -> Option<fbs::CanvasDocument<'_>> {
    // SAFETY: whoever calls says so.
    let file = unsafe { fbs::root_as_grida_file_unchecked(canvas) };
    file.document()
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
    let mut slots = tables::nodes(canvas).flatten();
    let slot = slots.find(|slot| {
        let node = slot.table(fbs::NodeSlot::VT_NODE);
        let named = node.and_then(|node| layers::named(node, fbs::UnknownNode::VT_NODE));
        named.is_some_and(|(_, own)| own == id)
    });
    slot?.field(fbs::NodeSlot::VT_NODE_TYPE)
}

/// Where in the bytes a table's field lies.
fn field(table: &Table<'_>, field: VOffsetT) -> usize {
    table.loc() + usize::from(table.vtable().get(field))
}

fn unpacked(file: &[u8]) -> Result<Unpacked<'_>, Unread> {
    match detect(file) {
        Format::RawFbs => {
            let whole = Source::of(|into| {
                into.extend_from_slice(file);
                Ok(())
            });
            return Ok((vec![whole?], Vec::new(), None));
        }
        Format::Unknown => return Err(unread("it is no .grida file")),
        Format::Zip => {}
    }
    let mut archive = ZipArchive::new(Cursor::new(file)).map_err(unread)?;
    let (sources, parts) = match parted(file, &mut archive) {
        Some(parted) => parted.into_iter().unzip(),
        None => {
            let whole = Source::of(|into| {
                let mut document = archive.by_name(DOCUMENT).map_err(unread)?;
                document.read_to_end(into).map(|_| ()).map_err(unread)
            });
            (vec![whole?], Vec::new())
        }
    };
    Ok((sources, parts, Some(archive)))
}

/// The document of a file in the parts it was written in, and none where it was not or is another
/// since.
fn parted(file: &[u8], archive: &mut ZipArchive<Cursor<&[u8]>>) -> Option<Vec<(Source, Part)>> {
    let mut listed = Vec::new();
    let mut list = archive.by_name(parts::LISTED).ok()?;
    list.read_to_end(&mut listed).ok()?;
    drop(list);
    let document = archive.by_name(DOCUMENT).ok()?;
    let is_packed = document.compression() == CompressionMethod::Deflated;
    let start = usize::try_from(document.data_start()?).ok()?;
    let long = usize::try_from(document.compressed_size()).ok()?;
    let packed = file.get(start..)?.get(..long)?;
    is_packed.then(|| parts::unpacked(packed, document.crc32(), &listed))?
}

fn pictures(
    images: Images<'_>,
    known: &Document,
    wanted: impl Fn(&str) -> bool,
) -> Result<Pictures, Unread> {
    let mut pictures = BTreeMap::new();
    let Some(mut file) = images else {
        return Ok(pictures);
    };
    for index in 0..file.len() {
        let mut entry = file.by_index(index).map_err(unread)?;
        let path = entry.name().map_err(unread)?;
        let named = path.strip_prefix(PICTURES);
        let Some((name, ext)) = named.and_then(|name| name.rsplit_once('.')) else {
            continue;
        };
        if !wanted(name) {
            continue;
        }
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
