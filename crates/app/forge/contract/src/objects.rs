//! How forge names a git object among the network's blobs, and a repository's hash.
use ::program::{BlobId, HashKind};
use gitcore::Oid;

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
