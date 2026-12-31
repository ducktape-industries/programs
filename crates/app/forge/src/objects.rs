//! `gitcore::Objects` over the store: an object is the blob whose id is its oid, or is read from its
//! entry in a pack Forge holds (`state::PLACES`), and what a commit or a tag names is its row in
//! `state::LINKS`.

pub use forge_contract::{blob_id_of, hash_kind_of, hash_of, oid_of};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use ::program::{BlobHeader, BlobId, Error, Range};
use ::program::{ExecCtx, QueryCtx, code, not_found};
use gitcore::pack::{self, Stored};
use gitcore::{
    CommitLink, Error as GitError, Hash, Kind, Link, Mode, Object, Objects, Oid, Tree, WriteObjects,
};
use store::{KeyCodec, Set};

use crate::counts::{Brought, may_go, stays};
use crate::stages::Upload;
use crate::state::{
    BROUGHT_BY, HeldLink, LANDED_IN, LINKS, MADE_FROM, MadeFrom, OBJECTS, OnSpine, PLACED_BY_TREE,
    Place, SPINES, TAKEN_IN_BY, place_of,
};

pub(crate) const BUDGET: u64 = store::FUEL_OF_A_PAGE;
const FUEL_OF_A_SECOND: u64 = 1_000_000_000;
const MOST_A_RUN_OF_A_PUSH_SPENDS: u64 = FUEL_OF_A_SECOND / 2;
// A full piece of a blob read, and what opening a shorter one costs before its bytes; a row or a
// blob's header looked up, its key and call with it; and a blob no program holds, which core asks the
// blobs program about.
const PIECE: u64 = 2_000_000;
const PIECE_OPENED: u64 = 50_000;
const ROW: u64 = 12_000;
const UNHELD: u64 = 200_000;
// Forge's own work, as its wasm was measured: on each byte of an object, on each byte of a tree whose
// changes it lists, and to unpack a pack's entry.
const BYTE: u64 = 64;
const CHANGES_BYTE: u64 = 400;
const UNPACKED: u64 = 100_000;
pub(crate) const ROW_WRITTEN: u64 = 105_000;
// An object: its blob put, its own row, and the stage it may wait in.
const OBJECT_STORED: u64 = 3 * ROW_WRITTEN + 2 * ROW_WRITTEN + 3 * ROW + 130_000;
const LISTED_LATE: u64 = 3 * ROW_WRITTEN + 2 * ROW_WRITTEN + 7 * ROW + UNHELD;
const BYTE_INFLATED: u64 = 100;
const BYTE_MADE: u64 = 75;
const TREE_BYTE_MORE: u64 = 140;
const BASE_BYTE: u64 = 10;
const PACK_BYTE_READ: u64 = 8;
const REF_MOVED: u64 = 25_000_000;
// How a node stores a blob and prices a read of it: by the MiB (core's `blob::FRAME_BYTES`).
pub(crate) const PIECE_BYTES: u64 = 1 << 20;

// What core charges for reading `pieces` of a blob that hold `bytes` (`price::decoded`).
fn decoded(pieces: u64, bytes: u64) -> u64 {
    let by_bytes = (PIECE - PIECE_OPENED).saturating_mul(bytes) / PIECE_BYTES;
    PIECE_OPENED.saturating_mul(pieces).saturating_add(by_bytes)
}

// What one listed late costs beyond that, unless it is a blob: its body is read for what it names, which waits
// to be counted.
fn named_late(header: &BlobHeader) -> u64 {
    let names_none = header.kind == Kind::Blob.as_str();
    if names_none {
        return 0;
    }
    let read = decoded(header.len.div_ceil(PIECE_BYTES), header.len);
    let parsed = BYTE.saturating_mul(header.len);
    let kept = TREE_BYTE_MORE.saturating_mul(header.len);
    (4 * ROW_WRITTEN + 7 * ROW)
        .saturating_add(read)
        .saturating_add(parsed)
        .saturating_add(kept)
}

pub(crate) fn object_not_held(oid: impl std::fmt::Display) -> Error {
    not_found(format!("object {oid} is not held by this node"))
}

// What one run may still spend, what counting short pieces by their bytes spared it, and the piece it
// read last, which is free to read again.
#[derive(Clone, Copy)]
struct Left {
    objects: u64,
    bytes: u64,
    fuel: u64,
    spared: u64,
    last: Option<(BlobId, u64)>,
    a_page_follows: bool,
    refused: bool,
    may_overdraw: bool,
}

impl Left {
    fn pay(self, price: u64) -> Option<Left> {
        let fuel = match self.may_overdraw {
            true => self.fuel.saturating_sub(price),
            false => self.fuel.checked_sub(price)?,
        };
        Some(Left { fuel, ..self })
    }
}

const TWINS_AT_ONCE: u64 = 8;

/// A commit's depth on its spine and its id, in the order `PLACED_BY_TREE` lists those of one tree.
pub(crate) type AtDepth = (u64, Vec<u8>);

/// A row read once is kept, a missing one too.
type Rows<T> = Rc<RefCell<BTreeMap<Oid, Option<Rc<T>>>>>;

// Its clones read on the one budget it was opened with, and each link it read and each object it found
// held is kept: what an object names never changes, and none is let go of while a store reads.
#[derive(Clone)]
pub struct ObjectStore<'a> {
    sandbox: &'a QueryCtx,
    left: Option<Rc<Cell<Left>>>,
    links: Rc<RefCell<BTreeMap<Oid, Link>>>,
    // Each object found held, and whether it may go.
    known: Rc<RefCell<BTreeMap<Oid, bool>>>,
    asked: Rc<RefCell<BTreeSet<Oid>>>,
    made: Rows<MadeFrom>,
    spines: Rows<OnSpine>,
    max_object_size: u64,
    byte: u64,
    by_bytes: bool,
}

pub(crate) enum Held {
    Loose(BlobHeader),
    Packed(Place),
}

impl Held {
    pub(crate) fn header(self) -> BlobHeader {
        match self {
            Held::Loose(header) => header,
            Held::Packed(place) => BlobHeader {
                kind: Kind::from(place.kind).as_str().to_owned(),
                len: place.len,
            },
        }
    }

    fn kind(&self) -> gitcore::Result<Kind> {
        match self {
            Held::Loose(header) => Kind::parse(header.kind.as_bytes()),
            Held::Packed(place) => Ok(Kind::from(place.kind)),
        }
    }

    fn len(&self) -> u64 {
        match self {
            Held::Loose(header) => header.len,
            Held::Packed(place) => place.len,
        }
    }
}

impl<'a> ObjectStore<'a> {
    pub fn new(sandbox: &'a QueryCtx) -> ObjectStore<'a> {
        ObjectStore {
            sandbox,
            left: None,
            links: Rc::default(),
            known: Rc::default(),
            asked: Rc::default(),
            made: Rows::default(),
            spines: Rows::default(),
            max_object_size: u64::MAX,
            byte: BYTE,
            by_bytes: false,
        }
    }

    pub fn querying(sandbox: &'a QueryCtx, bounds: &crate::Bounds, reads: u64) -> Self {
        let left = Left {
            objects: reads,
            bytes: bounds.diff_bytes,
            fuel: BUDGET,
            spared: 0,
            last: None,
            a_page_follows: false,
            refused: false,
            may_overdraw: false,
        };
        Self {
            left: Some(Rc::new(Cell::new(left))),
            max_object_size: bounds.max_object_size,
            ..Self::new(sandbox)
        }
    }

    fn receiving(sandbox: &'a QueryCtx) -> Self {
        let left = Left {
            objects: u64::MAX,
            bytes: u64::MAX,
            fuel: MOST_A_RUN_OF_A_PUSH_SPENDS,
            spared: 0,
            last: None,
            a_page_follows: false,
            refused: false,
            may_overdraw: true,
        };
        Self {
            left: Some(Rc::new(Cell::new(left))),
            byte: BASE_BYTE,
            ..Self::new(sandbox)
        }
    }

    // The same store and budget for reads that no later page can take up. A node may charge a short
    // piece as a full one, as core did before it charged by the byte and as a block does below
    // `Version::BytesDecoded`. A page that counts so only ends sooner. What has no page would be
    // refused, so it counts what the piece costs.
    pub(crate) fn without_a_page(&self) -> Self {
        Self {
            by_bytes: true,
            ..self.clone()
        }
    }

    pub(crate) fn made_from(&self, id: &Oid) -> gitcore::Result<Option<Rc<MadeFrom>>> {
        let known = self.made.borrow().get(id).cloned();
        if let Some(made) = known {
            return Ok(made);
        }
        self.spend_row()?;
        let made = MADE_FROM
            .get(self.sandbox, &id.as_bytes().to_vec())
            .map_err(|_| GitError::Storage)?;
        let named = made.as_ref().map_or(0, |made| made.commits.len());
        let bytes = named.saturating_mul(id.as_bytes().len());
        self.spend_fuel(BYTE.saturating_mul(bytes as u64))?;
        let made = made.map(Rc::new);
        self.made.borrow_mut().insert(*id, made.clone());
        Ok(made)
    }

    pub(crate) fn made_of(&self, id: &Oid) -> gitcore::Result<Vec<Oid>> {
        let made = self.made_from(id)?;
        let named = made.iter().flat_map(|made| &made.commits);
        named
            .map(|named| Oid::from_bytes(id.hash(), named))
            .collect()
    }

    pub(crate) fn rebased_from(&self, id: &Oid) -> gitcore::Result<Option<Oid>> {
        let made = self.made_from(id)?;
        let rebased = made.as_ref().and_then(|made| made.rebased.as_ref());
        rebased
            .map(|rebased| Oid::from_bytes(id.hash(), rebased))
            .transpose()
    }

    pub(crate) fn on_spine(&self, id: &Oid) -> gitcore::Result<Option<Rc<OnSpine>>> {
        let known = self.spines.borrow().get(id).cloned();
        if let Some(row) = known {
            return Ok(row);
        }
        self.spend_row()?;
        let row = SPINES
            .get(self.sandbox, &id.as_bytes().to_vec())
            .map_err(|_| GitError::Storage)?
            .map(Rc::new);
        self.spines.borrow_mut().insert(*id, row.clone());
        Ok(row)
    }

    pub(crate) fn now_on_spine(&self, id: Oid, row: OnSpine) {
        self.spines.borrow_mut().insert(id, Some(Rc::new(row)));
    }

    pub(crate) fn brought_by(&self, start: &Oid) -> gitcore::Result<Vec<Oid>> {
        let under = BROUGHT_BY.prefix_of(&start.as_bytes().to_vec());
        let rows = self.listed(&BROUGHT_BY, under)?.into_iter();
        rows.map(|(_, by)| Oid::from_bytes(start.hash(), &by))
            .collect()
    }

    pub(crate) fn is_taken_in_by(&self, side: &Oid, by: &Oid) -> gitcore::Result<bool> {
        self.spend_row()?;
        let row = (side.as_bytes().to_vec(), by.as_bytes().to_vec());
        Ok(TAKEN_IN_BY.has(self.sandbox, &row))
    }

    pub(crate) fn has_landed_in(&self, id: &Oid, squash: &Oid) -> gitcore::Result<bool> {
        self.spend_row()?;
        let row = (id.as_bytes().to_vec(), squash.as_bytes().to_vec());
        Ok(LANDED_IN.has(self.sandbox, &row))
    }

    pub(crate) fn placed_with(&self, tree: &Oid, under: &AtDepth) -> gitcore::Result<Vec<AtDepth>> {
        let tree = tree.as_bytes().to_vec();
        let first = PLACED_BY_TREE.key(&tree);
        let end = PLACED_BY_TREE.key(&(tree, under.0, under.1.clone()));
        let deepest_first = Range::new(first, Some(end)).reverse().limit(TWINS_AT_ONCE);
        let rows = self.listed(&PLACED_BY_TREE, deepest_first)?.into_iter();
        Ok(rows.map(|(_, depth, id)| (depth, id)).collect())
    }

    fn listed<K: KeyCodec>(&self, index: &Set<K>, rows: Range) -> gitcore::Result<Vec<K>> {
        self.spend_row()?;
        let listed = (index.scan(self.sandbox, rows)).map_err(|_| GitError::Storage)?;
        self.spend_fuel(ROW.saturating_mul(listed.len() as u64))?;
        Ok(listed)
    }

    // From here a later page can take up what is left, so every piece counts as a full one. A node that
    // charges full pieces has charged them for the reads before too, so they count as full now, where the
    // budget holds them so.
    pub(crate) fn a_page_follows(&self) {
        if let Some(budget) = &self.left {
            let left = budget.get();
            budget.set(Left {
                fuel: left.fuel.checked_sub(left.spared).unwrap_or(left.fuel),
                spared: 0,
                a_page_follows: true,
                ..left
            });
        }
    }

    // From here the question reads what no later page takes up and it can answer without: that goes as
    // far as its fuel does, whatever the page read.
    pub(crate) fn the_page_is_read(&self) {
        if let Some(budget) = &self.left {
            budget.set(Left {
                objects: u64::MAX,
                bytes: u64::MAX,
                a_page_follows: false,
                refused: false,
                ..budget.get()
            });
        }
    }

    // What `without_a_page` gives, for a listing of what changed between two trees, which names each
    // entry it reads in the order of the paths.
    pub(crate) fn listing_changes(&self) -> Self {
        Self {
            byte: CHANGES_BYTE,
            ..self.without_a_page()
        }
    }

    // Whether a read was refused for want of budget: what the question answers after it is not the
    // store's word.
    pub(crate) fn is_spent(&self) -> bool {
        self.left.as_ref().is_some_and(|left| left.get().refused)
    }

    // Its place in a pack first: a packed object has no blob of its own, and asking for a blob nobody
    // holds costs a call to the blobs program.
    pub(crate) fn held(&self, id: &Oid) -> gitcore::Result<Option<Held>> {
        if let Some(place) = self.place(id)? {
            return Ok(Some(Held::Packed(place)));
        }
        Ok(self.loose_header(id)?.map(Held::Loose))
    }

    fn loose_header(&self, id: &Oid) -> gitcore::Result<Option<BlobHeader>> {
        self.spend_row()?;
        let header = self.sandbox.blob_stat(blob_id_of(id));
        if header.is_none() {
            self.spend_fuel(UNHELD)?;
        }
        Ok(header)
    }

    fn stored(&self, id: &Oid) -> gitcore::Result<bool> {
        Ok(self.may_go(id)?.is_some())
    }

    // Whether what forge holds as `id`, loose or in a pack, may go, by forge's own rows, and none where it
    // holds nothing. Asked once: a push asks after every name in each folder it writes, and a walk after each
    // commit it then reads. Most of those names landed, so that is asked first.
    fn may_go(&self, id: &Oid) -> gitcore::Result<Option<bool>> {
        if let Some(known) = self.known.borrow().get(id) {
            return Ok(Some(*known));
        }
        self.spend_row()?;
        let landed = OBJECTS.has(self.sandbox, &id.as_bytes().to_vec());
        let stays = landed || self.place(id)?.is_some();
        if !stays {
            self.spend_row()?;
        }
        let may_go = !stays && may_go(self.sandbox, id).map_err(|_| GitError::Storage)?;
        let is_held = stays || may_go;
        if is_held {
            self.known.borrow_mut().insert(*id, may_go);
        }
        Ok(is_held.then_some(may_go))
    }

    // Whether the question has `fuel` left for work it has yet to do, which is then counted.
    pub(crate) fn affords(&self, fuel: u64) -> bool {
        self.spend_fuel(fuel).is_ok()
    }

    pub(crate) fn fuel_left(&self) -> u64 {
        self.left.as_ref().map_or(BUDGET, |left| left.get().fuel)
    }

    // Counts work done on what was read: the question's next read finds less left, or nothing.
    pub(crate) fn worked(&self, fuel: u64) {
        if let Some(budget) = &self.left {
            let left = budget.get();
            budget.set(Left {
                fuel: left.fuel.saturating_sub(fuel),
                ..left
            });
        }
    }

    fn place(&self, id: &Oid) -> gitcore::Result<Option<Place>> {
        self.spend_row()?;
        place_of(self.sandbox, id).map_err(|_| GitError::Storage)
    }

    pub fn header(&self, id: &Oid) -> gitcore::Result<BlobHeader> {
        let held = self.held(id)?.ok_or(GitError::MissingObject(*id))?;
        Ok(held.header())
    }

    pub fn read(&self, id: &Oid, offset: u64, len: u64) -> gitcore::Result<Option<Vec<u8>>> {
        if let Some(Held::Loose(header)) = self.held(id)? {
            let len = len.min(header.len.saturating_sub(offset));
            self.spend_pieces(blob_id_of(id), header.len, offset, len)?;
            return Ok(self.sandbox.blob_read(blob_id_of(id), offset, len));
        }
        let Some(object) = self.get(id)? else {
            return Ok(None);
        };
        let body = object.body;
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(body.len());
        let wanted = usize::try_from(len).unwrap_or(usize::MAX);
        let end = start.saturating_add(wanted).min(body.len());
        Ok(Some(body[start..end].to_vec()))
    }

    // `len` bytes of a pack from `offset`. Its place does not say how long the pack is, so each piece
    // counts as a full one.
    pub(crate) fn in_a_pack(
        &self,
        pack: BlobId,
        offset: u64,
        len: u64,
    ) -> gitcore::Result<Option<Vec<u8>>> {
        self.spend_pieces(pack, u64::MAX, offset, len)?;
        Ok(self.sandbox.blob_read(pack, offset, len))
    }

    // What `id` names by its row, read once, where forge holds `id`: an earlier build lets go of an
    // object and leaves the row.
    pub(crate) fn linked(&self, id: &Oid) -> gitcore::Result<Option<Link>> {
        let known = self.links.borrow().get(id).cloned();
        if known.is_some() {
            return Ok(known);
        }
        self.spend_row()?;
        let row = LINKS
            .get(self.sandbox, &id.as_bytes().to_vec())
            .map_err(|_| GitError::Storage)?;
        let Some(row) = row else {
            return Ok(None);
        };
        if !self.stored(id)? {
            return Ok(None);
        }
        let link = link_of(row);
        self.links.borrow_mut().insert(*id, link.clone());
        Ok(Some(link))
    }

    fn whole(&self, id: &Oid, held: &Held) -> gitcore::Result<Option<Object>> {
        let len = held.len();
        if len > self.max_object_size {
            return Err(GitError::CapReached);
        }
        self.spend_bytes(len)?;
        match held {
            Held::Loose(_) => self.loose(id, len),
            Held::Packed(place) => self.unpacked(id, place).map(Some),
        }
    }

    fn loose(&self, id: &Oid, len: u64) -> gitcore::Result<Option<Object>> {
        let blob = blob_id_of(id);
        self.spend_pieces(blob, len, 0, len)?;
        let Some(blob) = self.sandbox.blob_get(blob) else {
            return Ok(None);
        };
        let kind = Kind::parse(blob.kind.as_bytes())?;
        Ok(Some(Object::new(kind, blob.body)))
    }

    fn unpacked(&self, id: &Oid, place: &Place) -> gitcore::Result<Object> {
        self.spend_fuel(UNPACKED)?;
        let entry_len = place
            .end
            .checked_sub(place.offset)
            .ok_or(GitError::BadPackHeader)?;
        let entry = self
            .in_a_pack(place.pack, place.offset, entry_len)?
            .ok_or(GitError::MissingObject(*id))?;
        let len = usize::try_from(place.len).map_err(|_| GitError::ObjectTooLarge)?;
        let body = match pack::stored(&entry, id.hash(), usize::MAX)? {
            Stored::Whole(_, body) => body,
            Stored::Delta(delta) => {
                let base = place
                    .base
                    .map(|base| oid_of(&base))
                    .ok_or(GitError::BadDelta)?;
                let base_object = self.get(&base)?.ok_or(GitError::MissingBase(base))?;
                pack::apply_delta(&base_object.body, &delta, len)?
            }
        };
        let whole = body.len() == len;
        if !whole {
            return Err(GitError::BadDelta);
        }
        Ok(Object::new(Kind::from(place.kind), body))
    }

    fn spend_object(&self) -> gitcore::Result<()> {
        self.spend(|left| {
            Some(Left {
                objects: left.objects.checked_sub(1)?,
                ..left
            })
        })
    }

    fn spend_bytes(&self, bytes: u64) -> gitcore::Result<()> {
        self.spend(|left| {
            Some(Left {
                bytes: left.bytes.checked_sub(bytes)?,
                ..left.pay(bytes.checked_mul(self.byte)?)?
            })
        })
    }

    fn spend_row(&self) -> gitcore::Result<()> {
        self.spend_fuel(ROW)
    }

    fn spend_fuel(&self, fuel: u64) -> gitcore::Result<()> {
        self.spend(|left| left.pay(fuel))
    }

    fn spend_pieces(
        &self,
        blob: BlobId,
        blob_len: u64,
        offset: u64,
        len: u64,
    ) -> gitcore::Result<()> {
        let first = offset / PIECE_BYTES;
        let last = offset.saturating_add(len.saturating_sub(1)) / PIECE_BYTES;
        self.spend(|left| {
            let again = left.last == Some((blob, first));
            let from = first + u64::from(again);
            let pieces = last + 1 - from;
            let full = pieces.checked_mul(PIECE_BYTES)?;
            let bytes = match self.by_bytes && !left.a_page_follows {
                true => full.min(blob_len.saturating_sub(from * PIECE_BYTES)),
                false => full,
            };
            let price = decoded(pieces, bytes);
            let spared = decoded(pieces, full) - price;
            let price = price.checked_add(ROW)?;
            Some(Left {
                last: Some((blob, last)),
                spared: left.spared.saturating_add(spared),
                ..left.pay(price)?
            })
        })
    }

    fn spend(&self, of: impl FnOnce(Left) -> Option<Left>) -> gitcore::Result<()> {
        let Some(budget) = &self.left else {
            return Ok(());
        };
        let left = budget.get();
        let after = of(left);
        budget.set(after.unwrap_or(Left {
            refused: true,
            ..left
        }));
        after.map(|_| ()).ok_or(GitError::CapReached)
    }
}

impl Objects for ObjectStore<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        let Some(held) = self.held(id)? else {
            return Ok(None);
        };
        self.spend_object()?;
        self.whole(id, &held)
    }

    // An object stored before `OBJECTS` was kept may stand by its blob alone.
    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        let linked = self.links.borrow().contains_key(id);
        Ok(linked || self.stored(id)? || self.loose_header(id)?.is_some())
    }

    fn link(&self, id: &Oid) -> gitcore::Result<Option<Link>> {
        let is_counted = self.asked.borrow().contains(id);
        if !is_counted {
            self.spend_object()?;
            self.asked.borrow_mut().insert(*id);
        }
        if let Some(link) = self.linked(id)? {
            return Ok(Some(link));
        }
        let Some(held) = self.held(id)? else {
            return Ok(None);
        };
        let link = match held.kind()? {
            Kind::Tree => Link::Tree,
            Kind::Blob => Link::Blob,
            Kind::Commit | Kind::Tag => {
                let object = (self.whole(id, &held)?).ok_or(GitError::MissingObject(*id))?;
                Link::of(&object, id.hash())?
            }
        };
        self.links.borrow_mut().insert(*id, link.clone());
        Ok(Some(link))
    }
}

fn link_of(row: HeldLink) -> Link {
    match row {
        HeldLink::Commit {
            tree,
            parents,
            time,
        } => Link::Commit(CommitLink {
            tree: oid_of(&tree),
            parents: parents.iter().map(oid_of).collect(),
            time,
        }),
        HeldLink::Tag(object) => Link::Tag(oid_of(&object)),
    }
}

// The row a commit or a tag leaves. A malformed one leaves none, and is refused where it is read.
pub(crate) fn row_of(object: &Object, hash: Hash) -> Option<HeldLink> {
    let leaf = matches!(object.kind, Kind::Tree | Kind::Blob);
    if leaf {
        return None;
    }
    match Link::of(object, hash).ok()? {
        Link::Commit(commit) => Some(HeldLink::Commit {
            tree: blob_id_of(&commit.tree),
            parents: commit.parents.iter().map(blob_id_of).collect(),
            time: commit.time,
        }),
        Link::Tag(object) => Some(HeldLink::Tag(blob_id_of(&object))),
        Link::Tree | Link::Blob => None,
    }
}

pub(crate) fn names_of(object: &Object, hash: Hash) -> gitcore::Result<Vec<Oid>> {
    if let Kind::Tree = object.kind {
        let tree = Tree::parse(&object.body, hash)?;
        return Ok(tree.entries.into_iter().map(|entry| entry.id).collect());
    }
    Ok(match Link::of(object, hash)? {
        Link::Commit(commit) => std::iter::once(commit.tree).chain(commit.parents).collect(),
        Link::Tag(object) => vec![object],
        Link::Tree | Link::Blob => Vec::new(),
    })
}

// A gitlink stands for a commit of another repository. A malformed object names none, now and as it goes.
pub(crate) fn names_once(object: &Object, hash: Hash) -> BTreeSet<Oid> {
    let Kind::Tree = object.kind else {
        return names_of(object, hash)
            .unwrap_or_default()
            .into_iter()
            .collect();
    };
    let entries = Tree::parse(&object.body, hash).map(|tree| tree.entries);
    let held =
        (entries.unwrap_or_default().into_iter()).filter(|entry| entry.mode != Mode::Gitlink);
    held.map(|entry| entry.id).collect()
}

pub(crate) fn stored(ctx: &QueryCtx, id: &Oid) -> Result<bool, Error> {
    Ok(stays(ctx, id)? || may_go(ctx, id)?)
}

/// The object store a push, a stage or a receive writes into. Objects wait
/// here until the pack, or what one run takes of it, is admitted
/// ([`ObjectWriter::flush`]), so a pack that does not unpack, and an op that
/// is refused, store nothing.
// ponytail: holds a pack's objects in memory until admitted; the pack is
// in memory already and `Bounds.max_objects`/`max_object_size` cap both.
pub struct ObjectWriter<'a> {
    sandbox: &'a ExecCtx,
    store: ObjectStore<'a>,
    hash: Hash,
    pending: BTreeMap<Oid, Object>,
    unlisted: RefCell<BTreeSet<Oid>>,
    also_named: BTreeMap<Oid, Oid>,
}

impl<'a> ObjectWriter<'a> {
    pub fn new(sandbox: &'a ExecCtx, hash: Hash) -> Self {
        ObjectWriter {
            sandbox,
            store: ObjectStore::new(sandbox),
            hash,
            pending: BTreeMap::new(),
            unlisted: RefCell::default(),
            also_named: BTreeMap::new(),
        }
    }

    pub(crate) fn receiving(sandbox: &'a ExecCtx, hash: Hash) -> Self {
        ObjectWriter {
            store: ObjectStore::receiving(sandbox),
            ..Self::new(sandbox, hash)
        }
    }

    /// Keeps the objects forge made itself, whose names no pack's reader looked up. Asked once all are
    /// kept, so none is asked for as another's name and then again as it is kept.
    pub(crate) fn make(
        &mut self,
        made: impl IntoIterator<Item = (Oid, Object)>,
    ) -> gitcore::Result<()> {
        let mut names = BTreeSet::new();
        for (id, object) in made {
            names.extend(names_of(&object, self.hash)?);
            self.keep(id, object)?;
        }
        for named in &names {
            self.has(named)?;
        }
        Ok(())
    }

    fn holds(&self, id: &Oid) -> gitcore::Result<bool> {
        if self.store.stored(id)? {
            return Ok(true);
        }
        let Some(header) = self.store.loose_header(id)? else {
            return Ok(false);
        };
        let is_first = self.unlisted.borrow_mut().insert(*id);
        if is_first {
            self.store.spend_fuel(LISTED_LATE + named_late(&header))?;
        }
        Ok(true)
    }

    /// `id` names `named` too, as a rebase names the head it took up.
    pub(crate) fn also_names(&mut self, id: Oid, named: Oid) {
        self.also_named.insert(id, named);
    }

    pub(crate) fn read_a_pack(&self, id: BlobId, pack: &[u8]) -> gitcore::Result<()> {
        let len = pack.len() as u64;
        self.store.spend_pieces(id, len, 0, len)?;
        self.store.spend_fuel(len * PACK_BYTE_READ)
    }

    pub(crate) fn move_a_ref(&self) -> gitcore::Result<()> {
        self.store.spend_fuel(REF_MOVED)
    }

    pub(crate) fn got_on(&self) {
        if let Some(budget) = &self.store.left {
            budget.set(Left {
                may_overdraw: false,
                ..budget.get()
            });
        }
    }

    pub(crate) fn flush(mut self, upload: Option<&Upload>, goes_on: bool) -> Result<(), Error> {
        crate::file_limit::admit(self.sandbox, self.hash, &self.pending)?;
        let unlisted = self.unlisted.into_inner();
        crate::counts::listed(self.sandbox, &unlisted)?;
        let known = self.store.known.borrow();
        let stager = match upload {
            Some(upload) => upload.staged_by(self.sandbox)?,
            None => None,
        };
        let mut brought = Brought::new();
        let mut held_already = Brought::new();
        let mut beneath_what_stays = BTreeSet::new();
        for (id, object) in std::mem::take(&mut self.pending) {
            let mut names = names_once(&object, self.hash);
            names.extend(self.also_named.get(&id));
            names.retain(|named| known.get(named) != Some(&false));
            if known.get(&id) == Some(&false) {
                beneath_what_stays.extend(names.iter().copied());
            }
            if known.contains_key(&id) || unlisted.contains(&id) {
                held_already.insert(id, names);
                continue;
            }
            kept(self.sandbox, self.hash, id, object)?;
            brought.insert(id, names);
        }
        let alone = crate::counts::brought(self.sandbox, &brought, &held_already, stager)?;
        // What it still lacks, as the parent of a shallow commit, is counted already.
        beneath_what_stays.retain(|named| brought.contains_key(named) || known.contains_key(named));
        crate::counts::stay(self.sandbox, &beneath_what_stays)?;
        let Some(upload) = upload.filter(|_| goes_on) else {
            return crate::counts::unnamed(self.sandbox, alone);
        };
        let named: BTreeSet<&Oid> = (brought.values().chain(held_already.values()))
            .flatten()
            .collect();
        let held_already = held_already.keys().filter(|id| !named.contains(id));
        upload.stages(self.sandbox, &alone, held_already)
    }
}

fn kept(ctx: &ExecCtx, hash: Hash, id: Oid, object: Object) -> Result<(), Error> {
    let row = row_of(&object, hash);
    let put = ctx.blob_put(hash_kind_of(hash), object.kind.as_str(), object.body)?;
    if put != blob_id_of(&id) {
        return Err(misnamed(&id, &put));
    }
    if let Some(row) = row {
        LINKS.put(ctx, &id.as_bytes().to_vec(), &row);
    }
    Ok(())
}

impl Objects for ObjectWriter<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        if let Some(object) = self.pending.get(id) {
            return Ok(Some(object.clone()));
        }
        self.store.get(id)
    }

    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        let pending = self.pending.contains_key(id);
        Ok(pending || self.holds(id)?)
    }

    fn link(&self, id: &Oid) -> gitcore::Result<Option<Link>> {
        match self.pending.get(id) {
            Some(object) => Link::of(object, id.hash()).map(Some),
            None => self.store.link(id),
        }
    }
}

impl WriteObjects for ObjectWriter<'_> {
    // Its blob is asked for too: beneath an object stored before `OBJECTS` was kept, nothing was counted.
    fn keep(&mut self, id: Oid, object: Object) -> gitcore::Result<()> {
        self.holds(&id)?;
        let more = match object.kind {
            Kind::Commit | Kind::Tag => ROW_WRITTEN,
            Kind::Tree => TREE_BYTE_MORE * object.body.len() as u64,
            Kind::Blob => 0,
        };
        let price = OBJECT_STORED + more;
        self.store.spend_fuel(price)?;
        self.pending.insert(id, object);
        self.got_on();
        Ok(())
    }

    fn may_inflate(&mut self, bytes: usize) -> gitcore::Result<()> {
        self.store
            .spend_fuel(BYTE_INFLATED.saturating_mul(bytes as u64))
    }

    fn may_make(&mut self, bytes: usize) -> gitcore::Result<()> {
        self.store
            .spend_fuel(BYTE_MADE.saturating_mul(bytes as u64))
    }
}

fn misnamed(named: &Oid, stored: &BlobId) -> Error {
    Error::new(
        code::PROTOCOL,
        format!("the pack names an object {named}, but the node stored its bytes as {stored:?}"),
    )
}

#[cfg(test)]
mod tests;
