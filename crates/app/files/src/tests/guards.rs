//! Guarded paths on a `MockChain` beside access and ownership: who guards a path, the nearest
//! guard's policy deciding each write beneath it, a guarded folder moving and going with its
//! records, and the one-time adoption of today's lists and chat attachments.
use ::program::{MockChain, Origin, Ownership, code};
use identity_contract::mock::Profiles as _;

use super::*;
use crate::state::GUARDED;

pub(super) const ADA: &[u8] = b"ada";
pub(super) const BO: &[u8] = b"bo";

pub(super) fn chain() -> MockChain {
    let mut chain = bare();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain
}

fn bare() -> MockChain {
    let mut chain = MockChain::default();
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

fn commit(chain: &MockChain, key: &[u8], changes: Vec<Change>) -> Result<(), String> {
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
fn adoption_guards_each_listed_path_and_chat_attachment_as_before() {
    let mut chain = bare();
    write(&chain, ADA, "/docs/a").unwrap();
    write(&chain, ADA, "/chat/general/m1/pic.png").unwrap();
    let set = access::Op::Set {
        program: PROGRAM.into(),
        key: "/docs/a".into(),
        list: Some(Ownership::Owner),
    };
    chain.submit(signed(ADA), "access", &set).unwrap();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let adopt = Op::AdoptOwners {
        kind: "files.path".into(),
        after: None,
        limit: 10,
    };
    let next = chain.submit(signed(BO), PROGRAM, &adopt).unwrap();
    assert_eq!(abi::decode::<Option<Vec<u8>>>(&next).unwrap(), None);
    for path in ["/docs/a", "/chat/general/m1/pic.png"] {
        let owned = record(&chain, path).expect("adopted");
        assert_eq!(owned.owner, ownership::Party::Account(1), "{path}");
        assert_eq!(policy_name(&chain, path), ownership::ONLY_ME, "{path}");
    }
    assert_eq!(guarded(&chain, "/docs/a"), Some("/docs/a".into()));
    let again = chain.submit(signed(BO), PROGRAM, &adopt).unwrap();
    assert_eq!(abi::decode::<Option<Vec<u8>>>(&again).unwrap(), None);
    assert_eq!(policy_name(&chain, "/docs/a"), ownership::ONLY_ME);
}
