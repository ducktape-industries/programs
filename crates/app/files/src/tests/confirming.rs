//! What the card says of an op before it goes: which files change and how, whichever way the op is sent.
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::*;

fn said(host: &MockHost, op: Vec<u8>) -> Words {
    let sending = Sending {
        op,
        by: None,
        once_approved: false,
        block_time: None,
    };
    let said = Files::words(&host.query(MockHost::env(PROGRAM)), sending).unwrap();
    in_language(&said, "en").unwrap().clone()
}

fn commits(changes: Vec<Change>) -> Vec<u8> {
    abi::encode(&Op::Commit {
        base: None,
        message: "work".into(),
        changes,
    })
}

#[test]
fn a_file_that_stands_changes_and_another_is_made() {
    let host = host();
    let op = commits(vec![put(&host, "/shared/a", "a")]);
    let words = said(&host, op.clone());
    assert_eq!(words.title, "Makes /shared/a");
    assert_eq!(words.facts[0].value, "work");
    commit(&host, ada(), None, vec![put(&host, "/shared/a", "a")]).unwrap();
    assert_eq!(said(&host, op).title, "Changes /shared/a");
}

#[test]
fn several_changes_have_a_row_each() {
    let host = host();
    let removes = Change::Remove {
        path: "/shared/b".into(),
    };
    let words = said(&host, commits(vec![put(&host, "/shared/a", "a"), removes]));
    assert_eq!(words.title, "2 changes to files");
    let rows = words.facts.iter();
    let rows = rows.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    assert_eq!(
        rows.collect::<Vec<_>>(),
        [
            ("/shared/a", "is new"),
            ("/shared/b", "is deleted"),
            ("Note", "work")
        ]
    );
}

#[test]
fn an_op_by_the_files_trait_reads_as_files_own_does() {
    let host = host();
    let path = || "/shared/a".to_owned();
    let asked = files_trait::Op::Commit(files_trait::Commit {
        base: None,
        message: String::new(),
        changes: vec![files_trait::Change::Keep { path: path() }],
    });
    let sent = ::program::within::Sealed::of::<files_trait::Op>(&asked);
    let words = said(&host, sent.bytes());
    assert_eq!(words, said(&host, abi::encode(&Op::Guard { path: path() })));
    assert_eq!(
        words.title,
        "You decide who can change /shared/a from now on"
    );
}

#[test]
fn a_guard_that_comes_with_a_change_has_a_row_of_its_own() {
    let host = host();
    let path = || "/shared/a".to_owned();
    let changes = vec![
        files_trait::Change::Remove { path: path() },
        files_trait::Change::Keep { path: path() },
    ];
    let asked = files_trait::Op::Commit(files_trait::Commit {
        base: None,
        message: String::new(),
        changes,
    });
    let sent = ::program::within::Sealed::of::<files_trait::Op>(&asked);
    let words = said(&host, sent.bytes());
    assert_eq!(words.title, "2 changes to files");
    let rows = words.facts.iter().map(|fact| fact.value.as_str());
    let rows: Vec<&str> = rows.collect();
    assert_eq!(rows, ["is deleted", "you decide who can change it"]);
}

#[test]
fn who_can_change_a_path_is_said_as_its_guards_stand() {
    let host = host();
    let path = || "/shared/plans/a".to_owned();
    let title = |op: Op| said(&host, abi::encode(&op)).title;
    let guards = |path: &str| {
        let row = crate::state::PathGuard { rev: 0 };
        crate::state::GUARDED.put(&host.exec(ada()), &path.to_owned(), &row);
    };
    let unguard = || title(Op::Unguard { path: path() });
    let anyone = "Anyone here can change /shared/plans/a from now on";
    assert_eq!(unguard(), anyone);
    guards("/shared/plans");
    let whoever = "Whoever can change /shared/plans can change /shared/plans/a too from now on";
    assert_eq!(unguard(), whoever);
    guards(&path());
    assert_eq!(unguard(), whoever);
    let stays = "Who can change /shared/plans/a stays as it is";
    assert_eq!(title(Op::Guard { path: path() }), stays);
}

#[test]
fn a_link_names_where_it_leads() {
    let host = host();
    let links = Change::Symlink {
        path: "/shared/now".into(),
        target: "/shared/plans/b".into(),
    };
    let words = said(&host, commits(vec![links]));
    let title = "/shared/now leads to /shared/plans/b from now on";
    assert_eq!(words.title, title);
}
