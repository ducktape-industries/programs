//! forge announces at the subscriptions role each ref a push or a merge moves and each change
//! opened, reviewed, closed, merged or checked, at its own duck:// path; the role's refusal never
//! refuses forge's write, and Watch only drops a watch kept from before.
mod common;

use common::sandbox::WATCHER;
use common::*;
use forge::{Revision, Watched};
use program::{Error, ExecCtx, ProgramId, QueryCtx};
use subscriptions_contract::Announced;

struct Deaf;

impl Program for Deaf {
    const NAME: &'static str = WATCHER;
    type Op = subscriptions_contract::Op;
    type Query = ();
    type Reply = Vec<Announced>;

    fn execute(_ctx: &ExecCtx, _op: subscriptions_contract::Op) -> Result<(), Error> {
        Err(program::invalid("the role refuses what it is told"))
    }

    fn query(_ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(Vec::new())
    }
}

fn watched() -> MemorySandbox {
    let sandbox = founded();
    sandbox.watch();
    create(&sandbox, "project", HashKind::Sha1);
    sandbox
}

fn moved(reference: &str, old: Option<Oid>, new: Option<Oid>) -> Watched {
    Watched::Moved {
        repo: "project".into(),
        reference: reference.as_bytes().to_vec(),
        old: old.map(|oid| oid.to_hex()),
        new: new.map(|oid| oid.to_hex()),
        by: Some(person(OWNER)),
    }
}

fn branch(name: &str) -> Revision {
    Revision::Ref(format!("refs/heads/{name}").into_bytes())
}

fn path(tail: &[&str]) -> String {
    ducklink::path(forge::PROGRAM, tail).unwrap()
}

fn open_feature(sandbox: &MemorySandbox) -> Oid {
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut source, &[root], 2, &[("a", b"2\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    let made = [
        (zero, root, "refs/heads/main"),
        (zero, feature, "refs/heads/feature"),
    ];
    push(sandbox, OWNER, "project", &made, &pack).unwrap();
    let open = Op::ChangeOpen {
        repo: "project".into(),
        from: branch("feature"),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    act(sandbox, OWNER, &open).unwrap();
    feature
}

#[test]
fn a_ref_moved_and_a_change_opened_and_merged_are_each_announced() {
    let sandbox = watched();
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut source, &[root], 2, &[("a", b"2\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    push(
        &sandbox,
        OWNER,
        "project",
        &[(zero, root, "refs/heads/main")],
        &pack,
    )
    .unwrap();
    let to_feature = [(zero, feature, "refs/heads/feature")];
    push(&sandbox, OWNER, "project", &to_feature, b"").unwrap();
    let open = Op::ChangeOpen {
        repo: "project".into(),
        from: branch("feature"),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    act(&sandbox, OWNER, &open).unwrap();
    let merge = Op::Merge {
        repo: "project".into(),
        into: b"refs/heads/main".to_vec(),
        from: branch("feature"),
        expected_into: root.to_hex(),
        expected_from: feature.to_hex(),
        result: feature.to_hex(),
        change: Some(1),
    };
    act(&sandbox, OWNER, &merge).unwrap();
    let opened = Watched::Opened {
        repo: "project".into(),
        n: 1,
        from: branch("feature"),
        into: b"refs/heads/main".to_vec(),
        head: feature.to_hex(),
        by: person(OWNER),
    };
    let expected = [
        moved("refs/heads/main", None, Some(root)),
        moved("refs/heads/feature", None, Some(feature)),
        opened,
        Watched::Merged {
            repo: "project".into(),
            n: 1,
            oid: feature.to_hex(),
            by: person(OWNER),
        },
        moved("refs/heads/feature", Some(feature), None),
        moved("refs/heads/main", Some(root), Some(feature)),
    ];
    assert_eq!(sandbox.heard(), expected);
}

#[test]
fn each_event_is_announced_at_its_own_path_saying_whether_it_ends_or_asks() {
    let sandbox = watched();
    let feature = open_feature(&sandbox);
    let status = Op::Status {
        repo: "project".into(),
        commit: feature.to_hex(),
        context: "ci/test".into(),
        state: forge::CheckState::Failed,
        url: None,
    };
    act(&sandbox, OWNER, &status).unwrap();
    let close = Op::ChangeClose {
        repo: "project".into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    let said = sandbox.announced();
    let kinds: Vec<&str> = said.iter().map(|it| it.kind.as_str()).collect();
    assert_eq!(kinds, ["moved", "moved", "opened", "checked", "closed"]);
    let main = path(&["project", "ref", "refs", "heads", "main"]);
    assert_eq!(said[0].addresses, std::slice::from_ref(&main));
    let change = path(&["project", "change", "1"]);
    assert_eq!(said[2].addresses, std::slice::from_ref(&change));
    let head = feature.to_hex();
    let check = path(&["project", "commit", &head, "check", "ci", "test"]);
    assert_eq!(said[3].addresses, std::slice::from_ref(&check));
    assert_eq!(said[3].related, std::slice::from_ref(&change));
    assert_eq!(said[4].addresses, std::slice::from_ref(&change));
    let flags: Vec<_> = said.iter().map(|it| (it.settles, it.asks)).collect();
    let (ended, opened, ends_and_asks) = ((true, false), (false, false), (true, true));
    let expected = [ended, ended, opened, ends_and_asks, ends_and_asks];
    assert_eq!(flags, expected);
}

#[test]
fn a_change_closed_is_announced() {
    let sandbox = watched();
    open_feature(&sandbox);
    let close = Op::ChangeClose {
        repo: "project".into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    let closed = Watched::Closed {
        repo: "project".into(),
        n: 1,
        by: person(OWNER),
    };
    assert_eq!(sandbox.heard().last(), Some(&closed));
}

#[test]
fn a_role_that_refuses_what_it_is_told_never_refuses_the_push() {
    let mut sandbox = watched();
    sandbox.chain.seat::<Deaf>(WATCHER);
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    let report = push(
        &sandbox,
        OWNER,
        "project",
        &[(zero, root, "refs/heads/main")],
        &pack,
    );
    assert_eq!(report.unwrap(), ["unpack ok", "ok refs/heads/main"]);
    assert_eq!(
        refs_of(&sandbox, "project")["refs/heads/main"],
        root.to_hex()
    );
}

#[test]
fn watch_with_a_deliver_is_refused_and_an_empty_one_drops_a_watch_kept_from_before() {
    let sandbox = watched();
    let by_account = refused(&sandbox, OWNER, &Op::Watch { deliver: vec![] });
    assert_eq!(by_account.code, code::UNAUTHORIZED);
    forge::tables::WATCHERS.put(&sandbox.exec(1), &ProgramId::from(WATCHER), &vec![1]);
    let watcher = || Origin::Program(WATCHER.into());
    let deliver = Op::Watch { deliver: vec![1] };
    let refusal = sandbox
        .chain
        .submit(watcher(), forge::PROGRAM, &deliver)
        .unwrap_err();
    assert_eq!(refusal.code, code::INVALID_INPUT);
    let unwatch = Op::Watch { deliver: vec![] };
    sandbox
        .chain
        .submit(watcher(), forge::PROGRAM, &unwatch)
        .unwrap();
    let kept = forge::tables::WATCHERS.all(&sandbox.reads(1)).unwrap();
    assert!(kept.is_empty());
}

#[test]
fn a_review_submitted_is_announced() {
    let sandbox = watched();
    let feature = open_feature(&sandbox);
    let review = Op::ReviewSubmit {
        repo: "project".into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: feature.to_hex(),
            base_oid: None,
            verdict: forge::Verdict::RequestChanges,
            body: "not yet".into(),
            comments: Vec::new(),
        },
    };
    act(&sandbox, OWNER, &review).unwrap();
    let reviewed = Watched::Reviewed {
        repo: "project".into(),
        n: 1,
        id: 1,
        verdict: forge::Verdict::RequestChanges,
        by: person(OWNER),
    };
    assert_eq!(sandbox.heard().last(), Some(&reviewed));
}

#[test]
fn a_dispatch_is_announced_at_the_commit_its_ref_names_and_one_forge_cannot_place_is_refused() {
    let sandbox = watched();
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    push(
        &sandbox,
        OWNER,
        "project",
        &[(zero, root, "refs/heads/main")],
        &pack,
    )
    .unwrap();
    let dispatch = |event_type: &str, at: Revision| Op::Dispatch {
        repo: "project".into(),
        event_type: event_type.into(),
        payload: b"{}".to_vec(),
        at,
    };
    act(&sandbox, OWNER, &dispatch("nightly", branch("main"))).unwrap();
    let heard_one = Watched::Dispatched {
        repo: "project".into(),
        event_type: "nightly".into(),
        payload: b"{}".to_vec(),
        commit: root.to_hex(),
        by: person(OWNER),
    };
    assert_eq!(sandbox.heard().last(), Some(&heard_one));
    let full = Revision::Oid(root.to_hex());
    act(&sandbox, OWNER, &dispatch("nightly", full)).unwrap();
    assert_eq!(sandbox.heard().len(), 3);
    let refusals = [
        (dispatch("nightly", branch("nope")), code::NOT_FOUND),
        (
            dispatch("nightly", Revision::Oid(root.to_hex()[..12].into())),
            code::INVALID_INPUT,
        ),
        (
            dispatch("nightly", Revision::Oid("ab".repeat(20))),
            code::NOT_FOUND,
        ),
        (dispatch("", branch("main")), code::INVALID_INPUT),
    ];
    for (op, expected) in refusals {
        let refusal = refused(&sandbox, OWNER, &op);
        assert_eq!(refusal.code, expected, "{}", refusal.message);
    }
    assert_eq!(sandbox.heard().len(), 3, "a refused dispatch tells no one");
}

#[test]
fn a_dispatch_at_a_ref_that_is_no_branch_is_refused() {
    let sandbox = watched();
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    let made = [
        (zero, root, "refs/heads/main"),
        (zero, root, "refs/tags/v1"),
    ];
    push(&sandbox, OWNER, "project", &made, &pack).unwrap();
    let told = sandbox.heard().len();
    for reference in ["refs/tags/v1", "refs/changes/1/merge"] {
        let dispatch = Op::Dispatch {
            repo: "project".into(),
            event_type: "nightly".into(),
            payload: Vec::new(),
            at: Revision::Ref(reference.as_bytes().to_vec()),
        };
        let refusal = refused(&sandbox, OWNER, &dispatch);
        assert_eq!(
            refusal.code,
            code::INVALID_INPUT,
            "{reference}: {}",
            refusal.message
        );
    }
    assert_eq!(
        sandbox.heard().len(),
        told,
        "a refused dispatch tells no one"
    );
}

#[test]
fn migrate_moves_a_watch_kept_from_before_to_a_renamed_programs_new_id() {
    let mut sandbox = watched();
    sandbox
        .chain
        .seat::<programs_contract::mock::Renamer>("programs");
    let renames = vec![(WATCHER.to_owned(), "o/watcher".to_owned())];
    let anyone = Origin::Signed(STRANGER.to_vec());
    sandbox.chain.submit(anyone, "programs", &renames).unwrap();
    forge::tables::WATCHERS.put(&sandbox.exec(1), &ProgramId::from(WATCHER), &vec![1]);
    let migrate = |first: Option<&str>, last: Option<&str>| Op::Migrate {
        height: 1,
        first: first.map(str::to_owned),
        last: last.map(str::to_owned),
    };
    let watching = |sandbox: &MemorySandbox| -> Vec<String> {
        let all = forge::tables::WATCHERS.all(&sandbox.reads(1)).unwrap();
        all.into_iter().map(|(program, _)| program).collect()
    };
    act(&sandbox, STRANGER, &migrate(Some("a"), Some("a"))).unwrap();
    assert_eq!(watching(&sandbox), [WATCHER], "outside the range");
    act(&sandbox, STRANGER, &migrate(None, None)).unwrap();
    assert_eq!(watching(&sandbox), ["o/watcher"]);
    let state = |sandbox: &MemorySandbox| sandbox.chain.host(forge::PROGRAM).borrow().state.clone();
    let before = state(&sandbox);
    act(&sandbox, STRANGER, &migrate(None, None)).unwrap();
    assert_eq!(state(&sandbox), before, "a second run writes nothing");
}

#[test]
fn a_check_a_reporter_ends_is_announced_and_a_pending_one_is_not() {
    let sandbox = watched();
    let feature = open_feature(&sandbox);
    let status = |state| Op::Status {
        repo: "project".into(),
        commit: feature.to_hex(),
        context: "ci/test".into(),
        state,
        url: None,
    };
    let before = sandbox.heard().len();
    act(&sandbox, OWNER, &status(forge::CheckState::Pending)).unwrap();
    assert_eq!(sandbox.heard().len(), before);
    act(&sandbox, OWNER, &status(forge::CheckState::Failed)).unwrap();
    let Some(Watched::Status {
        repo,
        commit,
        status,
    }) = sandbox.heard().last().cloned()
    else {
        panic!("{:?}", sandbox.heard());
    };
    assert_eq!((repo.as_str(), commit), ("project", feature.to_hex()));
    assert_eq!(status.reporter, person(OWNER));
    assert_eq!(
        (status.context.as_str(), status.state),
        ("ci/test", forge::CheckState::Failed)
    );
}
