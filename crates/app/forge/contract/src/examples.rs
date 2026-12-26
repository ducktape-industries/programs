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

pub fn create() -> Op {
    Op::Create {
        repo: repo(),
        hash: HashKind::Sha1,
    }
}

pub fn configure() -> Op {
    Op::Configure {
        repo: repo(),
        settings: Settings::default(),
    }
}

pub fn settings_edit() -> Op {
    Op::SettingsEdit {
        repo: repo(),
        head: None,
        allow_force: Some(true),
        allow_delete: None,
    }
}

pub fn push() -> Op {
    Op::Push {
        repo: repo(),
        request: Vec::new(),
        pack: None,
    }
}

pub fn merge() -> Op {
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

pub fn open() -> Op {
    Op::ChangeOpen {
        repo: repo(),
        from: feature(),
        into: main(),
        title: "notes: a first page".into(),
        body: "What changes and why.".into(),
        reviewers: vec![Principal::Account(17)],
    }
}

pub fn edit() -> Op {
    Op::ChangeEdit {
        repo: repo(),
        n: 1,
        title: Some("notes: the first page".into()),
        body: None,
        reviewers: None,
    }
}

pub fn amend() -> Op {
    Op::ChangeAmend {
        repo: repo(),
        n: 1,
        title: None,
        body: Some(Rewrite {
            over: "What changes and why.".into(),
            text: "What changes and why.\n\nThe second page is in too.".into(),
        }),
        add: vec![Principal::Account(17)],
        remove: Vec::new(),
    }
}

pub fn close() -> Op {
    Op::ChangeClose { repo: repo(), n: 1 }
}

pub fn review() -> Op {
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

pub fn stage() -> Op {
    Op::Stage {
        repo: repo(),
        pack: BlobId::Sha256([0; 32]),
    }
}

pub fn receive() -> Op {
    Op::Receive {
        repo: repo(),
        pack: Some(PackFrom {
            pack: BlobId::Sha256([0; 32]),
            from: 0,
        }),
        shallow: Vec::new(),
        refs: vec![RefMove {
            name: main(),
            old: None,
            new: Some(oid()),
        }],
    }
}

pub fn unstage() -> Op {
    Op::Unstage { repo: repo() }
}

pub fn squash() -> Op {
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

pub fn rebase() -> Op {
    Op::Rebase {
        repo: repo(),
        n: 1,
        onto: Revision::Ref(main()),
        expected_head: oid(),
    }
}

pub fn repoint() -> Op {
    Op::ChangeRepoint {
        repo: repo(),
        n: 1,
        from: Revision::Ref(b"refs/heads/feature-2".to_vec()),
    }
}

pub fn change_retarget() -> Op {
    Op::ChangeRetarget {
        repo: repo(),
        n: 1,
        into: main(),
    }
}

pub fn retarget() -> Op {
    Op::Retarget {
        repo: repo(),
        from: b"refs/heads/dev".to_vec(),
        into: main(),
        after: None,
        limit: 128,
    }
}

pub fn tell_reviews() -> Op {
    Op::TellReviews {
        after: None,
        limit: 128,
    }
}

pub fn prune() -> Op {
    Op::Prune {
        repo: repo(),
        prefix: b"refs/heads/".to_vec(),
        after: None,
        limit: 128,
    }
}

pub fn delete_branch() -> Op {
    Op::DeleteBranch {
        repo: repo(),
        branch: b"refs/heads/feature".to_vec(),
        expected: oid(),
    }
}

pub fn protect() -> Op {
    Op::Protect {
        repo: repo(),
        branch: main(),
        protected: true,
    }
}

pub fn watch() -> Op {
    Op::Watch { deliver: vec![] }
}

pub fn status() -> Op {
    Op::Status {
        repo: repo(),
        commit: oid(),
        context: "gates.toml#tests".into(),
        state: CheckState::Passed,
        url: None,
    }
}

pub(crate) fn set_train() -> Op {
    let train = Train {
        length: 4,
        tip: vec!["gates.toml#tests".into()],
    };
    Op::SetTrain {
        repo: repo(),
        branch: main(),
        train: Some(train),
    }
}

pub fn adopt() -> Op {
    Op::AdoptOwners {
        kind: "forge.change".into(),
        after: None,
        limit: 100,
    }
}

pub fn discuss() -> Op {
    Op::Discuss
}

pub fn unwatch() -> Op {
    Op::Unwatch {
        program: "ducktape-industries/chat".into(),
    }
}

pub fn discussable() -> Query {
    Query::Discussable {
        kind: crate::CHANGE_KIND.into(),
        id: "project:7".into(),
    }
}

pub fn label() -> Query {
    Query::Label {
        kind: crate::CHANGE_KIND.into(),
        id: "project:7".into(),
    }
}

pub fn conversation() -> Query {
    Query::Conversation {
        repo: "project".into(),
        n: 7,
    }
}

pub fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some("ducktape-industries/forge-ci".into()),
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

pub fn unreached() -> Op {
    Op::Unreached {
        step: UnreachedStep::Let {
            base: 4_600_000,
            read: 4_600_020,
            oids: vec![vec![0; 20]],
            unstaged: Vec::new(),
        },
    }
}

pub fn collection() -> Query {
    Query::Collection {
        list: Some(BlobId::Sha256([7; 32])),
        from: 0,
        limit: 2000,
    }
}

pub fn reaches() -> Query {
    Query::Reaches {
        oids: vec![vec![0; 20]],
    }
}

pub(crate) fn unreached_state() -> Query {
    Query::Unreached
}

pub fn commits() -> Query {
    Query::Commits {
        packed: false,
        after: None,
        limit: 500,
    }
}

pub fn archive() -> Op {
    Op::Archive {
        repo: repo(),
        archived: true,
    }
}

pub fn dispatch() -> Op {
    Op::Dispatch {
        repo: repo(),
        event_type: "nightly".into(),
        payload: Vec::new(),
        at: Revision::Ref(main()),
    }
}

pub fn repos() -> Query {
    Query::Repos { page: page() }
}

pub fn repo_cards() -> Query {
    Query::RepoCards { page: page() }
}

pub(crate) fn one_repo() -> Query {
    Query::Repo { repo: repo() }
}

pub fn refs() -> Query {
    Query::Refs {
        repo: repo(),
        page: page(),
    }
}

pub fn advertise() -> Query {
    Query::Advertise {
        repo: repo(),
        service: Service::UploadPack,
    }
}

pub fn upload() -> Query {
    Query::Upload {
        repo: repo(),
        request: Vec::new(),
    }
}

pub fn log() -> Query {
    Query::Log {
        repo: repo(),
        from: feature(),
        exclude: Some(Revision::Ref(main())),
        page: page(),
    }
}

pub fn tree() -> Query {
    Query::Tree {
        repo: repo(),
        at: oid(),
        path: b"src".to_vec(),
        page: page(),
    }
}

pub fn blob() -> Query {
    Query::Blob {
        repo: repo(),
        oid: oid(),
        range: Some(ByteRange {
            offset: 0,
            len: 65536,
        }),
    }
}

pub fn diff() -> Query {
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

pub fn changes() -> Query {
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

pub fn change() -> Query {
    Query::Change {
        repo: repo(),
        n: 1,
        page: page(),
    }
}

pub fn review_requests() -> Query {
    Query::ReviewRequests {
        principal: Principal::Account(21),
        page: page(),
    }
}

pub fn closure() -> Query {
    Query::Closure {
        repo: repo(),
        walk: Walk::default(),
    }
}

pub fn protected() -> Query {
    Query::Protected {
        repo: repo(),
        page: page(),
    }
}

pub fn ref_names() -> Query {
    Query::RefNames {
        repo: repo(),
        prefix: "refs/heads/".into(),
        page: page(),
    }
}

pub fn refs_after() -> Query {
    Query::RefsAfter {
        repo: repo(),
        after: Some("refs/heads/release/1.2".into()),
        limit: 20,
    }
}

pub fn diff_stat() -> Query {
    Query::DiffStat {
        repo: repo(),
        base: Some(oid()),
        head: oid(),
        page: page(),
    }
}

pub fn statuses() -> Query {
    Query::Statuses {
        repo: repo(),
        commit: oid(),
        page: page(),
    }
}

pub fn bounds() -> Query {
    Query::Bounds
}

pub fn entries() -> Query {
    Query::Entries {
        repo: repo(),
        oids: vec![oid()],
        first_entry_from: 0,
    }
}

pub fn archived() -> Query {
    Query::Archived { repo: repo() }
}

pub fn archived_repos() -> Query {
    Query::ArchivedRepos { page: page() }
}

pub fn boundaries() -> Query {
    Query::Boundaries {
        repo: repo(),
        oids: vec!["4b825dc642cb6eb9a060e54bf8d69288fbee4904".to_owned()],
    }
}

pub fn history() -> Query {
    Query::History {
        repo: repo(),
        walk: Walk::default(),
    }
}

pub fn shallow() -> Query {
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

pub fn require_review() -> Op {
    Op::RequireReview {
        repo: "project".into(),
        required: true,
    }
}

pub(crate) fn require_status() -> Op {
    Op::RequireStatus {
        repo: "project".into(),
        context: "gates.toml#tests".into(),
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
        paths: vec![vec![repo(), "change".into(), "1".into()]],
        page: page(),
    })
}

pub fn lines() -> Query {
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

pub fn tool() -> Query {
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

pub fn merge_line() -> Query {
    Query::MergeLine {
        repo: repo(),
        into: main(),
        page: page(),
    }
}

pub(crate) fn merge_stage_refused() -> Op {
    Op::MergeStageRefused {
        repo: repo(),
        into: main(),
        refused: scheduler_contract::RunRefused {
            entry: 7,
            refusal: abi::Refusal::new("out_of_fuel", "the run is out of fuel"),
        },
    }
}

pub(crate) fn set_merge_depth() -> Op {
    Op::SetMergeDepth {
        repo: repo(),
        depth: 3,
    }
}

pub fn merge_tested() -> Query {
    Query::MergeTested {
        repo: repo(),
        into: main(),
        page: page(),
    }
}

pub fn merge_left() -> Query {
    Query::MergeLeft { repo: repo(), n: 1 }
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![vec!["programs".into(), "change".into(), "7".into()]],
        page: page(),
    })
}

pub(crate) fn link() -> Query {
    Query::Link {
        tail: vec!["programs".into(), "change".into(), "7".into()],
    }
}

pub(crate) fn index_repos() -> Op {
    Op::IndexRepos { limit: 50 }
}

pub(crate) fn transferred() -> Op {
    let key = crate::tables::CUSTODY.key(&repo());
    Op::Transferred {
        event: ownership_contract::KeyEvent::Transferred { key },
    }
}

pub(crate) fn repo_count() -> Query {
    Query::RepoCount
}

pub(crate) fn owned_repos() -> Query {
    Query::OwnedRepos {
        owner: ownership_contract::Party::Account(21),
        page: page(),
    }
}

pub(crate) fn set_file_limit() -> Op {
    Op::SetFileLimit {
        bytes: Some(10 << 20),
    }
}

pub(crate) fn file_limit() -> Query {
    Query::FileLimit
}

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::CHANGE_KIND, "programs:7")
                    .expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Defined("review".into()),
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}

pub(crate) fn admits() -> Query {
    Query::Admits {
        repo: repo(),
        account: 21,
        right: crate::Right::Settings,
    }
}

pub(crate) fn folder() -> Query {
    Query::Folder {
        repo: repo(),
        at: oid(),
        into: None,
        path: b"docs".to_vec(),
        page: page(),
    }
}

pub(crate) fn changes_listed() -> Query {
    Query::ChangesListed {
        repo: repo(),
        filter: ChangeFilter {
            state: Some(ChangeState::Open),
            ..ChangeFilter::default()
        },
        page: page(),
    }
}

pub(crate) fn repo_card() -> Query {
    Query::RepoCard { repo: repo() }
}

pub(crate) fn refs_under() -> Query {
    Query::RefsUnder {
        repo: repo(),
        prefix: b"refs/heads/".to_vec(),
        page: page(),
    }
}

pub(crate) fn refs_back() -> Query {
    Query::RefsBack {
        repo: repo(),
        prefix: b"refs/tags/".to_vec(),
        page: page(),
    }
}

pub(crate) fn refs_named() -> Query {
    Query::RefsNamed {
        repo: repo(),
        names: vec![main()],
    }
}

pub(crate) fn merge_standing() -> Query {
    Query::MergeStanding { repo: repo(), n: 1 }
}

pub(crate) fn access() -> Query {
    Query::Access { repo: repo() }
}

pub(crate) fn let_checks_go() -> Op {
    Op::LetChecksGo {
        after: None,
        limit: 200,
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["programs".into(), "change".into(), "7".into()]],
        page: page(),
    })
}
