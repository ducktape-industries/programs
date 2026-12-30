//! A working value of each op and query, as its description shows it.
use abi::BlobId;
use abi::stowed::Unstowed;

use crate::storage::{Label, Page};
use crate::{Entry, Op, Query};

const LABEL: Label = [0; 32];

fn blob() -> BlobId {
    BlobId::Sha256([0x5a; 32])
}

pub fn put() -> Op {
    Op::Put {
        blobs: vec![Entry {
            id: blob(),
            len: 1024,
            kind: "chunk".into(),
        }],
    }
}

pub fn receipt() -> Op {
    Op::Receipt { bundle: 0 }
}

pub fn taken() -> Op {
    Op::Taken {
        blobs: vec![blob()],
    }
}

pub fn release() -> Op {
    Op::Release {
        from: 12,
        to: 13,
        kind: "output".into(),
    }
}

pub fn stow() -> Op {
    Op::Stow {
        page: Page {
            after: None,
            last: None,
            kinds: 1,
            blobs: vec![Unstowed {
                id: blob(),
                kind: "chunk".into(),
                len: 1024,
            }],
        },
    }
}

pub fn stand() -> Op {
    Op::Stand {
        label: LABEL,
        stopped: Some("the disk is not mounted".into()),
    }
}

pub fn offer() -> Op {
    Op::Offer {
        title: Some("Folder".into()),
    }
}

pub fn held() -> Query {
    Query::Held { blob: blob() }
}

pub fn bundle() -> Query {
    Query::Bundle { n: 12 }
}

pub fn storages() -> Query {
    Query::Storages
}

pub fn stowed() -> Query {
    Query::Stowed {
        blobs: vec![blob()],
    }
}
