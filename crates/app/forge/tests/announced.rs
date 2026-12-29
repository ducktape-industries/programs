//! forge announces at the subscriptions role each ref a push or a merge moves and each change
//! opened, reviewed, closed, merged or checked, at its own duck:// path; the role's refusal never
//! refuses forge's write. A watch kept from before is told each event until its program drops it.
use crate::common;

use common::sandbox::WATCHER;
use common::*;
use forge::{Revision, Watched};
use program::{Error, ExecCtx, ProgramId, QueryCtx};
use store::ends::{LinkEnds, WaitEnd};
use subscriptions_trait::Announced;

struct Deaf;

impl Program for Deaf {
    const NAME: &'static str = WATCHER;
    type Op = ();
    type Query = ();
    type Reply = Vec<Announced>;

    fn execute(_ctx: &ExecCtx, (): ()) -> Result<(), Error> {
        Err(program::invalid("the role refuses what it is told"))
    }

    fn query(_ctx: &QueryCtx, (): ()) -> Result<Vec<Announced>, Error> {
        Ok(Vec::new())
    }
}

const OLDER: &str = "older";
const OLDER_ACCOUNT: u64 = 907;
const DELIVER: u8 = 5;
const TOLD: store::Item<Vec<Watched>> = store::Item::new("told");

struct Older;

impl Program for Older {
    const NAME: &'static str = OLDER;
    type Op = (u8, Watched);
    type Query = ();
    type Reply = Vec<Watched>;

    fn execute(ctx: &ExecCtx, (deliver, event): (u8, Watched)) -> Result<(), Error> {
        assert_eq!(deliver, DELIVER);
        let mut told = TOLD.get(ctx)?.unwrap_or_default();
        told.push(event);
        TOLD.put(ctx, &told);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Watched>, Error> {
        Ok(TOLD.get(ctx)?.unwrap_or_default())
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
    assert_eq!(kinds, ["moved", "moved", "opened", "failed", "closed"]);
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
    let over: Vec<bool> = said.iter().map(|it| it.closed).collect();
    assert_eq!(over, [false, false, false, true, true], "a ref moves again");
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

#[allow(deprecated)]
#[test]
fn a_watch_kept_from_before_is_told_each_event_until_its_program_drops_it() {
    let mut sandbox = watched();
    sandbox.chain.seat::<Older>(OLDER);
    sandbox.chain.register(OLDER, OLDER_ACCOUNT);
    let kept = vec![DELIVER];
    forge::tables::WATCHERS.put(&sandbox.exec(1), &ProgramId::from(OLDER), &kept);
    let told =
        |sandbox: &MemorySandbox| -> Vec<Watched> { sandbox.chain.query(OLDER, &()).unwrap() };
    open_feature(&sandbox);
    let before = told(&sandbox);
    assert!(!before.is_empty());
    assert_eq!(before, sandbox.heard());
    let by_account = refused(&sandbox, OWNER, &Op::DropWatch);
    assert_eq!(by_account.code, code::UNAUTHORIZED);
    let by_it = Origin::Program(OLDER.into());
    sandbox
        .chain
        .submit(by_it, forge::PROGRAM, &Op::DropWatch)
        .unwrap();
    let close = Op::ChangeClose {
        repo: "project".into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    assert!(sandbox.heard().len() > before.len());
    assert_eq!(told(&sandbox), before);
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
    let said = sandbox.announced().pop().unwrap();
    assert_eq!(said.kind, "reviewed");
    let flags = (said.settles, said.asks, said.closed);
    assert_eq!(flags, (false, true, false), "the change is still open");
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
fn a_rename_moves_the_watch_a_program_kept_from_before() {
    let sandbox = watched();
    forge::tables::WATCHERS.put(&sandbox.exec(1), &ProgramId::from(WATCHER), &vec![1]);
    sandbox.chain.rename(WATCHER, "o/watcher").unwrap();
    let kept = forge::tables::WATCHERS.all(&sandbox.reads(1)).unwrap();
    assert_eq!(kept, [("o/watcher".to_owned(), vec![1])]);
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

fn end(sandbox: &MemorySandbox, tail: &[&str]) -> Option<WaitEnd> {
    let asked = LinkEnds {
        paths: vec![tail.iter().map(|part| (*part).to_owned()).collect()],
        page: PageRequest::default(),
    };
    let answer = ask(sandbox, &Query::LinkEnds(asked)).unwrap();
    let Reply::LinkEnds(mut page) = abi::decode(&answer).unwrap() else {
        panic!("what ends a wait at {tail:?}");
    };
    page.items.remove(0).1.map(|end| end.read().unwrap())
}

fn label(sandbox: &MemorySandbox, tail: &[&str]) -> Option<String> {
    let asked = store::labels::LinkPreviews {
        paths: vec![tail.iter().map(|part| (*part).to_owned()).collect()],
        page: PageRequest::default(),
    };
    let answer = ask(sandbox, &Query::LinkPreviews(asked)).unwrap();
    let Reply::LinkPreviews(mut page) = abi::decode(&answer).unwrap() else {
        panic!("what {tail:?} is called");
    };
    page.items.remove(0).1
}

#[test]
fn each_address_an_event_is_announced_at_has_a_name_and_says_what_ends_a_wait_there() {
    let sandbox = watched();
    let feature = open_feature(&sandbox);
    let status = Op::Status {
        repo: "project".into(),
        commit: feature.to_hex(),
        context: "ci.toml#test".into(),
        state: forge::CheckState::Failed,
        url: None,
    };
    act(&sandbox, OWNER, &status).unwrap();
    let dispatch = Op::Dispatch {
        repo: "project".into(),
        event_type: "nightly".into(),
        payload: Vec::new(),
        at: branch("main"),
    };
    act(&sandbox, OWNER, &dispatch).unwrap();
    let said = sandbox.announced();
    let kinds: Vec<&str> = said.iter().map(|it| it.kind.as_str()).collect();
    assert_eq!(kinds, ["moved", "moved", "opened", "failed", "dispatched"]);
    for address in said.iter().flat_map(|it| &it.addresses) {
        let link = ducklink::Link::parse(&format!("duck://example-0a1b2c3d/{address}")).unwrap();
        let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
        assert!(label(&sandbox, &tail).is_some(), "{address}");
        assert!(end(&sandbox, &tail).is_some(), "{address}");
    }
}

#[test]
fn an_end_is_to_come_at_each_address_forge_announces_at_until_it_was_announced() {
    let sandbox = watched();
    let head = open_feature(&sandbox).to_hex();
    let commit: &[&str] = &["project", "commit", &head];
    let test: &[&str] = &["project", "commit", &head, "check", "ci", "test"];
    let lint: &[&str] = &["project", "commit", &head, "check", "ci", "lint"];
    let change: &[&str] = &["project", "change", "1"];
    let to_come: [&[&str]; 7] = [
        &["project"],
        &["project", "ref"],
        &["project", "ref", "refs", "heads", "main"],
        &["project", "ref", "refs", "heads", "not-pushed-yet"],
        commit,
        test,
        change,
    ];
    for tail in to_come {
        assert_eq!(end(&sandbox, tail), Some(WaitEnd::Comes), "{tail:?}");
        assert!(label(&sandbox, tail).is_some(), "{tail:?}");
    }

    let status = |context: &str, state| {
        let status = Op::Status {
            repo: "project".into(),
            commit: head.clone(),
            context: context.into(),
            state,
            url: None,
        };
        act(&sandbox, OWNER, &status).unwrap();
    };
    status("ci/test", forge::CheckState::Pending);
    for tail in [test, commit] {
        assert_eq!(end(&sandbox, tail), Some(WaitEnd::Comes), "{tail:?}");
    }
    status("ci/test", forge::CheckState::Failed);
    let text = format!("on {head} in project: ci/test failed");
    for tail in [test, commit] {
        let came = WaitEnd::Came { text: text.clone() };
        assert_eq!(end(&sandbox, tail), Some(came), "{tail:?}");
    }
    assert_eq!(end(&sandbox, lint), Some(WaitEnd::Comes), "one not begun");
    status("ci/test", forge::CheckState::Pending);
    assert_eq!(end(&sandbox, test), Some(WaitEnd::Comes), "it runs again");
    status("ci/lint", forge::CheckState::Passed);
    let one = sandbox.announced().pop().unwrap();
    assert_eq!((one.settles, one.closed), (true, true), "a part is over");
    let other_goes = end(&sandbox, commit);
    assert_eq!(other_goes, Some(WaitEnd::Comes), "and not the whole");
    status("ci/test", forge::CheckState::Passed);
    let text = format!("on {head} in project: ci/lint passed, ci/test passed");
    assert_eq!(end(&sandbox, commit), Some(WaitEnd::Came { text }));

    let close = Op::ChangeClose {
        repo: "project".into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    let text = "change 1 in project closed".to_owned();
    assert_eq!(end(&sandbox, change), Some(WaitEnd::Came { text }));
}

#[test]
fn nothing_ends_a_wait_at_a_path_forge_never_announces_at() {
    let sandbox = watched();
    let head = open_feature(&sandbox).to_hex();
    let unknown = "ab".repeat(20);
    let never: [&[&str]; 9] = [
        &["nowhere"],
        &["project", "branch", "main"],
        &["project", "ref", "main"],
        &["project", "change"],
        &["project", "change", "2"],
        &["project", "commit", &unknown],
        &["project", "commit", &unknown, "check", "ci", "test"],
        &["project", "commit", &head[..12]],
        &["project", "blob", &head, "a"],
    ];
    for tail in never {
        assert_eq!(end(&sandbox, tail), None, "{tail:?}");
    }
}
