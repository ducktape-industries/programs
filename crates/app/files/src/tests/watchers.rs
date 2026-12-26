//! Announcements: each commit is announced at the subscriptions role once, at the duck:// path of
//! every path it names, with the commit's row, to those who read it; a watch kept from before is told
//! until it is dropped.
use ::program::{MessageId, Outcome, invalid};
use store::ends::{LinkEnds, WaitEnd};
use subscriptions_contract::{Announced, Op as Subscribing};

use super::*;

const SUBSCRIPTIONS: &str = "subscriptions";

fn harness() -> Env {
    MockHost::env(PROGRAM).from_program("harness", Some(9))
}

fn announcing() -> Env {
    announcing_as(ada())
}

fn at(path: &[&str]) -> String {
    ducklink::path(PROGRAM, path).unwrap()
}

pub(super) fn announcing_as(env: Env) -> Env {
    Env {
        roles: MockHost::roles_with(subscriptions_contract::ROLE, SUBSCRIPTIONS),
        ..env
    }
}

fn announced(host: &MockHost) -> Vec<Announced> {
    let told = announced_to(host).into_iter();
    told.map(|(announced, _)| announced).collect()
}

pub(super) fn announced_to(host: &MockHost) -> Vec<(Announced, Option<Vec<u64>>)> {
    host.take_emissions()
        .into_iter()
        .filter(|told| told.target == SUBSCRIPTIONS)
        .map(|told| match abi::decode(&told.payload).unwrap() {
            Subscribing::Announce(announced) => (announced, None),
            Subscribing::AnnounceTo { announced, readers } => (announced, Some(readers)),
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
fn a_commit_names_what_it_leaves_to_open_first_and_one_that_leaves_nothing_is_told_to_no_reader() {
    let host = host();
    let old = vec![put(&host, "/shared/a.txt", "a")];
    let base = commit(&host, ada(), None, old).unwrap();
    host.take_emissions();
    let gone = Change::Remove {
        path: "/shared/a.txt".into(),
    };
    let changes = vec![gone, put(&host, "/shared/b.txt", "b")];
    let base = commit(&host, announcing(), Some(base), changes).unwrap();
    let [(replaced, readers)] = announced_to(&host).try_into().expect("one commit");
    let paths = [at(&["shared", "b.txt"]), at(&["shared", "a.txt"])];
    assert_eq!((replaced.addresses, readers), (paths.to_vec(), None));

    let gone = Change::Remove {
        path: "/shared/b.txt".into(),
    };
    commit(&host, announcing(), Some(base), vec![gone]).unwrap();
    let [(removed, readers)] = announced_to(&host).try_into().expect("one commit");
    assert_eq!(removed.addresses, [at(&["shared", "b.txt"])]);
    assert_eq!(readers, Some(Vec::new()));
}

#[test]
fn a_file_put_for_a_message_is_told_to_no_reader_since_the_message_says_it() {
    let host = host();
    host.take_emissions();
    let mut photo = put(&host, "/chat/dm-1-2/message-1/photo.png", "a photo");
    let Change::Put { meta, .. } = &mut photo else {
        panic!("a put");
    };
    meta.insert(crate::PUT_FOR.into(), "message-1".into());
    commit(&host, announcing(), None, vec![photo]).unwrap();
    let [(announced, readers)] = announced_to(&host).try_into().expect("one commit");
    let path = ["chat", "dm-1-2", "message-1", "photo.png"];
    assert_eq!(announced.addresses, [at(&path)]);
    assert_eq!(readers, Some(Vec::new()));
}

#[test]
fn a_commit_ends_a_wait_on_any_path_it_may_name_one_not_there_yet_too() {
    let host = host();
    let end = |path: &[&str]| {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![path.iter().map(|part| (*part).to_owned()).collect()],
            page: PageRequest::default(),
        });
        let Ok(Reply::LinkEnds(mut page)) = ask(&host, asked) else {
            panic!("what ends a wait at {path:?}");
        };
        page.items.remove(0).1.map(|end| end.read().unwrap())
    };
    commit(&host, ada(), None, vec![put(&host, "/shared/a.txt", "a")]).unwrap();
    let paths: [&[&str]; 4] = [
        &[],
        &["shared"],
        &["shared", "a.txt"],
        &["shared", "jobs", "not-there-yet"],
    ];
    for path in paths {
        assert_eq!(end(path), Some(WaitEnd::Comes), "{path:?}");
    }
    for path in [&["shared", ".."][..], &["shared", ""]] {
        assert_eq!(end(path), None, "{path:?}");
    }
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

#[test]
fn a_rename_moves_the_watch_a_program_kept_from_before() {
    let host = host();
    for (program, deliver) in [("harness", 26), ("wake", 7)] {
        let watcher = program.to_owned();
        crate::state::WATCHERS.put(&host.exec(ada()), &watcher, &vec![deliver]);
    }
    host.attempt(|| Files::renamed(&host.exec(ada()), "wake", "o/wake"))
        .unwrap();
    let watchers = crate::state::WATCHERS.all(&host.exec(ada())).unwrap();
    let moved = [
        ("harness".to_owned(), vec![26]),
        ("o/wake".to_owned(), vec![7]),
    ];
    assert_eq!(watchers, moved);
}

#[test]
fn a_watch_kept_from_before_is_told_each_commit_after_an_upgrade_until_its_program_drops_it() {
    let host = host();
    let kept = "harness".to_owned();
    crate::state::WATCHERS.put(&host.exec(ada()), &kept, &vec![26]);
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    let told = |path: &str| -> Vec<Vec<u8>> {
        host.take_emissions();
        commit(&host, ada(), None, vec![put(&host, path, "a")]).unwrap();
        let sent = host.take_emissions().into_iter();
        let to_it = sent.filter(|told| told.target == "harness");
        to_it.map(|told| told.payload).collect()
    };
    let heard = told("/shared/a.txt");
    let row = abi::encode(&head_row(&host));
    assert_eq!(heard, [[vec![26], row].concat()]);
    let by_a_person = refused(&host, ada(), Op::DropWatch);
    assert_eq!(by_a_person.code, code::UNAUTHORIZED);
    host.attempt(|| Files::execute(&host.exec(harness()), Op::DropWatch))
        .unwrap();
    assert!(told("/shared/b.txt").is_empty());
}
