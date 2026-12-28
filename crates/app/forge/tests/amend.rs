//! One change edited by two at once: each sends what they changed of the change they both read, and
//! forge puts it into what stands by then.

use crate::common;
use common::story::*;
use common::*;
use forge::{OpReply, Rewrite};

const ADA: Principal = Principal::Account(2);
const JESS: Principal = Principal::Account(4);

fn opened() -> (Rig, u64) {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let output = rig.execute(&story.open("Bread")).unwrap();
    let OpReply::Change { n, .. } = abi::decode(&output).unwrap() else {
        panic!()
    };
    (rig, n)
}

fn record(rig: &Rig, n: u64) -> forge::Change {
    let reply = abi::decode(&rig.query(&change(n)).unwrap()).unwrap();
    let Reply::Change { change, .. } = reply else {
        panic!()
    };
    change
}

struct Written<'a> {
    title: Option<&'a str>,
    body: Option<(&'a str, &'a str)>,
    add: &'a [Principal],
    remove: &'a [Principal],
}

const NOTHING: Written<'static> = Written {
    title: None,
    body: None,
    add: &[],
    remove: &[],
};

fn amend(n: u64, written: Written<'_>) -> Op {
    Op::ChangeAmend {
        repo: REPO.into(),
        n,
        title: written.title.map(str::to_owned),
        body: written.body.map(|(over, text)| Rewrite {
            over: over.into(),
            text: text.into(),
        }),
        add: written.add.to_vec(),
        remove: written.remove.to_vec(),
    }
}

fn written(n: u64, over: &str, text: &str) -> Op {
    let written = Written {
        body: Some((over, text)),
        ..NOTHING
    };
    amend(n, written)
}

#[test]
fn a_body_written_over_an_older_one_goes_into_the_one_that_stands() {
    let (mut rig, n) = opened();
    let read = record(&rig, n).body;
    let began = "Rye bread.\nTwo loaves.";
    rig.execute(&written(n, &read, began)).unwrap();
    let theirs = "Rye bread.\nThree loaves.\nBy noon.";
    rig.execute(&written(n, began, theirs)).unwrap();
    let mine = "Spelt bread.\nTwo loaves.";
    rig.execute(&written(n, began, mine)).unwrap();
    let both = "Spelt bread.\nThree loaves.\nBy noon.";
    assert_eq!(record(&rig, n).body, both);
}

#[test]
fn words_both_changed_stand_as_each_wrote_them_in_the_order_they_landed() {
    let (mut rig, n) = opened();
    let read = record(&rig, n).body;
    let began = "Two loaves by noon.";
    rig.execute(&written(n, &read, began)).unwrap();
    rig.execute(&written(n, began, "Three loaves by noon."))
        .unwrap();
    let mine = written(n, began, "Four loaves by noon.");
    rig.execute(&mine).unwrap();
    assert_eq!(record(&rig, n).body, "Three Four loaves by noon.");
}

#[test]
fn a_title_and_the_reviewers_asked_by_one_stand_beside_what_the_other_changed() {
    let (mut rig, n) = opened();
    let body = record(&rig, n).body;
    let asked = Written {
        add: &[ADA],
        ..NOTHING
    };
    rig.execute(&amend(n, asked)).unwrap();
    let also_asked = Written {
        title: Some("Rye bread"),
        add: &[JESS],
        ..NOTHING
    };
    rig.execute(&amend(n, also_asked)).unwrap();
    let rewritten = Written {
        body: Some((&body, "Rye.")),
        remove: &[ADA],
        ..NOTHING
    };
    rig.execute(&amend(n, rewritten)).unwrap();
    let stands = record(&rig, n);
    assert_eq!(stands.title, "Rye bread");
    assert_eq!(stands.body, "Rye.");
    assert_eq!(stands.reviewers, [JESS]);
}

#[test]
fn what_already_stands_is_left_as_it_is() {
    let (mut rig, n) = opened();
    let opened = record(&rig, n);
    let set = Written {
        body: Some((&opened.body, "Rye.")),
        ..NOTHING
    };
    rig.execute(&amend(n, set)).unwrap();
    let before = record(&rig, n);
    let same = Written {
        title: Some(&opened.title),
        body: Some(("another", "Rye.")),
        add: &[ADA],
        remove: &[JESS],
    };
    rig.execute(&amend(n, same)).unwrap();
    assert_eq!(
        record(&rig, n),
        before,
        "nothing is written, not when it was updated"
    );
}

#[test]
fn an_edit_that_asks_for_no_change_is_refused() {
    let (mut rig, n) = opened();
    let body = record(&rig, n).body;
    for asked in [amend(n, NOTHING), written(n, &body, &body)] {
        let refused = rig.refused(&asked);
        assert_eq!(refused.code, "invalid_input", "{refused}");
        assert!(
            refused.message.contains("add names who is to review it"),
            "{refused}"
        );
    }
}
