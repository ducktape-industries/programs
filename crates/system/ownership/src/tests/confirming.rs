//! What the card says of an op before it goes: who can change what, each by name.
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::*;

const NOTES: &[u8] = b"guarded//home/ada/notes.md\0\0";

fn said(chain: &MockChain, op: &Op) -> Words {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let sending = Sending {
        op: abi::encode(op),
        by: Some(1),
        once_approved: false,
        block_time: None,
    };
    let said = Ownership::words(&ctx, sending).unwrap();
    in_language(&said, "en").unwrap().clone()
}

fn rows(words: &Words) -> Vec<(&str, &str)> {
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    facts.collect()
}

fn relinks(policy: PolicyId) -> Op {
    Op::Relink {
        program: "notes".into(),
        key: NOTES.to_vec(),
        policy,
    }
}

#[test]
fn a_thing_put_under_a_policy_says_whom_that_lets_change_it() {
    let chain = chain();
    let policy = made(&chain, "ada", "Mine", Writers::Listed(vec![BOB]));
    let words = said(&chain, &relinks(policy));
    let title = "Another list says who can change /home/ada/notes.md from now on";
    assert_eq!(words.title, title);
    assert_eq!(
        rows(&words),
        [
            ("Can change it", "account 1 and account 2"),
            ("Kept in", "notes · guarded"),
        ]
    );
}

#[test]
fn a_policy_still_to_be_made_is_the_new_list_whatever_number_stands_for_it() {
    let chain = chain();
    let words = said(&chain, &relinks(0));
    assert_eq!(words, said(&chain, &relinks(PolicyId::MAX)));
    let title = "The new list says who can change /home/ada/notes.md from now on";
    assert_eq!(words.title, title);
}

#[test]
fn whoever_comes_and_goes_is_named() {
    let chain = chain();
    let words = said(
        &chain,
        &Op::AmendItem {
            program: "notes".into(),
            key: NOTES.to_vec(),
            name: "Notes".into(),
            add: vec![BOB],
            remove: vec![Party::Vote],
            like: None,
        },
    );
    assert_eq!(words.title, "Who can change /home/ada/notes.md changes");
    assert_eq!(
        rows(&words),
        [
            ("Added", "account 2"),
            ("Removed", "whoever approves changes here"),
            ("Kept in", "notes · guarded"),
        ]
    );
}

#[test]
fn whom_a_thing_is_written_by_reads_as_the_older_ops_do() {
    let chain = chain();
    let lets = |to| Op::LetWrite {
        program: "notes".into(),
        key: NOTES.to_vec(),
        name: "Notes".into(),
        to,
        like: None,
    };
    let sets = Op::SetItem {
        program: "notes".into(),
        key: NOTES.to_vec(),
        name: "Notes".into(),
        write: Writers::Listed(vec![BOB]),
        like: None,
    };
    let amends = Op::AmendItem {
        program: "notes".into(),
        key: NOTES.to_vec(),
        name: "Notes".into(),
        add: vec![BOB],
        remove: Vec::new(),
        like: None,
    };
    let whole = lets(Letting::Whole(Writers::Listed(vec![BOB])));
    assert_eq!(said(&chain, &whole), said(&chain, &sets));
    let amended = lets(Letting::Amended {
        add: vec![BOB],
        remove: Vec::new(),
    });
    assert_eq!(said(&chain, &amended), said(&chain, &amends));
}

#[test]
fn a_key_nobody_can_read_leaves_the_fields_on_the_card() {
    let chain = chain();
    let words = said(
        &chain,
        &Op::Transfer {
            program: "notes".into(),
            key: vec![0, 1, 2],
            to: BOB,
        },
    );
    assert!(!words.is_whole);
}

#[test]
fn a_list_goes_by_its_name_of_now_and_the_new_one_stands_beside_it() {
    let chain = chain();
    let policy = made(&chain, "ada", "Mine", Writers::Owner);
    let renames = Op::Amend {
        policy,
        name: Some("Ours".into()),
        add: Vec::new(),
        remove: Vec::new(),
    };
    let edits = |write| Op::Edit {
        policy,
        name: "Ours".into(),
        write,
    };
    for op in [renames, edits(Writers::Owner)] {
        let words = said(&chain, &op);
        assert_eq!(words.title, "The list Mine gets another name");
        assert_eq!(rows(&words)[0], ("New name", "Ours"));
    }
    let words = said(&chain, &edits(Writers::Anyone));
    assert_eq!(words.title, "Who can change everything under Mine changes");
    let both = [("New name", "Ours"), ("Can change it", "anyone here")];
    assert_eq!(rows(&words), both);
}

#[test]
fn a_group_stands_with_its_number_since_two_may_have_one_name() {
    let chain = chain();
    let make = Op::CreateGroup {
        name: "Core".into(),
        manager: Party::Account(1),
        members: vec![1],
    };
    act(&chain, "ada", &make).unwrap();
    let [first, second] = [1, 2].map(|group| said(&chain, &Op::NameOwners { group }).title);
    assert_ne!(first, second);
    assert!(first.contains("Core (group #1)"), "{first}");
}
