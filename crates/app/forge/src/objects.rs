//! `gitcore::Objects` over the store: an object is read from its entry in a pack Forge holds
//! (`state::PLACES`), or else from the blob whose id is its oid.

use std::cell::Cell;
use std::collections::BTreeMap;

use ::program::{BlobHeader, BlobId, Error, HashKind};
use ::program::{ExecCtx, QueryCtx, code, not_found};
use gitcore::pack::{self, Stored};
use gitcore::{Error as GitError, Hash, Kind, Object, Objects, Oid, WriteObjects};

use crate::state::{Place, place_of};

pub(crate) fn object_not_held(oid: impl std::fmt::Display) -> Error {
    not_found(format!("object {oid} is not held by this node"))
}

pub struct ObjectStore<'a> {
    sandbox: &'a QueryCtx,
    budget: Option<Cell<(u64, u64)>>,
    max_object_size: u64,
}

impl<'a> ObjectStore<'a> {
    pub fn new(sandbox: &'a QueryCtx) -> ObjectStore<'a> {
        ObjectStore {
            sandbox,
            budget: None,
            max_object_size: u64::MAX,
        }
    }

    pub fn querying(sandbox: &'a QueryCtx, bounds: &crate::Bounds, reads: u64) -> Self {
        Self {
            budget: Some(Cell::new((reads, bounds.diff_bytes))),
            max_object_size: bounds.max_object_size,
            ..Self::new(sandbox)
        }
    }

    pub fn header(&self, id: &Oid) -> gitcore::Result<BlobHeader> {
        header(self.sandbox, id)?.ok_or(GitError::MissingObject(*id))
    }

    pub fn read(&self, id: &Oid, offset: u64, len: u64) -> gitcore::Result<Option<Vec<u8>>> {
        let packed = placed(self.sandbox, id)?.is_some();
        if !packed {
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
}

impl Objects for ObjectStore<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        if let Some(budget) = &self.budget {
            let Some(header) = header(self.sandbox, id)? else {
                return Ok(None);
            };
            let (reads, bytes) = budget.get();
            if reads == 0 || header.len > bytes || header.len > self.max_object_size {
                return Err(GitError::CapReached);
            }
            budget.set((reads - 1, bytes - header.len));
        }
        match placed(self.sandbox, id)? {
            Some(place) => unpacked(self.sandbox, id, &place, |base| self.get(base)).map(Some),
            None => loose(self.sandbox, id),
        }
    }

    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        held(self.sandbox, id)
    }
}

fn placed(sandbox: &QueryCtx, id: &Oid) -> gitcore::Result<Option<Place>> {
    place_of(sandbox, id).map_err(|_| GitError::Storage)
}

fn header(sandbox: &QueryCtx, id: &Oid) -> gitcore::Result<Option<BlobHeader>> {
    let Some(place) = placed(sandbox, id)? else {
        return Ok(sandbox.blob_stat(blob_id_of(id)));
    };
    Ok(Some(BlobHeader {
        kind: Kind::from(place.kind).as_str().to_owned(),
        len: place.len,
    }))
}

fn held(sandbox: &QueryCtx, id: &Oid) -> gitcore::Result<bool> {
    let packed = placed(sandbox, id)?.is_some();
    Ok(packed || sandbox.blob_stat(blob_id_of(id)).is_some())
}

fn get(sandbox: &QueryCtx, id: &Oid) -> gitcore::Result<Option<Object>> {
    match placed(sandbox, id)? {
        Some(place) => unpacked(sandbox, id, &place, |base| get(sandbox, base)).map(Some),
        None => loose(sandbox, id),
    }
}

fn loose(sandbox: &QueryCtx, id: &Oid) -> gitcore::Result<Option<Object>> {
    let Some(blob) = sandbox.blob_get(blob_id_of(id)) else {
        return Ok(None);
    };
    let kind = Kind::parse(blob.kind.as_bytes())?;
    Ok(Some(Object::new(kind, blob.body)))
}

fn unpacked(
    sandbox: &QueryCtx,
    id: &Oid,
    place: &Place,
    mut base_of: impl FnMut(&Oid) -> gitcore::Result<Option<Object>>,
) -> gitcore::Result<Object> {
    let entry_len = place
        .end
        .checked_sub(place.offset)
        .ok_or(GitError::BadPackHeader)?;
    let entry = sandbox
        .blob_read(place.pack, place.offset, entry_len)
        .ok_or(GitError::MissingObject(*id))?;
    let len = usize::try_from(place.len).map_err(|_| GitError::ObjectTooLarge)?;
    let body = match pack::stored(&entry, id.hash(), usize::MAX)? {
        Stored::Whole(_, body) => body,
        Stored::Delta(delta) => {
            let base = place
                .base
                .map(|base| oid_of(&base))
                .ok_or(GitError::BadDelta)?;
            let base_object = base_of(&base)?.ok_or(GitError::MissingBase(base))?;
            pack::apply_delta(&base_object.body, &delta, len)?
        }
    };
    let whole = body.len() == len;
    if !whole {
        return Err(GitError::BadDelta);
    }
    Ok(Object::new(Kind::from(place.kind), body))
}

/// The object store a push or a stage writes into. Objects wait here until
/// the whole pack is admitted ([`ObjectWriter::flush`]), so a pack that
/// does not unpack, and an op that is refused, store nothing.
// ponytail: holds a pack's objects in memory until admitted; the pack is
// in memory already and `Bounds.max_objects`/`max_object_size` cap both.
pub struct ObjectWriter<'a> {
    sandbox: &'a ExecCtx,
    hash: Hash,
    pending: BTreeMap<Oid, Object>,
}

impl<'a> ObjectWriter<'a> {
    pub fn new(sandbox: &'a ExecCtx, hash: Hash) -> Self {
        ObjectWriter {
            sandbox,
            hash,
            pending: BTreeMap::new(),
        }
    }

    /// Stores every object the admitted pack brought.
    pub fn flush(self) -> Result<Vec<Oid>, Error> {
        let admitted: Vec<Oid> = self.pending.keys().copied().collect();
        for (id, object) in self.pending {
            let stored = self.sandbox.blob_put(
                hash_kind_of(self.hash),
                object.kind.as_str(),
                object.body,
            )?;
            let named = blob_id_of(&id);
            if stored != named {
                return Err(misnamed(&id, &stored));
            }
            crate::state::OBJECTS.insert(self.sandbox, &id.as_bytes().to_vec());
        }
        crate::collect::reached(self.sandbox, &admitted)?;
        Ok(admitted)
    }
}

impl Objects for ObjectWriter<'_> {
    fn get(&self, id: &Oid) -> gitcore::Result<Option<Object>> {
        if let Some(object) = self.pending.get(id) {
            return Ok(Some(object.clone()));
        }
        get(self.sandbox, id)
    }

    fn has(&self, id: &Oid) -> gitcore::Result<bool> {
        let pending = self.pending.contains_key(id);
        Ok(pending || held(self.sandbox, id)?)
    }
}

impl WriteObjects for ObjectWriter<'_> {
    fn keep(&mut self, id: Oid, object: Object) -> gitcore::Result<()> {
        self.pending.insert(id, object);
        Ok(())
    }
}

fn misnamed(named: &Oid, stored: &BlobId) -> Error {
    Error::new(
        code::PROTOCOL,
        format!("the pack names an object {named}, but the node stored its bytes as {stored:?}"),
    )
}

pub fn hash_of(kind: HashKind) -> gitcore::Hash {
    match kind {
        HashKind::Sha1 => gitcore::Hash::Sha1,
        HashKind::Sha256 => gitcore::Hash::Sha256,
    }
}

pub fn hash_kind_of(hash: gitcore::Hash) -> HashKind {
    match hash {
        gitcore::Hash::Sha1 => HashKind::Sha1,
        gitcore::Hash::Sha256 => HashKind::Sha256,
    }
}

pub fn blob_id_of(oid: &Oid) -> BlobId {
    match oid {
        Oid::Sha1(digest) => BlobId::Sha1(*digest),
        Oid::Sha256(digest) => BlobId::Sha256(*digest),
    }
}

pub fn oid_of(id: &BlobId) -> Oid {
    match id {
        BlobId::Sha1(digest) => Oid::Sha1(*digest),
        BlobId::Sha256(digest) => Oid::Sha256(*digest),
    }
}

#[cfg(test)]
mod tests;
