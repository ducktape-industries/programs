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

const README: &str = "/shared/launch/README.md";

pub fn commit() -> Op {
    let put = Change::Put {
        path: "/shared/launch/notes.md".into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: 5,
            chunks: vec![id()],
        },
    };
    Op::Commit {
        base: None,
        message: "Notes of the first launch meeting".into(),
        changes: vec![put],
    }
}

pub fn homes() -> Query {
    Query::Homes { accounts: vec![21] }
}

pub fn head() -> Query {
    Query::Head
}

pub fn snapshot() -> Query {
    Query::Snapshot { id: id() }
}

pub fn commits() -> Query {
    Query::Commits {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub fn history() -> Query {
    Query::History {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub fn stat() -> Query {
    Query::Stat {
        path: README.into(),
        at: None,
    }
}

pub fn list() -> Query {
    Query::List {
        path: "/shared/launch".into(),
        at: None,
        page: every(),
    }
}

pub fn read() -> Query {
    Query::Read {
        path: README.into(),
        at: None,
        offset: 0,
        len: 65536,
    }
}

pub fn find() -> Query {
    Query::Find {
        prefix: "/shared/launch/".into(),
        at: None,
        page: every(),
    }
}

pub fn grep() -> Query {
    Query::Grep {
        pattern: "roadmap".into(),
        prefix: "/shared/launch/".into(),
        at: None,
        page: every(),
    }
}

pub fn grep_any() -> Query {
    Query::GrepAny {
        patterns: vec!["roadmap".into(), "Deploy".into()],
        fold: Fold::Ascii,
        prefix: "/shared/launch/".into(),
        at: None,
        page: every(),
    }
}

pub fn grep_files() -> Query {
    Query::GrepFiles {
        patterns: vec!["roadmap".into(), "Deploy".into()],
        fold: Fold::Ascii,
        prefix: "/shared/launch/".into(),
        at: None,
        count: true,
        page: every(),
    }
}

pub fn diff() -> Query {
    Query::Diff {
        from: id(),
        to: id(),
        prefix: "/shared/launch/".into(),
    }
}

pub fn changes() -> Query {
    Query::Changes {
        from: id(),
        to: id(),
        prefix: "/shared/launch/".into(),
        page: every(),
    }
}

pub fn guard() -> Op {
    Op::Guard {
        path: "/home/ada/notes".into(),
    }
}

pub fn unguard() -> Op {
    Op::Unguard {
        path: "/home/ada/notes".into(),
    }
}

pub fn vacate() -> Op {
    Op::Vacate {
        paths: vec!["/home/ada/notes".into()],
    }
}

pub fn guarded() -> Query {
    Query::Guarded {
        path: "/home/ada/notes/today.md".into(),
    }
}

pub fn guard_key() -> Query {
    Query::GuardKey {
        path: "/home/ada/notes/today.md".into(),
    }
}

pub fn guarded_beneath() -> Query {
    Query::GuardedBeneath {
        path: "/home/ada/notes".into(),
        page: every(),
    }
}

pub fn owner() -> Query {
    Query::Owner {
        path: "/home/ada/notes".into(),
    }
}

pub(crate) fn find_by_extension() -> Query {
    Query::FindByExtension {
        extension: "grida".into(),
        page: every(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["shared".into(), "launch".into(), "README.md".into()]],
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

pub fn seal_folder() -> Op {
    Op::SealFolder {
        path: FOLDER.into(),
        read: 7,
        recover: 8,
        audit: 9,
        layout: Layout::Company,
    }
}

pub fn publish_key_packages() -> Op {
    Op::PublishKeyPackages {
        key_packages: vec![vec![0; 4]],
        last_resort: None,
    }
}

pub fn commit_folder() -> Op {
    Op::CommitFolder {
        path: FOLDER.into(),
        commit: vec![0; 4],
        welcome: Some(vec![0; 4]),
        chain: vec![0; 4],
    }
}

pub fn sweep_removed() -> Op {
    Op::SweepRemoved
}

pub fn rejoin() -> Op {
    Op::Rejoin {
        path: FOLDER.into(),
    }
}

pub fn sealed_commit() -> Op {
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

pub fn sealed() -> Query {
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

pub fn key_packages() -> Query {
    Query::KeyPackages {
        devices: vec![vec![0; 32]],
    }
}

pub fn chain() -> Query {
    Query::Chain {
        path: FOLDER.into(),
        from: 1,
        limit: 20,
    }
}

pub fn readers() -> Query {
    Query::Readers {
        path: FOLDER.into(),
        after: None,
        limit: 20,
    }
}

const PRIVATE: &str = "/home/ada/private";

pub fn seal_personal() -> Op {
    Op::SealPersonal {
        path: PRIVATE.into(),
        key: crate::delivery::FolderKey {
            verifier: Vec::new(),
            proof: Vec::new(),
        },
    }
}

pub fn seal_program_personal() -> Op {
    Op::SealProgramPersonal {
        path: PRIVATE.into(),
        program: "ducktape-industries/sidebar".into(),
        key: crate::delivery::FolderKey {
            verifier: Vec::new(),
            proof: Vec::new(),
        },
    }
}

pub fn request_folder_key() -> Op {
    Op::RequestFolderKey {
        path: PRIVATE.into(),
        epoch: 0,
        recipient: crate::delivery::Recipient {
            kind: crate::delivery::Kem::MlKem768.name().into(),
            public_key: Vec::new(),
        },
    }
}

pub fn deliver_folder_keys() -> Op {
    Op::DeliverFolderKeys {
        path: PRIVATE.into(),
        epoch: 0,
        answers: Vec::new(),
    }
}

pub fn rotate_folder_key() -> Op {
    Op::RotateFolderKey {
        path: PRIVATE.into(),
        change: crate::delivery::Rotation {
            verifier: Vec::new(),
            chain: Vec::new(),
            proof: Vec::new(),
            next_proof: Vec::new(),
        },
    }
}

pub fn personal_folder() -> Query {
    Query::PersonalFolder {
        path: PRIVATE.into(),
    }
}

pub fn personal_of() -> Query {
    Query::PersonalOf { account: 1 }
}

pub fn last_change() -> Query {
    Query::LastChange {
        path: README.into(),
    }
}

pub fn last_changes() -> Query {
    Query::LastChanges {
        paths: vec![README.into(), "/shared/launch".into()],
    }
}

pub fn changed_since() -> Query {
    Query::ChangedSince {
        path: README.into(),
        snapshot: id(),
    }
}

pub fn program_personal_of() -> Query {
    Query::ProgramPersonalOf {
        account: 1,
        program: "ducktape-industries/sidebar".into(),
    }
}

pub fn folder_request() -> Query {
    Query::FolderRequest {
        path: PRIVATE.into(),
        epoch: 0,
        signer: Vec::new(),
    }
}

pub fn folder_requests() -> Query {
    Query::FolderRequests {
        path: PRIVATE.into(),
        epoch: 0,
        page: every(),
    }
}

pub fn folder_grant() -> Query {
    Query::FolderGrant {
        path: PRIVATE.into(),
        epoch: 0,
        signer: Vec::new(),
    }
}

pub fn open_lanes() -> Op {
    Op::OpenLanes
}

pub fn publish_personal() -> Op {
    Op::PublishPersonal {
        path: PRIVATE.into(),
        epoch: 0,
        sequence: 1,
        mode: crate::WriteMode::Edit,
        changes: Vec::new(),
    }
}

pub fn personal_updates() -> Query {
    Query::PersonalUpdates {
        path: PRIVATE.into(),
        since: 0,
        page: every(),
    }
}

pub fn personal_contents() -> Query {
    Query::PersonalContents {
        path: PRIVATE.into(),
        since: 0,
        page: every(),
    }
}

pub fn personal_applied() -> Query {
    Query::PersonalApplied {
        path: PRIVATE.into(),
        device: crate::delivery::Admission {
            signer: Vec::new(),
            generation: 1,
        },
    }
}

pub fn entries() -> Query {
    Query::Entries {
        paths: vec!["/shared".into()],
    }
}

pub fn spans() -> Query {
    Query::Spans {
        file: id(),
        offset: 0,
        len: 1024,
    }
}

pub fn folder() -> Query {
    Query::Folder {
        path: "/shared".into(),
        page: every(),
    }
}

pub fn listing() -> Query {
    Query::Listing {
        path: "/shared".into(),
        page: every(),
    }
}

pub fn with_extension() -> Query {
    Query::WithExtension {
        extension: "grida".into(),
        page: every(),
    }
}

pub fn find_by_name() -> Query {
    Query::FindByName {
        text: "shot".into(),
        under: "/shared".into(),
        page: every(),
    }
}

pub fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "shot".into(),
        page: PageRequest::first(20),
    })
}

pub fn links_inside() -> Query {
    Query::LinksInside(::store::found::LinksInside {
        texts: vec!["opening hours".into(), "영업시간".into()],
        limit: 6,
    })
}

pub fn set_file_limit() -> Op {
    Op::SetFileLimit {
        bytes: Some(10 << 20),
    }
}

pub fn file_limit() -> Query {
    Query::FileLimit
}

pub fn close_sealed() -> Op {
    Op::CloseSealed {
        path: PRIVATE.into(),
        key: Vec::new(),
    }
}

pub fn folder_holders() -> Query {
    Query::FolderHolders {
        path: PRIVATE.into(),
        page: every(),
    }
}

pub fn folder_start() -> Query {
    Query::FolderStart {
        path: PRIVATE.into(),
    }
}

pub fn seal_folder_beside() -> Op {
    Op::SealFolderBeside {
        path: FOLDER.into(),
        key: Vec::new(),
        to: format!("{FOLDER}-2"),
    }
}

pub fn seal_personal_beside() -> Op {
    Op::SealPersonalBeside {
        path: PRIVATE.into(),
        key: Vec::new(),
        to: format!("{PRIVATE}-2"),
        first: crate::delivery::FolderKey {
            verifier: Vec::new(),
            proof: Vec::new(),
        },
    }
}

pub fn sealed_to() -> Query {
    Query::SealedTo {
        paths: vec![FOLDER.into(), PRIVATE.into()],
    }
}

pub fn folder_beside() -> Query {
    Query::FolderBeside {
        path: FOLDER.into(),
    }
}

pub fn personal_before() -> Query {
    Query::PersonalBefore {
        account: 1,
        program: "ducktape-industries/sidebar".into(),
        page: every(),
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["shared".into(), "launch".into(), "README.md".into()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}

pub(crate) fn link_contents() -> Query {
    Query::LinkContents(::store::contents::LinkContents {
        path: vec!["shared".into(), "launch".into(), "README.md".into()],
        offset: 0,
        len: 4096,
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(::store::things::LinkThings {
        paths: vec![vec!["shared".into(), "design".into(), "chat.html".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn links_listed() -> Query {
    Query::LinksListed(::store::things::LinksListed {
        page: PageRequest::first(20),
    })
}

pub fn tool() -> Query {
    Query::Tool(crate::tool::ToolQuery::List(crate::tool::ListArgs {
        path: "/shared".into(),
        snapshot: None,
        cursor: None,
        limit: None,
    }))
}

pub fn tool_op() -> Op {
    Op::Tool(crate::tool::ToolOp::SetList(crate::tool::SetListArgs {
        path: FOLDER.into(),
        write: None,
        add: Some(crate::tool::Parties {
            accounts: Some(vec![1]),
            ..crate::tool::Parties::default()
        }),
        remove: None,
    }))
}
