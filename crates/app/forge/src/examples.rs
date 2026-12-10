//! A working value of each forge op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use ::program::{BlobId, HashKind};

use crate::contract::*;

const REPO: &str = "notes";
const OID: &str = "0000000000000000000000000000000000000000";

fn repo() -> String {
    REPO.into()
}

fn oid() -> String {
    OID.into()
}

fn main() -> Vec<u8> {
    b"refs/heads/main".to_vec()
}

fn feature() -> Revision {
    Revision::Ref(b"refs/heads/feature".to_vec())
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn create() -> Op {
    Op::Create {
        repo: repo(),
        hash: HashKind::Sha1,
    }
}

pub(crate) fn configure() -> Op {
    Op::Configure {
        repo: repo(),
        settings: Settings::default(),
    }
}

pub(crate) fn push() -> Op {
    Op::Push {
        repo: repo(),
        request: Vec::new(),
        pack: None,
    }
}

pub(crate) fn merge() -> Op {
    Op::Merge {
        repo: repo(),
        into: main(),
        from: feature(),
        expected_into: oid(),
        expected_from: oid(),
        result: oid(),
        change: Some(1),
    }
}

pub(crate) fn open() -> Op {
    Op::ChangeOpen {
        repo: repo(),
        from: feature(),
        into: main(),
        title: "notes: a first page".into(),
        body: "What changes and why.".into(),
        reviewers: vec![Principal::Account(17)],
    }
}

pub(crate) fn edit() -> Op {
    Op::ChangeEdit {
        repo: repo(),
        n: 1,
        title: Some("notes: the first page".into()),
        body: None,
        reviewers: None,
    }
}

pub(crate) fn close() -> Op {
    Op::ChangeClose { repo: repo(), n: 1 }
}

pub(crate) fn review() -> Op {
    let review = ReviewDraft {
        verdict: Verdict::Comment,
        body: "Reads well.".into(),
        commit_oid: oid(),
        base_oid: None,
        comments: Vec::new(),
    };
    Op::ReviewSubmit {
        repo: repo(),
        n: 1,
        review,
    }
}

pub(crate) fn stage() -> Op {
    Op::Stage {
        repo: repo(),
        pack: BlobId::Sha256([0; 32]),
    }
}

pub(crate) fn squash() -> Op {
    Op::SquashMerge {
        repo: repo(),
        into: main(),
        from: feature(),
        expected_into: oid(),
        expected_from: oid(),
        message: None,
        change: Some(1),
    }
}

pub(crate) fn rebase() -> Op {
    Op::Rebase {
        repo: repo(),
        n: 1,
        onto: Revision::Ref(main()),
        expected_head: oid(),
    }
}

pub(crate) fn repoint() -> Op {
    Op::ChangeRepoint {
        repo: repo(),
        n: 1,
        from: Revision::Ref(b"refs/heads/feature-2".to_vec()),
    }
}

pub(crate) fn retarget() -> Op {
    Op::Retarget {
        repo: repo(),
        from: b"refs/heads/dev".to_vec(),
        into: main(),
        after: None,
        limit: 128,
    }
}

pub(crate) fn prune() -> Op {
    Op::Prune {
        repo: repo(),
        prefix: b"refs/heads/".to_vec(),
        after: None,
        limit: 128,
    }
}

pub(crate) fn delete_branch() -> Op {
    Op::DeleteBranch {
        repo: repo(),
        branch: b"refs/heads/feature".to_vec(),
        expected: oid(),
    }
}

pub(crate) fn protect() -> Op {
    Op::Protect {
        repo: repo(),
        branch: main(),
        protected: true,
    }
}

pub(crate) fn watch() -> Op {
    Op::Watch { deliver: vec![0] }
}

pub(crate) fn status() -> Op {
    Op::Status {
        repo: repo(),
        commit: oid(),
        context: "ci/test".into(),
        state: CheckState::Passed,
        url: None,
    }
}

pub(crate) fn set_train() -> Op {
    let train = Train {
        length: 4,
        tip: vec!["ci/test".into()],
    };
    Op::SetTrain {
        repo: repo(),
        branch: main(),
        train: Some(train),
    }
}

pub(crate) fn adopt() -> Op {
    Op::AdoptOwners {
        kind: "forge.change".into(),
        after: None,
        limit: 100,
    }
}

pub(crate) fn discuss() -> Op {
    Op::Discuss
}

pub(crate) fn unwatch() -> Op {
    Op::Unwatch {
        program: "ducktape-industries/forge-chat".into(),
    }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::CHANGE_KIND.into(),
        id: "project:7".into(),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::CHANGE_KIND.into(),
        id: "project:7".into(),
    }
}

pub(crate) fn conversation() -> Query {
    Query::Conversation {
        repo: "project".into(),
        n: 7,
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some("actions".into()),
        last: None,
    }
}

pub(crate) fn review_query() -> Query {
    Query::Review {
        repo: "project".into(),
        n: 1,
        id: 1,
    }
}

pub(crate) fn unreached() -> Op {
    Op::Unreached {
        step: UnreachedStep::Let {
            base: 4_600_000,
            read: 4_600_020,
            oids: vec![vec![0; 20]],
            unstaged: Vec::new(),
        },
    }
}

pub(crate) fn collection() -> Query {
    Query::Collection {
        list: Some(BlobId::Sha256([7; 32])),
        from: 0,
        limit: 2000,
    }
}

pub(crate) fn reaches() -> Query {
    Query::Reaches {
        oids: vec![vec![0; 20]],
    }
}

pub(crate) fn unreached_state() -> Query {
    Query::Unreached
}

pub(crate) fn archive() -> Op {
    Op::Archive {
        repo: repo(),
        archived: true,
    }
}

pub(crate) fn dispatch() -> Op {
    Op::Dispatch {
        repo: repo(),
        event_type: "nightly".into(),
        payload: Vec::new(),
        at: Revision::Ref(main()),
    }
}

pub(crate) fn repos() -> Query {
    Query::Repos { page: page() }
}

pub(crate) fn repo_cards() -> Query {
    Query::RepoCards { page: page() }
}

pub(crate) fn one_repo() -> Query {
    Query::Repo { repo: repo() }
}

pub(crate) fn refs() -> Query {
    Query::Refs {
        repo: repo(),
        page: page(),
    }
}

pub(crate) fn advertise() -> Query {
    Query::Advertise {
        repo: repo(),
        service: Service::UploadPack,
    }
}

pub(crate) fn upload() -> Query {
    Query::Upload {
        repo: repo(),
        request: Vec::new(),
    }
}

pub(crate) fn log() -> Query {
    Query::Log {
        repo: repo(),
        from: feature(),
        exclude: Some(Revision::Ref(main())),
        page: page(),
    }
}

pub(crate) fn tree() -> Query {
    Query::Tree {
        repo: repo(),
        at: oid(),
        path: b"src".to_vec(),
        page: page(),
    }
}

pub(crate) fn blob() -> Query {
    Query::Blob {
        repo: repo(),
        oid: oid(),
        range: Some(ByteRange {
            offset: 0,
            len: 65536,
        }),
    }
}

pub(crate) fn diff() -> Query {
    Query::Diff {
        repo: repo(),
        base: Some(oid()),
        head: oid(),
        path: Some(b"src/lib.rs".to_vec()),
        page: page(),
    }
}

pub(crate) fn compare() -> Query {
    Query::Compare {
        repo: repo(),
        from: feature(),
        into: Revision::Ref(main()),
    }
}

pub(crate) fn compares() -> Query {
    Query::Compares {
        repo: repo(),
        into: Revision::Ref(main()),
        from: vec![feature()],
    }
}

pub(crate) fn changes() -> Query {
    let filter = ChangeFilter {
        author: None,
        involves: None,
        state: None,
    };
    Query::Changes {
        repo: repo(),
        filter,
        page: page(),
    }
}

pub(crate) fn change() -> Query {
    Query::Change {
        repo: repo(),
        n: 1,
        page: page(),
    }
}

pub(crate) fn review_requests() -> Query {
    Query::ReviewRequests {
        principal: Principal::Account(21),
        page: page(),
    }
}

pub(crate) fn closure() -> Query {
    Query::Closure {
        repo: repo(),
        walk: Walk::default(),
    }
}

pub(crate) fn protected() -> Query {
    Query::Protected {
        repo: repo(),
        page: page(),
    }
}

pub(crate) fn ref_names() -> Query {
    Query::RefNames {
        repo: repo(),
        prefix: "refs/heads/".into(),
        page: page(),
    }
}

pub(crate) fn diff_stat() -> Query {
    Query::DiffStat {
        repo: repo(),
        base: Some(oid()),
        head: oid(),
        page: page(),
    }
}

pub(crate) fn statuses() -> Query {
    Query::Statuses {
        repo: repo(),
        commit: oid(),
        page: page(),
    }
}

pub(crate) fn bounds() -> Query {
    Query::Bounds
}

pub(crate) fn entries() -> Query {
    Query::Entries {
        repo: repo(),
        oids: vec![oid()],
        first_entry_from: 0,
    }
}

pub(crate) fn archived() -> Query {
    Query::Archived { repo: repo() }
}

pub(crate) fn archived_repos() -> Query {
    Query::ArchivedRepos { page: page() }
}

pub(crate) fn boundaries() -> Query {
    Query::Boundaries {
        repo: repo(),
        oids: vec!["4b825dc642cb6eb9a060e54bf8d69288fbee4904".to_owned()],
    }
}

pub(crate) fn history() -> Query {
    Query::History {
        repo: repo(),
        walk: Walk::default(),
    }
}

pub(crate) fn shallow() -> Query {
    Query::Shallow {
        repo: repo(),
        walk: DeepWalk {
            walk: Walk {
                objects: vec![oid()],
                ..Walk::default()
            },
            deepen: Some(1),
            frontier: vec![(oid(), 1)],
            ..DeepWalk::default()
        },
    }
}

pub(crate) fn review_required() -> Query {
    Query::ReviewRequired { repo: repo() }
}

pub(crate) fn require_review() -> Op {
    Op::RequireReview {
        repo: "project".into(),
        required: true,
    }
}

pub(crate) fn require_status() -> Op {
    Op::RequireStatus {
        repo: "project".into(),
        context: "ci/test".into(),
        reporter: Principal::Account(17),
        required: true,
    }
}

pub(crate) fn status_required() -> Query {
    Query::StatusRequired {
        repo: repo(),
        page: page(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec![repo(), "1".into()]],
        page: page(),
    })
}

pub(crate) fn lines() -> Query {
    Query::Lines {
        reads: vec![LineRead {
            repo: repo(),
            at: oid(),
            path: b"src/lib.rs".to_vec(),
            first: 120,
            last: 148,
        }],
        page: page(),
    }
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec![
            "programs".into(),
            "blob".into(),
            "26607f522099476177a45a8058a93108fba5a84d".into(),
            "src".into(),
            "lib.rs".into(),
            "L1-L3".into(),
        ],
        lines: 3,
    }
}

pub(crate) fn tool() -> Query {
    Query::Tool(crate::tool::ToolQuery::Repos(crate::tool::ReposArgs {
        cursor: None,
    }))
}

pub(crate) fn tool_op() -> Op {
    Op::Tool(crate::tool::ToolOp::ChangeClose {
        repo: repo(),
        number: 1,
    })
}

pub(crate) fn merge_ask() -> Op {
    Op::MergeAsk {
        repo: repo(),
        n: 1,
        expected_from: oid(),
    }
}

pub(crate) fn merge_leave() -> Op {
    Op::MergeLeave { repo: repo(), n: 1 }
}

pub(crate) fn merge_stage() -> Op {
    Op::MergeStage {
        repo: repo(),
        into: main(),
    }
}

pub(crate) fn merge_line() -> Query {
    Query::MergeLine {
        repo: repo(),
        into: main(),
        page: page(),
    }
}

pub(crate) fn trigger() -> Op {
    Op::Trigger {
        repo: repo(),
        commit: oid(),
    }
}

pub(crate) fn rerun() -> Op {
    Op::Rerun { check: 42 }
}

pub(crate) fn claim() -> Op {
    Op::Claim { check: 42 }
}

pub(crate) fn report() -> Op {
    Op::Report {
        check: 42,
        state: crate::ci_contract::CiState::Passed,
        summary: "ok".into(),
        log: Some("/home/signer/checks/42/log".into()),
    }
}

pub(crate) fn outputs() -> Op {
    Op::Outputs {
        check: 42,
        files: vec![crate::ci_contract::CiOutput {
            path: "app.tar.zst".into(),
            blob: ::program::BlobId::Sha256([7; 32]),
            size: 1024,
        }],
    }
}

pub(crate) fn ask() -> Op {
    Op::Ask { check: 42 }
}

pub(crate) fn heard() -> Op {
    Op::Heard {
        check: 42,
        event: compute::Event {
            id: 7,
            seq: 1,
            data: b"event: ended\ndata: {\"outcome\":\"passed\"}".to_vec(),
        },
    }
}

pub(crate) fn adopt_required() -> Op {
    Op::AdoptRequired {
        from: "actions".into(),
        after: None,
        limit: 50,
    }
}

pub(crate) fn check() -> Query {
    Query::Check { id: 42 }
}

pub(crate) fn checks() -> Query {
    Query::Checks {
        repo: repo(),
        commit: oid(),
        page: page(),
    }
}

pub(crate) fn runs() -> Query {
    Query::Runs {
        repo: repo(),
        event: crate::ci_contract::CiEvent::Manual,
        page: page(),
    }
}

pub(crate) fn run() -> Query {
    Query::Run { id: 7 }
}

pub(crate) fn queued() -> Query {
    Query::Queued {
        account: 63,
        page: page(),
    }
}

pub(crate) fn needs() -> Query {
    Query::Needs { check: 42 }
}

pub(crate) fn check_outputs() -> Query {
    Query::CheckOutputs { check: 42 }
}
