//! A working value of each `mls` op and query, as `#[tool_op]` and `#[tool_query]` name them: what a
//! client is written against, since no agent sends the ops.
use crate::{Carried, NextKey, Op, PageRequest, Query, Under};

const DEVICE: [u8; 32] = [7; 32];

fn first_page() -> PageRequest {
    PageRequest::first(20)
}

fn next_key(version: u32, before: Option<Vec<u8>>) -> NextKey {
    NextKey {
        version,
        scheme: "hpke-x-wing-06".into(),
        public: vec![0; 1216],
        sealed: vec![0; 72],
        before,
    }
}

pub(crate) fn offer() -> Op {
    Op::Offer {
        last_resort: b"an MLS KeyPackage".to_vec(),
        key_packages: vec![b"another".to_vec()],
    }
}

pub(crate) fn found() -> Op {
    Op::Found {
        generation: 0,
        key: next_key(1, None),
    }
}

pub(crate) fn commit() -> Op {
    Op::Commit {
        commit: b"an MLS commit".to_vec(),
        welcome: None,
        key: Carried::Next(next_key(6, Some(vec![0; 72]))),
    }
}

pub(crate) fn seal() -> Op {
    Op::Seal {
        version: 4,
        under: Under::Version(5),
        sealed: vec![0; 72],
    }
}

pub(crate) fn seal_to_words() -> Op {
    Op::SealToWords {
        words: DEVICE.to_vec(),
        version: 5,
        sealed: vec![0; 1200],
    }
}

pub(crate) fn keys() -> Query {
    Query::Keys {
        accounts: vec![15, 18],
    }
}

pub(crate) fn stand() -> Query {
    Query::Stand {
        keys: vec![(15, 4), (18, 1)],
    }
}

pub(crate) fn group() -> Query {
    Query::Group { account: 15 }
}

pub(crate) fn commits() -> Query {
    Query::Commits {
        account: 15,
        generation: 0,
        from: 0,
        limit: 20,
    }
}

pub(crate) fn welcome() -> Query {
    Query::Welcome {
        account: 15,
        generation: 0,
        epoch: 0,
    }
}

pub(crate) fn packages() -> Query {
    Query::Packages {
        devices: vec![DEVICE.to_vec()],
    }
}

pub(crate) fn at_epoch() -> Query {
    Query::AtEpoch {
        account: 15,
        generation: 0,
        epoch: 1,
    }
}

pub(crate) fn versions() -> Query {
    Query::Versions {
        account: 15,
        page: first_page(),
    }
}

pub(crate) fn words() -> Query {
    Query::Words {
        words: DEVICE.to_vec(),
        account: 15,
        page: first_page(),
    }
}

pub(crate) fn words_to_seal() -> Query {
    Query::WordsToSeal {
        account: 15,
        device: DEVICE.to_vec(),
        page: first_page(),
    }
}
