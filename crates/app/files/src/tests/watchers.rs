//! Announcements: each commit is announced at the subscriptions role once, at the duck:// path of
//! every path it names, with the commit's row; a watch kept from before is only dropped, never told.
use ::program::{MessageId, Outcome, invalid};
use programs_contract::mock::Renamer;
use subscriptions_contract::{Announced, Op as Subscribing};

use super::*;

const SUBSCRIPTIONS: &str = "subscriptions";

fn harness() -> Env {
    MockHost::env(PROGRAM).from_program("harness", Some(9))
}

fn announcing() -> Env {
    Env {
        roles: MockHost::roles_with(subscriptions_contract::ROLE, SUBSCRIPTIONS),
        ..ada()
    }
}

fn announced(host: &MockHost) -> Vec<Announced> {
    host.take_emissions()
        .into_iter()
        .filter(|told| told.target == SUBSCRIPTIONS)
        .map(|told| match abi::decode(&told.payload).unwrap() {
            Subscribing::Announce(announced) => announced,
            other => panic!("files only announces: {other:?}"),
        })
        .collect()
}

fn head_row(host: &MockHost) -> SnapshotRow {
    let Reply::Head(Some(row)) = ask(host, Query::Head).unwrap() else {
        panic!("files holds a head")
    };
    row
}

#[test]
fn a_commit_is_announced_once_at_every_path_it_names_with_the_commit_row() {
    let host = host();
    host.take_emissions();
    let changes = vec![
        put(&host, "/shared/a.txt", "a"),
        put(&host, "/shared/b.txt", "b"),
    ];
    let id = commit(&host, announcing(), None, changes).unwrap();
    let row = head_row(&host);
    assert_eq!(row.id, id);
    let [heard]: [Announced; 1] = announced(&host)
        .try_into()
        .expect("a commit is announced once");
    for path in [["shared", "a.txt"], ["shared", "b.txt"]] {
        let address = ducklink::path(PROGRAM, &path).unwrap();
        assert!(heard.addresses.contains(&address), "{address} is named");
    }
    assert_eq!(heard.kind, "changed");
    assert!(heard.settles, "a commit ends a wait on its paths");
    assert_eq!(heard.event, abi::encode(&row));
    let id = MessageId {
        program: PROGRAM.into(),
        seq: 1,
    };
    let rejected = Outcome::Rejected(invalid("the role refused it"));
    Files::reply(&host.exec(ada()), &id, &rejected).unwrap();
}

#[test]
fn nothing_is_announced_where_no_program_fills_the_role() {
    let host = host();
    host.take_emissions();
    commit(&host, ada(), None, vec![put(&host, "/shared/a.txt", "a")]).unwrap();
    assert!(announced(&host).is_empty());
}

#[test]
fn a_watch_with_a_deliver_is_refused_and_an_empty_one_drops_a_watch_kept_from_before() {
    let host = host();
    let kept = refused(&host, harness(), Op::Watch { deliver: vec![26] });
    assert_eq!(kept.code, code::INVALID_INPUT);
    let watcher = "harness".to_owned();
    crate::state::WATCHERS.put(&host.exec(ada()), &watcher, &vec![26]);
    let stop = Op::Watch {
        deliver: Vec::new(),
    };
    host.attempt(|| Files::execute(&host.exec(harness()), stop))
        .unwrap();
    assert!(
        crate::state::WATCHERS
            .all(&host.exec(ada()))
            .unwrap()
            .is_empty()
    );
}

fn migrate(host: &MockHost, first: Option<&str>, last: Option<&str>) {
    let op = Op::Migrate {
        height: 0,
        first: first.map(str::to_owned),
        last: last.map(str::to_owned),
    };
    host.attempt(|| Files::execute(&host.exec(bo()), op))
        .unwrap();
}

#[test]
fn migrate_moves_each_renamed_watch_kept_from_before() {
    let host = host();
    for (program, deliver) in [("harness", 26), ("wake", 7), ("o/wake", 8)] {
        let watcher = program.to_owned();
        crate::state::WATCHERS.put(&host.exec(ada()), &watcher, &vec![deliver]);
    }
    let renamer = MockHost::default();
    host.sibling::<Renamer>(programs::PROGRAM, &renamer);
    let renames = vec![
        ("harness".to_owned(), "o/harness".to_owned()),
        ("wake".to_owned(), "o/wake".to_owned()),
    ];
    Renamer::execute(&renamer.exec(MockHost::env("programs")), renames).unwrap();
    migrate(&host, Some("wake"), Some("wake"));
    let watchers = |host: &MockHost| -> Vec<(String, Vec<u8>)> {
        crate::state::WATCHERS.all(&host.exec(ada())).unwrap()
    };
    assert_eq!(
        watchers(&host),
        [
            ("harness".to_owned(), vec![26]),
            ("o/wake".to_owned(), vec![8])
        ],
        "only wake is in the range, and the watch o/wake set since is kept"
    );
    migrate(&host, None, None);
    let moved = [
        ("o/harness".to_owned(), vec![26]),
        ("o/wake".to_owned(), vec![8]),
    ];
    assert_eq!(watchers(&host), moved);
    let before = host.borrow().state.clone();
    migrate(&host, None, None);
    assert_eq!(host.borrow().state, before, "a second run writes nothing");
}

#[test]
fn an_upgrade_drops_every_watch_kept_from_before() {
    let host = host();
    for program in ["harness", "wake"] {
        crate::state::WATCHERS.put(&host.exec(ada()), &program.to_owned(), &vec![7]);
    }
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    let left = crate::state::WATCHERS.all(&host.exec(ada())).unwrap();
    assert!(left.is_empty(), "{left:?}");
}
