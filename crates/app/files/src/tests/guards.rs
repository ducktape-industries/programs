//! Guarded paths on a `MockChain` beside access and ownership: who guards a path, the nearest
//! guard's policy deciding each write beneath it, and a guarded folder moving and going with its
//! records.
use ::program::{MockChain, Origin, Roles, code};
use identity_role::mock::Profiles as _;

use super::*;
use crate::state::GUARDED;

pub(super) const ADA: &[u8] = b"ada";
pub(super) const BO: &[u8] = b"bo";

pub(super) fn chain() -> MockChain {
    chain_with(MockHost::roles())
}

pub(super) fn chain_with(roles: Roles) -> MockChain {
    let mut chain = MockChain::founded(roles);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<Files>(PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Roster>(programs::PROGRAM);
    for (program, number) in [(PROGRAM, 900), ("access", 901)] {
        chain.register(program, number);
    }
    for (key, number, name) in [(ADA, 1, "ada"), (BO, 2, "bo")] {
        chain.hold(key, number);
        chain.profile(profile(number, name));
    }
    chain
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

pub(super) fn commit(chain: &MockChain, key: &[u8], changes: Vec<Change>) -> Result<(), String> {
    let Reply::Head(head) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let op = Op::Commit {
        base: head.map(|row| row.id),
        message: "work".into(),
        changes,
    };
    run(chain, key, &op)
}

pub(super) fn run(chain: &MockChain, key: &[u8], op: &Op) -> Result<(), String> {
    chain
        .submit(signed(key), PROGRAM, op)
        .map(drop)
        .map_err(|refusal| refusal.code)
}

pub(super) fn write(chain: &MockChain, key: &[u8], path: &str) -> Result<(), String> {
    write_with(chain, key, path, BTreeMap::new())
}

fn write_with(
    chain: &MockChain,
    key: &[u8],
    path: &str,
    meta: BTreeMap<String, String>,
) -> Result<(), String> {
    let chunk = chain.put_blob(CHUNK, key.to_vec()).unwrap();
    let put = Change::Put {
        path: path.into(),
        exec: false,
        meta,
        content: Content::Chunks {
            size: key.len() as u64,
            chunks: vec![chunk],
        },
    };
    commit(chain, key, vec![put])
}

pub(super) fn guard(chain: &MockChain, key: &[u8], path: &str) -> Result<(), String> {
    run(chain, key, &Op::Guard { path: path.into() })
}

fn by_trait(
    chain: &MockChain,
    key: &[u8],
    changes: Vec<files_trait::Change>,
) -> Result<files_trait::Snapshot, String> {
    let commit = files_trait::Op::Commit(files_trait::Commit {
        base: None,
        message: "work".into(),
        changes,
    });
    let sent = ::program::within::Sealed::of::<files_trait::Op>(&commit);
    let answer = chain.submit(signed(key), PROGRAM, &sent);
    answer
        .map(|snapshot| abi::decode(&snapshot).unwrap())
        .map_err(|refusal| refusal.code)
}

#[test]
fn a_commit_by_the_files_trait_keeps_a_path_to_its_owner_by_the_key_the_trait_names() {
    let chain = chain();
    let chunk = chain.put_blob(CHUNK, ADA.to_vec()).unwrap();
    let keep = |path: &str| files_trait::Change::Keep { path: path.into() };
    let put = files_trait::Change::Put {
        path: "/docs/a".into(),
        exec: false,
        meta: BTreeMap::new(),
        size: ADA.len() as u64,
        blobs: vec![chunk],
    };
    let made = by_trait(&chain, ADA, vec![put, keep("/docs/a")]).unwrap();
    assert_eq!(guarded(&chain, "/docs/a").as_deref(), Some("/docs/a"));
    assert_eq!(
        files_trait::item("/docs/a"),
        GUARDED.key(&"/docs/a".to_owned())
    );
    let kept = record(&chain, "/docs/a").expect("ownership has it by the trait's key");
    assert_eq!(kept.owner, ownership::Party::Account(1));
    assert_eq!(write(&chain, BO, "/docs/a"), Err(code::UNAUTHORIZED.into()));

    assert_eq!(
        by_trait(&chain, BO, vec![keep("/docs")]),
        Err(code::UNAUTHORIZED.into()),
        "a path is kept by its owner alone"
    );
    assert_eq!(
        by_trait(&chain, ADA, vec![keep("/docs")]),
        Ok(made),
        "nothing of the tree changed, so no snapshot is made"
    );
    assert_eq!(write(&chain, BO, "/docs/b"), Err(code::UNAUTHORIZED.into()));
}

#[test]
fn the_files_trait_names_the_account_that_made_a_path() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    write(&chain, BO, "/docs/b").unwrap();
    write(&chain, BO, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    assert_eq!(maker(&chain, "/docs/a"), Some(1), "whoever wrote it after");
    assert_eq!(
        maker(&chain, "/docs/b"),
        Some(2),
        "whoever keeps its folder"
    );
    assert_eq!(maker(&chain, "/docs/c"), None);
}

fn asked_by_trait(chain: &MockChain, asked: files_trait::Query) -> files_trait::Reply {
    let asked = ::program::within::Sealed::of::<files_trait::Op>(&asked);
    chain.query(PROGRAM, &asked).unwrap()
}

fn records<const N: usize>(chain: &MockChain, paths: [&str; N]) -> [files_trait::Record; N] {
    let paths = paths.map(str::to_owned).to_vec();
    match asked_by_trait(chain, files_trait::Query::Records { paths }) {
        files_trait::Reply::Records(records) => {
            let records = records.iter().map(|record| record.read().unwrap());
            records.collect::<Vec<_>>().try_into().unwrap()
        }
        other => panic!("{other:?}"),
    }
}

fn maker(chain: &MockChain, path: &str) -> Option<AccountNumber> {
    let [record] = records(chain, [path]);
    record.maker
}

#[test]
fn the_files_trait_says_when_each_path_last_changed_in_the_order_asked() {
    let chain = chain();
    let written = [(ADA, "/docs/a"), (ADA, "/docs/b"), (BO, "/docs/a")];
    for (at, (by, path)) in (2..).zip(written) {
        chain.at(at, at * 1_000);
        write(&chain, by, path).unwrap();
    }
    let records = records(&chain, ["/docs/b", "/docs/c", "/docs/a"]);
    let changed = records.map(|record| record.changed_at);
    assert_eq!(changed, [Some(3_000), None, Some(4_000)]);
}

fn guarded(chain: &MockChain, path: &str) -> Option<String> {
    let asked = Query::Guarded { path: path.into() };
    let Reply::Guarded(nearest) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Guarded answers a path");
    };
    nearest
}

pub(super) fn record(chain: &MockChain, path: &str) -> Option<ownership::Record> {
    let query = ownership::Query::Record {
        program: PROGRAM.into(),
        key: guard_key(path),
    };
    let ownership::Reply::Record(record) = chain.query(ownership::PROGRAM, &query).unwrap() else {
        panic!("Record answers a record");
    };
    record
}

fn policy_name(chain: &MockChain, path: &str) -> String {
    policy(chain, path).name
}

fn policy(chain: &MockChain, path: &str) -> ownership::Policy {
    let query = ownership::Query::Effective {
        program: PROGRAM.into(),
        key: guard_key(path),
    };
    let ownership::Reply::Policy(Some(policy)) = chain.query(ownership::PROGRAM, &query).unwrap()
    else {
        panic!("{path} keeps a policy");
    };
    policy
}

pub(super) fn only_me(chain: &MockChain, key: &[u8], path: &str) -> ownership::PolicyId {
    let strict = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(signed(key), ownership::PROGRAM, &strict)
        .unwrap();
    let policy: ownership::PolicyId = abi::decode(&made).unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: guard_key(path),
        policy,
    };
    chain
        .submit(signed(key), ownership::PROGRAM, &relink)
        .unwrap();
    policy
}

#[test]
fn files_claims_its_guards() {
    assert_eq!(GUARDED.kind(), Some("files.path"));
}

#[test]
fn a_path_is_guarded_by_its_owner_alone() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    assert_eq!(
        guard(&chain, BO, "/docs"),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(guard(&chain, ADA, "/docs"), Ok(()));
    let owned = record(&chain, "/docs").expect("the guard recorded the path");
    assert_eq!(owned.owner, ownership::Party::Account(1));
    assert_eq!(owned.kind.as_deref(), Some("files.path"));
    assert_eq!(
        guard(&chain, BO, "/docs"),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(
        guard(&chain, ADA, "/nowhere"),
        Err(code::NOT_FOUND.to_string())
    );
}

#[test]
fn the_guards_beneath_a_folder_are_named_a_page_at_a_time() {
    let chain = chain();
    let kept = ["/shared/plan", "/shared/plan/a", "/shared/plan/b/c"];
    for path in [kept[1], kept[2], "/shared/plan/open", "/shared/planned"] {
        write(&chain, ADA, path).unwrap();
    }
    for path in kept {
        guard(&chain, ADA, path).unwrap();
    }
    let beneath = |path: &str, page: PageRequest| {
        let path = path.into();
        let asked = Query::GuardedBeneath { path, page };
        let Reply::Paths(paths) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("GuardedBeneath answers paths");
        };
        paths
    };
    assert_eq!(
        beneath("/shared/plan", PageRequest::every()).items,
        kept[1..]
    );
    assert_eq!(
        beneath("/shared/plan/", PageRequest::every()).items,
        kept[1..]
    );
    assert_eq!(beneath("/", PageRequest::every()).items, kept);
    let none = beneath("/shared/plan/a", PageRequest::every());
    assert_eq!((none.items, none.next), (Vec::new(), None));
    let first = beneath("/shared/plan", PageRequest::resume(None, 1));
    assert_eq!(first.items, kept[1..2]);
    assert!(first.next.is_some());
    let second = beneath("/shared/plan", PageRequest::resume(first.next, 1));
    assert_eq!((second.items, second.next), (vec![kept[2].into()], None));
}

#[test]
fn the_key_answered_for_a_path_is_the_one_its_policy_is_asked_and_changed_by() {
    let chain = chain();
    write(&chain, ADA, "/shared/plan/a").unwrap();
    let key = |path: &str| {
        let asked = Query::GuardKey { path: path.into() };
        let Reply::GuardKey(found) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("GuardKey answers a guard's key");
        };
        found
    };
    assert_eq!(key("/shared/plan/a"), None, "anyone writes it");
    guard(&chain, ADA, "/shared/plan").unwrap();
    let found = key("/shared/plan/a").unwrap();
    assert_eq!(found.guarded, "/shared/plan");
    let policy = |key: Vec<u8>| {
        let asked = ownership::Query::Effective {
            program: PROGRAM.into(),
            key,
        };
        let ownership::Reply::Policy(Some(policy)) =
            chain.query(ownership::PROGRAM, &asked).unwrap()
        else {
            panic!("the guard keeps a policy");
        };
        policy
    };
    assert_eq!(policy(found.key.clone()).write, ownership::Writers::Owner);
    let team = ownership::Op::Create {
        name: "team".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(2)]),
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &team)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: found.key.clone(),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    assert_eq!(policy(found.key).name, "team");
    write(&chain, BO, "/shared/plan/b").unwrap();
}

#[test]
fn a_guard_refused_to_another_names_whom_to_ask() {
    let chain = chain();
    write(&chain, ADA, "/shared/notes.md").unwrap();
    let op = Op::Guard {
        path: "/shared/notes.md".into(),
    };
    let refusal = chain.submit(signed(BO), PROGRAM, &op).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    assert!(
        refusal.message.contains("Ask ada (account 1) "),
        "{refusal:?}"
    );
}

#[test]
fn the_nearest_guards_policy_decides_each_write_beneath_it() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    assert_eq!(
        write(&chain, BO, "/docs/b"),
        Err(code::UNAUTHORIZED.to_string()),
        "a guard is its owner's alone until they open it"
    );
    let open = ownership::Op::Create {
        name: "open".into(),
        write: ownership::Writers::Anyone,
    };
    let opened = chain
        .submit(signed(ADA), ownership::PROGRAM, &open)
        .unwrap();
    let relink_open = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: guard_key("/docs"),
        policy: abi::decode(&opened).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink_open)
        .unwrap();
    assert_eq!(
        write(&chain, BO, "/docs/b"),
        Ok(()),
        "an open guard admits anyone"
    );
    only_me(&chain, ADA, "/docs");
    assert_eq!(guarded(&chain, "/docs/c/d"), Some("/docs".into()));
    assert_eq!(
        write(&chain, BO, "/docs/c/d"),
        Err(code::UNAUTHORIZED.to_string())
    );
    let removed = Change::Remove {
        path: "/docs/a".into(),
    };
    assert_eq!(
        commit(&chain, BO, vec![removed]),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(write(&chain, ADA, "/docs/c/d"), Ok(()));
    assert_eq!(write(&chain, BO, "/elsewhere"), Ok(()));
    let unguard = Op::Unguard {
        path: "/docs".into(),
    };
    assert_eq!(
        run(&chain, BO, &unguard),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(run(&chain, ADA, &unguard), Ok(()));
    assert_eq!(guarded(&chain, "/docs/c/d"), None);
    assert_eq!(write(&chain, BO, "/docs/c/d"), Ok(()));
}

#[test]
fn a_commit_that_touches_nothing_guarded_keeps_no_guard() {
    let chain = chain();
    write(&chain, BO, "/notes/today").unwrap();
    assert_eq!(guarded(&chain, "/notes/today"), None);
    assert_eq!(record(&chain, "/notes/today"), None);
    assert_eq!(record(&chain, "/notes"), None);
}

#[test]
fn a_moved_folder_keeps_the_owner_and_policy_of_every_guard_beneath_it() {
    let chain = chain();
    write(&chain, ADA, "/docs/sub/a").unwrap();
    write(&chain, ADA, "/other/z").unwrap();
    guard(&chain, ADA, "/docs/sub").unwrap();
    guard(&chain, ADA, "/other").unwrap();
    let strict = only_me(&chain, ADA, "/docs/sub");
    let other = record(&chain, "/other");
    let moved = Change::Move {
        from: "/docs".into(),
        to: "/moved".into(),
    };
    commit(&chain, ADA, vec![moved]).unwrap();
    let landed = record(&chain, "/moved/sub").expect("the record moved with its path");
    assert_eq!(landed.owner, ownership::Party::Account(1));
    assert_eq!(landed.policy, strict);
    assert_eq!(record(&chain, "/docs/sub"), None);
    assert_eq!(guarded(&chain, "/docs/sub/a"), None);
    assert_eq!(guarded(&chain, "/moved/sub/a"), Some("/moved/sub".into()));
    assert_eq!(
        write(&chain, BO, "/moved/sub/b"),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(
        record(&chain, "/other"),
        other,
        "nothing outside it changed"
    );
    assert_eq!(guarded(&chain, "/other/z"), Some("/other".into()));
}

#[test]
fn only_files_vacates_a_moved_guard() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    let vacate = Op::Vacate {
        paths: vec!["/docs".into()],
    };
    assert_eq!(
        run(&chain, ADA, &vacate),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(guarded(&chain, "/docs/a"), Some("/docs".into()));
}

#[test]
fn a_removed_folder_takes_every_guard_beneath_it() {
    let chain = chain();
    write(&chain, ADA, "/docs/sub/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    guard(&chain, ADA, "/docs/sub").unwrap();
    let removed = Change::Remove {
        path: "/docs".into(),
    };
    commit(&chain, ADA, vec![removed]).unwrap();
    assert_eq!(guarded(&chain, "/docs/sub/a"), None);
    assert_eq!(record(&chain, "/docs"), None);
    assert_eq!(record(&chain, "/docs/sub"), None);
}

#[test]
fn a_file_beneath_a_chat_message_is_its_uploaders() {
    let chain = chain();
    write(&chain, ADA, "/chat/general/m1/pic.png").unwrap();
    let owned = record(&chain, "/chat/general/m1/pic.png").expect("the upload claimed its guard");
    assert_eq!(owned.owner, ownership::Party::Account(1));
    assert_eq!(owned.kind.as_deref(), Some("files.path"));
}

fn taken_out_by(program: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(TAKEN_OUT_BY.to_owned(), program.to_owned())])
}

#[test]
fn a_file_beneath_a_chat_message_is_also_the_programs_its_uploader_named_to_take_it_out() {
    let chain = chain();
    chain.register("talk", 902);
    let one = "/chat/general/m1/pic.png";
    let two = "/chat/at/@pages/page/1/m2/pic.png";
    for path in [one, two] {
        write_with(&chain, ADA, path, taken_out_by("talk")).unwrap();
        let owned = record(&chain, path).expect("the upload is recorded");
        assert_eq!(owned.owner, ownership::Party::Account(1));
        assert_eq!(owned.kind.as_deref(), Some("files.path"));
        assert_eq!(guarded(&chain, path).as_deref(), Some(path));
    }
    let talk = ownership::Party::Program("talk".into());
    let written = policy(&chain, one);
    assert_eq!(written.owner, ownership::Party::Account(1));
    assert_eq!(written.write, ownership::Writers::Listed(vec![talk]));
    assert_eq!(written.name, ownership::APPS_POLICY);
    assert_eq!(
        written.id,
        policy(&chain, two).id,
        "one policy, not one a file"
    );
    assert_eq!(write(&chain, BO, one).unwrap_err(), code::UNAUTHORIZED);

    let Reply::Head(Some(head)) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let out = Op::Commit {
        base: Some(head.id),
        message: "the message is gone".into(),
        changes: vec![Change::Remove { path: one.into() }],
    };
    let talk = Origin::Program("talk".into());
    chain.submit(talk, PROGRAM, &out).unwrap();
    assert_eq!(record(&chain, one), None);
    assert!(record(&chain, two).is_some());
    write(&chain, ADA, two).unwrap();
}

#[test]
fn a_name_no_program_can_have_lets_nobody_in() {
    let chain = chain();
    let path = "/chat/general/m1/pic.png";
    write_with(&chain, ADA, path, taken_out_by("no program")).unwrap();
    assert_eq!(policy_name(&chain, path), ownership::ONLY_ME);
}

#[test]
fn whom_a_file_names_to_take_it_out_changes_nothing_outside_a_programs_root() {
    let chain = chain();
    write_with(&chain, ADA, "/docs/a", taken_out_by("talk")).unwrap();
    assert_eq!(record(&chain, "/docs/a"), None);
    write(&chain, BO, "/docs/a").unwrap();
}

#[test]
fn a_folder_someone_elses_file_made_beneath_a_programs_root_takes_everyones_files() {
    let chain = chain();
    write(&chain, ADA, "/chat/at/@pages/page/1/m1/pic.png").unwrap();
    write(&chain, BO, "/chat/at/@pages/page/1/m2/pic.png").unwrap();
    let over = write(&chain, BO, "/chat/at/@pages/page/1/m1/pic.png");
    assert_eq!(over.unwrap_err(), code::UNAUTHORIZED);
}

#[test]
fn a_file_or_link_put_over_a_guarded_folder_answers_to_every_guard_beneath_it() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs/a").unwrap();
    only_me(&chain, ADA, "/docs/a");
    assert_eq!(
        write(&chain, BO, "/docs"),
        Err(code::UNAUTHORIZED.to_string()),
        "a file over /docs would drop ada's guarded /docs/a"
    );
    let linked = Change::Symlink {
        path: "/docs".into(),
        target: "/elsewhere".into(),
    };
    assert_eq!(
        commit(&chain, BO, vec![linked]),
        Err(code::UNAUTHORIZED.to_string())
    );
    assert_eq!(guarded(&chain, "/docs/a"), Some("/docs/a".into()));
    assert_eq!(
        write(&chain, ADA, "/docs"),
        Ok(()),
        "its owner may replace it"
    );
    assert_eq!(
        guarded(&chain, "/docs/a"),
        None,
        "the guard went with what it guarded"
    );
}

#[test]
fn a_guard_made_in_a_commit_goes_with_the_folder_that_commit_then_puts_something_over() {
    let chain = chain();
    let folder = "/chat/room/7/set";
    let inner = format!("{folder}/a");
    let chunk = chain.put_blob(CHUNK, ADA.to_vec()).unwrap();
    let put = Change::Put {
        path: inner.clone(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: ADA.len() as u64,
            chunks: vec![chunk],
        },
    };
    let over = Change::Symlink {
        path: folder.into(),
        target: "/shared".into(),
    };
    commit(&chain, ADA, vec![put, over]).unwrap();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let guarded: Vec<String> = (GUARDED.all(&ctx).unwrap().into_iter())
        .map(|(path, _)| path)
        .collect();
    assert_eq!(guarded, [folder]);
}

#[test]
fn a_commit_rewrites_the_guard_over_its_paths_once_however_many_they_are() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs").unwrap();
    let link = |n: usize| Change::Symlink {
        path: format!("/docs/deep/{n}"),
        target: "/docs/a".into(),
    };
    let refused = commit(&chain, BO, (0..20).map(link).collect());
    assert_eq!(refused, Err(code::UNAUTHORIZED.to_string()));
    commit(&chain, ADA, (0..20).map(link).collect()).unwrap();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let row = GUARDED.get(&ctx, &"/docs".to_owned()).unwrap();
    assert_eq!(row.map(|row| row.rev), Some(1));
}

#[test]
fn a_move_that_carries_guards_goes_in_a_commit_of_its_own() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    guard(&chain, ADA, "/docs/a").unwrap();
    only_me(&chain, ADA, "/docs/a");
    let moved = || Change::Move {
        from: "/docs".into(),
        to: "/kept".into(),
    };
    let chunk = chain.put_blob(CHUNK, ADA.to_vec()).unwrap();
    let written = Change::Put {
        path: "/kept/b".into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: ADA.len() as u64,
            chunks: vec![chunk],
        },
    };
    assert_eq!(
        commit(&chain, ADA, vec![moved(), written]),
        Err(code::WRONG_STATE.to_string()),
        "the guards' records move only once the commit ends"
    );
    assert_eq!(guarded(&chain, "/docs/a"), Some("/docs/a".into()));
    assert_eq!(commit(&chain, ADA, vec![moved()]), Ok(()));
    assert_eq!(guarded(&chain, "/kept/a"), Some("/kept/a".into()));
    assert!(record(&chain, "/kept/a").is_some());
}

#[test]
fn owner_names_who_alone_may_guard_a_path() {
    let chain = chain();
    write(&chain, ADA, "/shared/ada.txt").unwrap();
    let owner = |path: &str| {
        let asked = Query::Owner { path: path.into() };
        let Reply::Owner(owner) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Owner answers a path");
        };
        owner
    };
    assert_eq!(owner("/shared/ada.txt"), Some(::program::Party::Account(1)));
    assert_eq!(owner("/home/bo"), Some(::program::Party::Account(2)));
    assert_eq!(owner("/shared/nobody.txt"), None);
}

#[test]
fn a_guarded_folder_moves_where_no_program_fills_the_access_role() {
    let unbound: ::program::Roles = ::program::MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let mut chain = MockChain::founded(unbound);
    chain.seat::<Files>(PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<Roster>(programs::PROGRAM);
    chain.register(PROGRAM, 900);
    for (key, number, name) in [(ADA, 1, "ada"), (BO, 2, "bo")] {
        chain.hold(key, number);
        chain.profile(profile(number, name));
    }
    write(&chain, ADA, "/docs/sub/a").unwrap();
    guard(&chain, ADA, "/docs/sub").unwrap();
    let strict = only_me(&chain, ADA, "/docs/sub");
    let moved = Change::Move {
        from: "/docs".into(),
        to: "/moved".into(),
    };
    commit(&chain, ADA, vec![moved]).unwrap();
    let landed = record(&chain, "/moved/sub").expect("the record moved with its path");
    assert_eq!(landed.policy, strict);
    assert_eq!(guarded(&chain, "/moved/sub/a"), Some("/moved/sub".into()));
    assert_eq!(
        write(&chain, BO, "/moved/sub/b"),
        Err(code::UNAUTHORIZED.to_string())
    );
}

#[test]
fn a_failed_frame_restores_content_lines_and_the_readable_head() {
    let chain = chain();
    write(&chain, ADA, "/shared/a").unwrap();
    let before = chain.host(PROGRAM).borrow().lines.clone();
    assert_eq!(
        commit(
            &chain,
            ADA,
            vec![
                Change::Remove {
                    path: "/shared/a".into()
                },
                Change::Remove {
                    path: "/shared/missing".into()
                },
            ]
        ),
        Err(code::NOT_FOUND.into())
    );
    assert_eq!(chain.host(PROGRAM).borrow().lines, before);
    let Reply::Contents(contents) = chain
        .query(
            PROGRAM,
            &Query::Read {
                path: "/shared/a".into(),
                at: None,
                offset: 0,
                len: 3,
            },
        )
        .unwrap()
    else {
        panic!("contents");
    };
    assert_eq!(contents.bytes, ADA);
}

#[test]
fn ownership_knows_a_guarded_path_by_the_key_it_always_had() {
    assert_eq!(guard_key("/docs"), b"guarded//docs\0\0");
}

#[test]
#[allow(deprecated)]
fn recording_owners_by_hand_is_refused_as_a_guard_has_its_own_from_the_start() {
    let adopt = Op::AdoptOwners {
        kind: "files.path".into(),
        after: None,
        limit: 10,
    };
    let refused = chain().submit(signed(BO), PROGRAM, &adopt).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("on record as it is made"));
}

#[test]
fn a_path_with_an_owner_is_named_by_its_key_and_opens_there() {
    let ctx = MockHost::default().query(MockHost::env(PROGRAM));
    let named = |key: Vec<u8>| {
        let what = resource_trait::What::Item { key };
        <Files as resource_trait::Resources>::describe(&ctx, what).unwrap()
    };
    let label = named(guard_key("/shared/docs/a.md"))
        .unwrap()
        .label
        .unwrap();
    assert_eq!(label.title, "/shared/docs/a.md");
    assert_eq!(label.path, ["shared", "docs", "a.md"]);
    assert_eq!(named(b"else".to_vec()), None);
}
