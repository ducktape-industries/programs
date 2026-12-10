//! A working value of each files op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use std::collections::BTreeMap;

use crate::{BlobId, Change, Content, Fold, Layout, Op, PageRequest, Query};

fn id() -> BlobId {
    BlobId::Sha256([0; 32])
}

fn every() -> PageRequest {
    PageRequest {
        after: None,
        limit: None,
    }
}

const README: &str = "/docs/README.md";

pub(crate) fn commit() -> Op {
    let put = Change::Put {
        path: "/home/ada/notes.md".into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: 5,
            chunks: vec![id()],
        },
    };
    Op::Commit {
        base: None,
        message: "notes".into(),
        changes: vec![put],
    }
}

pub(crate) fn pin() -> Op {
    Op::Pin {
        name: "release-1".into(),
        snapshot: id(),
    }
}

pub(crate) fn unpin() -> Op {
    Op::Unpin {
        name: "release-1".into(),
    }
}

pub(crate) fn watch() -> Op {
    Op::Watch { deliver: vec![0] }
}

pub(crate) fn head() -> Query {
    Query::Head
}

pub(crate) fn snapshot() -> Query {
    Query::Snapshot { id: id() }
}

pub(crate) fn history() -> Query {
    Query::History {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn stat() -> Query {
    Query::Stat {
        path: README.into(),
        at: None,
    }
}

pub(crate) fn list() -> Query {
    Query::List {
        path: "/docs".into(),
        at: None,
        page: every(),
    }
}

pub(crate) fn read() -> Query {
    Query::Read {
        path: README.into(),
        at: None,
        offset: 0,
        len: 65536,
    }
}

pub(crate) fn find() -> Query {
    Query::Find {
        prefix: "/docs/".into(),
        at: None,
        page: every(),
    }
}

pub(crate) fn grep() -> Query {
    Query::Grep {
        pattern: "release".into(),
        prefix: "/docs/".into(),
        at: None,
        page: every(),
    }
}

pub(crate) fn grep_any() -> Query {
    Query::GrepAny {
        patterns: vec!["release".into(), "Deploy".into()],
        fold: Fold::Ascii,
        prefix: "/docs/".into(),
        at: None,
        page: every(),
    }
}

pub(crate) fn grep_files() -> Query {
    Query::GrepFiles {
        patterns: vec!["release".into(), "Deploy".into()],
        fold: Fold::Ascii,
        prefix: "/docs/".into(),
        at: None,
        count: true,
        page: every(),
    }
}

pub(crate) fn diff() -> Query {
    Query::Diff {
        from: id(),
        to: id(),
        prefix: "/docs/".into(),
    }
}

pub(crate) fn pins() -> Query {
    Query::Pins { page: every() }
}

pub(crate) fn lost() -> Query {
    Query::Lost { page: every() }
}

pub(crate) fn one_pin() -> Query {
    Query::Pin {
        name: "release-1".into(),
    }
}

pub(crate) fn guard() -> Op {
    Op::Guard {
        path: "/home/ada/notes".into(),
    }
}

pub(crate) fn unguard() -> Op {
    Op::Unguard {
        path: "/home/ada/notes".into(),
    }
}

pub(crate) fn adopt() -> Op {
    Op::AdoptOwners {
        kind: "files.path".into(),
        after: None,
        limit: 100,
    }
}

pub(crate) fn vacate() -> Op {
    Op::Vacate {
        paths: vec!["/home/ada/notes".into()],
    }
}

pub(crate) fn guarded() -> Query {
    Query::Guarded {
        path: "/home/ada/notes/today.md".into(),
    }
}

pub(crate) fn owner() -> Query {
    Query::Owner {
        path: "/home/ada/notes".into(),
    }
}

pub(crate) fn hold_head() -> Op {
    Op::HoldHead { after: None }
}

pub(crate) fn index_extensions() -> Op {
    Op::IndexExtensions { limit: 200 }
}

pub(crate) fn find_by_extension() -> Query {
    Query::FindByExtension {
        extension: "grida".into(),
        page: every(),
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some("harness".into()),
        last: None,
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["docs".into(), "README.md".into()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec!["shared".into(), "design".into(), "chat.html".into()],
        lines: 3,
    }
}

const FOLDER: &str = "/home/ada/company";
const NAME_ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

pub(crate) fn seal_folder() -> Op {
    Op::SealFolder {
        path: FOLDER.into(),
        read: 7,
        recover: 8,
        audit: 9,
        layout: Layout::Company,
    }
}

pub(crate) fn publish_key_packages() -> Op {
    Op::PublishKeyPackages {
        key_packages: vec![vec![0; 4]],
        last_resort: None,
    }
}

pub(crate) fn commit_folder() -> Op {
    Op::CommitFolder {
        path: FOLDER.into(),
        commit: vec![0; 4],
        welcome: Some(vec![0; 4]),
        chain: vec![0; 4],
    }
}

pub(crate) fn sweep() -> Op {
    Op::Sweep { limit: 20 }
}

pub(crate) fn rejoin() -> Op {
    Op::Rejoin {
        path: FOLDER.into(),
    }
}

pub(crate) fn sealed_commit() -> Op {
    let meta = BTreeMap::from([
        (crate::sealed::EPOCH.to_owned(), "3".to_owned()),
        (crate::sealed::WRAP.to_owned(), "00".to_owned()),
    ]);
    let put = Change::Put {
        path: format!("{FOLDER}/{NAME_ID}"),
        exec: false,
        meta,
        content: Content::Chunks {
            size: 5,
            chunks: vec![id()],
        },
    };
    Op::SealedCommit {
        folder: FOLDER.into(),
        epoch: 3,
        base: None,
        message: "sealed".into(),
        changes: vec![put],
    }
}

pub(crate) fn sealed() -> Query {
    Query::Sealed {
        path: FOLDER.into(),
    }
}

pub(crate) fn folder_commits() -> Query {
    Query::FolderCommits {
        path: FOLDER.into(),
        from: 0,
        limit: 20,
    }
}

pub(crate) fn folder_welcome() -> Query {
    Query::FolderWelcome {
        path: FOLDER.into(),
        epoch: 0,
    }
}

pub(crate) fn key_packages() -> Query {
    Query::KeyPackages {
        devices: vec![vec![0; 32]],
    }
}

pub(crate) fn swept() -> Query {
    Query::Swept
}

pub(crate) fn chain() -> Query {
    Query::Chain {
        path: FOLDER.into(),
        from: 1,
        limit: 20,
    }
}

pub(crate) fn readers() -> Query {
    Query::Readers {
        path: FOLDER.into(),
        after: None,
        limit: 20,
    }
}
