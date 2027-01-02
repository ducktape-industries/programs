//! A document's tables read as they lie, each value checked as it is read. Anybody writes a file,
//! and the readers made from Grida's schema take it at its word. To have all of a large canvas
//! checked before anything is read costs more than whatever else a draw does. So who stands in whom
//! is read here, and a node is checked by itself once something asks for it.
use flatbuffers::{VOffsetT, Verifiable, Verifier, VerifierOptions};

use super::{Unread, fbs, unread};

const OFFSET: usize = size_of::<u32>();

/// A table in bytes that may be anything: what it has no sound value for, it has not.
#[derive(Clone, Copy)]
pub(super) struct Unsure<'b> {
    bytes: &'b [u8],
    pub at: usize,
    /// How far behind `at` each of its fields lies.
    fields: &'b [u8],
}

/// The nodes of a document, and none for each that is not there.
pub(super) fn nodes(canvas: &[u8]) -> impl Iterator<Item = Option<Unsure<'_>>> {
    let document = Unsure::document(canvas).into_iter();
    document.flat_map(|document| document.tables(fbs::CanvasDocument::VT_NODES))
}

/// Whether all can be read that is said of the node whose slot lies there.
pub(super) fn is_sound(canvas: &[u8], slot: usize) -> Result<(), Unread> {
    let any = VerifierOptions {
        max_tables: usize::MAX,
        ..VerifierOptions::default()
    };
    fbs::NodeSlot::run_verifier(&mut Verifier::new(&any, canvas), slot).map_err(unread)
}

fn two(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*two).into())
}

fn four(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*four))
}

/// Where the offset that lies there leads.
fn led(bytes: &[u8], at: usize) -> Option<usize> {
    at.checked_add(four(bytes, at)? as usize)
}

/// How many there are of what lies there, and the bytes that begin with the first.
fn counted(bytes: &[u8], at: usize) -> Option<(usize, &[u8])> {
    let count = four(bytes, at)? as usize;
    Some((count, &bytes[at + OFFSET..]))
}

impl<'b> Unsure<'b> {
    pub fn document(canvas: &'b [u8]) -> Option<Unsure<'b>> {
        let file = Unsure::of(canvas, led(canvas, 0)?)?;
        file.table(fbs::GridaFile::VT_DOCUMENT)
    }

    fn of(bytes: &'b [u8], at: usize) -> Option<Unsure<'b>> {
        // This one offset leads forwards as well.
        let back = four(bytes, at)?.cast_signed();
        let fields = at.checked_sub_signed(back as isize)?;
        let long = two(bytes, fields)?;
        let fields = bytes[fields..].get(..long)?;
        Some(Unsure { bytes, at, fields })
    }

    /// Where a field lies.
    pub fn field(&self, field: VOffsetT) -> Option<usize> {
        let behind = two(self.fields, field.into())?;
        (behind > 0).then_some(self.at + behind)
    }

    pub fn byte(&self, field: VOffsetT) -> Option<u8> {
        self.bytes.get(self.field(field)?).copied()
    }

    pub fn table(&self, field: VOffsetT) -> Option<Unsure<'b>> {
        Unsure::of(self.bytes, led(self.bytes, self.field(field)?)?)
    }

    pub fn text(&self, field: VOffsetT) -> Option<&'b str> {
        let (long, text) = counted(self.bytes, led(self.bytes, self.field(field)?)?)?;
        str::from_utf8(text.get(..long)?).ok()
    }

    /// Each of a list of tables, and none for one that is not there.
    pub fn tables(&self, field: VOffsetT) -> impl Iterator<Item = Option<Unsure<'b>>> + use<'b> {
        let bytes = self.bytes;
        let listed = self.field(field).and_then(|at| {
            let at = led(bytes, at)?;
            let (count, listed) = counted(bytes, at)?;
            let has_room = count <= listed.len() / OFFSET;
            has_room.then(|| (0..count).map(move |index| at + OFFSET * (index + 1)))
        });
        let listed = listed.into_iter().flatten();
        listed.map(move |at| Unsure::of(bytes, led(bytes, at)?))
    }
}
