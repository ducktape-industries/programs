//! A canvas's document as its file has it: in parts, each packed by itself. The first has the scenes
//! and what stands in them, each other one the inside of a frame. So a draw on one screen of hundreds
//! packs that one, and the bytes of all others go into the new file as they are.
//!
//! One after the other the parts are one document of Grida's, and their packed bytes one stream:
//! whoever reads the file whole need not know of them. All that such a reader begins at, the list of
//! every node, stands in front of them. A FlatBuffers table is found by how far behind its reader it
//! lies, so a part is the same bytes wherever it stands.
use std::collections::HashMap;
use std::sync::Arc;

use crc32fast::Hasher;
use flatbuffers::FlatBufferBuilder;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use grida::io::io_grida_fbs::SCHEMA_VERSION;
use serde::{Deserialize, Serialize};

use super::layers::{Source, kind};
use super::tables::{Unsure, nodes};
use super::{Unread, fbs, unread};
use crate::document::{Document, Links, Node, beside};

/// The file that says how long each part is. Grida's reader has no use for it.
pub(super) const LISTED: &str = "parts.json";

/// The lightest there is. The usual one makes a file a quarter smaller and takes three times as long,
/// which a draw pays for the whole screen it touched.
const LIGHTEST: Compression = Compression::fast();

/// A last block with nothing in it, which ends a stream of packed bytes.
const END: [u8; 2] = [3, 0];

/// A builder keeps every number to an even place, and parts end on one, so that it is still one
/// wherever they stand.
const EVEN: usize = 16;

/// Some of a document's bytes, packed so that they are unpacked with nothing before them.
#[derive(Clone, Debug)]
pub(super) struct Packed {
    pub bytes: Vec<u8>,
    /// Of what is packed.
    pub crc: u32,
    pub size: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct Part {
    packed: Packed,
    /// Where each node lies in it.
    slots: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
struct Listed {
    packed: usize,
    bytes: usize,
    crc: u32,
}

/// The insides of a document's frames as its file has them, and the tree they stood in. What is the
/// same in the next file is shared with it.
#[derive(Debug, Default)]
pub(crate) struct Filed {
    pub(super) tree: Arc<Links>,
    pub(super) insides: Vec<Arc<Inside>>,
}

/// All that stands in a frame, and the part of the file that has it.
#[derive(Debug)]
pub(super) struct Inside {
    pub frame: String,
    pub nodes: Vec<(String, Node)>,
    pub part: Part,
}

impl Filed {
    /// Those of the frames in which nothing of `document` is another than in the file.
    pub(super) fn stand_in(&self, document: &Document) -> HashMap<&str, &Arc<Inside>> {
        let nodes = self.insides.iter().map(|inside| inside.nodes.len());
        let mut inside_of = HashMap::with_capacity(nodes.sum());
        for (index, inside) in self.insides.iter().enumerate() {
            let places = inside.nodes.iter();
            inside_of.extend(places.map(|(id, node)| (node.place(), (index, id))));
        }
        // No name is looked up: that costs more than all else, once for each node. But a copy may
        // share the node it is of, so what it is called has to be the same.
        let mut left: Vec<usize> = (self.insides.iter()).map(|one| one.nodes.len()).collect();
        for (id, node) in &document.nodes {
            if let Some((index, was)) = inside_of.get(&node.place())
                && *was == id
            {
                left[*index] -= 1;
            }
        }
        let mut stand: HashMap<&str, &Arc<Inside>> = (self.insides.iter().zip(&left))
            .filter(|(_, left)| **left == 0)
            .map(|(inside, _)| (inside.frame.as_str(), inside))
            .collect();
        if !Arc::ptr_eq(&self.tree, &document.tree) {
            let both = beside(&self.tree, &document.tree);
            for (id, _) in both.filter(|(_, [was, is])| was != is) {
                stand.remove(id.as_str());
                let inside = document.nodes.get(id);
                let inside = inside.and_then(|node| inside_of.get(&node.place()));
                if let Some((index, _)) = inside {
                    stand.remove(self.insides[*index].frame.as_str());
                }
            }
        }
        stand
    }
}

impl Inside {
    /// What stands in `frame` of `document` now, which `part` has.
    pub fn of(document: &Document, frame: &str, part: Part) -> Inside {
        let mut nodes = Vec::new();
        let mut unread = vec![frame];
        while let Some(parent) = unread.pop() {
            for id in document.children(parent) {
                let node = document.nodes.get(id);
                nodes.extend(node.map(|node| (id.clone(), node.clone())));
                unread.push(id);
            }
        }
        Inside {
            frame: frame.to_owned(),
            nodes,
            part,
        }
    }
}

impl Packed {
    fn of(bytes: &[u8]) -> Result<Packed, Unread> {
        let mut packs = Compress::new(LIGHTEST, false);
        let mut packed = Vec::new();
        loop {
            packed.reserve(bytes.len() / 2 + 64);
            let left = &bytes[packs.total_in() as usize..];
            let flush = FlushCompress::Full;
            packs
                .compress_vec(left, &mut packed, flush)
                .map_err(unread)?;
            // It is through once it leaves some of the room it had.
            if packed.len() < packed.capacity() {
                break;
            }
        }
        Ok(Packed {
            bytes: packed,
            crc: crc32fast::hash(bytes),
            size: bytes.len(),
        })
    }

    /// Puts what was packed as `bytes` after what `into` has, and none where that is not as listed.
    /// Whether the checksum is right is not asked: files answers for the bytes.
    fn unpacked(bytes: &[u8], listed: &Listed, into: &mut Vec<u8>) -> Option<Packed> {
        let size = listed.bytes;
        // One more than there is, or the unpacking ends before what closes the part.
        into.try_reserve_exact(size.checked_add(1)?).ok()?;
        let start = into.len();
        let mut unpacks = Decompress::new(false);
        let ended = unpacks.decompress_vec(bytes, into, FlushDecompress::Sync);
        let is_whole = unpacks.total_in() == bytes.len() as u64 && into.len() == start + size;
        let is_open = ended.is_ok_and(|ended| ended != Status::StreamEnd);
        (is_whole && is_open).then(|| Packed {
            bytes: bytes.to_vec(),
            crc: listed.crc,
            size,
        })
    }
}

/// The checksum of all that is packed in these, one after the other.
fn checksum<'p>(all: impl IntoIterator<Item = &'p Packed>) -> u32 {
    let mut crc = Hasher::new();
    for one in all {
        crc.combine(&Hasher::new_with_initial_len(one.crc, one.size as u64));
    }
    crc.finalize()
}

impl Part {
    /// The scenes as Grida's writer has them, or the `is_inside` of a frame, which it takes for one.
    pub fn of(mut canvas: Vec<u8>, is_inside: bool) -> Result<Part, Unread> {
        canvas.resize(canvas.len().next_multiple_of(EVEN), 0);
        let slots = slots(&canvas, is_inside);
        let packed = Packed::of(&canvas)?;
        Ok(Part { packed, slots })
    }

    /// Whether it is the very same bytes.
    pub fn is_the_same(&self, other: &Part) -> bool {
        self.packed.crc == other.packed.crc && self.packed.bytes == other.packed.bytes
    }

    #[cfg(test)]
    pub fn packed(&self) -> &[u8] {
        &self.packed.bytes
    }
}

/// Where the nodes of a part lie. A frame, whose inside a part is, is a node of the first part.
fn slots(canvas: &[u8], is_inside: bool) -> Vec<u32> {
    let is_a_scene = |slot: &Unsure| kind(slot) == fbs::Node::SceneNode;
    let slots = nodes(canvas).flatten();
    let slots = slots.filter(|slot| !is_inside || !is_a_scene(slot));
    slots.map(|slot| slot.at as u32).collect()
}

/// A document of Grida's with these scenes and a list of so many nodes that has none yet, and where
/// the first of them is to be put.
pub(super) fn front(scenes: &[&str], nodes: usize) -> (Vec<u8>, usize) {
    let mut new = FlatBufferBuilder::new();
    let slot = fbs::NodeSlot::create(&mut new, &fbs::NodeSlotArgs::default());
    let nodes = new.create_vector(&vec![slot; nodes]);
    let scenes: Vec<_> = (scenes.iter())
        .map(|id| {
            let id = Some(new.create_string(id));
            fbs::NodeIdentifier::create(&mut new, &fbs::NodeIdentifierArgs { id })
        })
        .collect();
    let args = fbs::CanvasDocumentArgs {
        schema_version: Some(new.create_string(SCHEMA_VERSION)),
        nodes: Some(nodes),
        scenes: Some(new.create_vector(&scenes)),
    };
    let document = Some(fbs::CanvasDocument::create(&mut new, &args));
    let file = fbs::GridaFile::create(&mut new, &fbs::GridaFileArgs { document });
    fbs::finish_grida_file_buffer(&mut new, file);
    let mut front = new.finished_data().to_vec();
    // A builder counts from the end. A vector has its length before what it holds.
    let first = front.len() - nodes.value() as usize + size_of::<u32>();
    front.resize(front.len().next_multiple_of(EVEN), 0);
    (front, first)
}

/// Has the offset `at` some place in the bytes lead to another behind it.
pub(super) fn lead(bytes: &mut [u8], at: usize, to: usize) {
    let offset = (to - at) as u32;
    bytes[at..at + size_of::<u32>()].copy_from_slice(&offset.to_le_bytes());
}

fn front_of(scenes: &[&str], parts: &[&Part]) -> Vec<u8> {
    let nodes = parts.iter().map(|part| part.slots.len()).sum();
    let (mut front, mut at) = front(scenes, nodes);
    let mut start = front.len();
    for part in parts {
        for slot in &part.slots {
            lead(&mut front, at, start + *slot as usize);
            at += size_of::<u32>();
        }
        start += part.packed.size;
    }
    front
}

/// The document of these parts, and the list of them.
pub(super) fn packed(scenes: &[&str], parts: &[&Part]) -> Result<(Packed, Vec<u8>), Unread> {
    let front = Packed::of(&front_of(scenes, parts))?;
    let all = || std::iter::once(&front).chain(parts.iter().map(|part| &part.packed));
    let listed = all().map(|one| Listed {
        packed: one.bytes.len(),
        bytes: one.size,
        crc: one.crc,
    });
    let listed = serde_json::to_vec(&listed.collect::<Vec<_>>()).map_err(unread)?;
    let mut bytes = Vec::with_capacity(all().map(|one| one.bytes.len()).sum::<usize>() + END.len());
    for one in all() {
        bytes.extend_from_slice(&one.bytes);
    }
    bytes.extend(END);
    let packed = Packed {
        bytes,
        crc: checksum(all()),
        size: all().map(|one| one.size).sum(),
    };
    Ok((packed, listed))
}

/// The parts of a packed document, and none where they are not as `listed` says: whatever else
/// wrote the file has left a list of what it was before.
pub(super) fn unpacked(packed: &[u8], crc: u32, listed: &[u8]) -> Option<Vec<(Source, Part)>> {
    let listed: Vec<Listed> = serde_json::from_slice(listed).ok()?;
    let (first, listed) = listed.split_first()?;
    let (now, mut left) = packed.split_at_checked(first.packed)?;
    let mut front = Vec::new();
    let mut all = vec![Packed::unpacked(now, first, &mut front)?];
    let mut parts = Vec::with_capacity(listed.len());
    for (index, part) in listed.iter().enumerate() {
        let now;
        (now, left) = left.split_at_checked(part.packed)?;
        let mut packed = None;
        let source = Source::of(|into| {
            packed = Packed::unpacked(now, part, into);
            Ok(())
        });
        let source = source.ok()?;
        let slots = slots(source.canvas(), index > 0);
        all.push(packed?);
        parts.push((source, slots));
    }
    let whole = checksum(&all);
    let parts: Vec<(Source, Part)> = (parts.into_iter().zip(all.into_iter().skip(1)))
        .map(|((source, slots), packed)| (source, Part { packed, slots }))
        .collect();
    let scenes = parts.first()?.0.scenes()?;
    let said: Vec<&Part> = parts.iter().map(|(_, part)| part).collect();
    let is_so = whole == crc && left == END && front == front_of(&scenes, &said);
    is_so.then_some(parts)
}
