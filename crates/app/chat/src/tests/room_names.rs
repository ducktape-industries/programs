//! The names a network's rooms take: set by the vote or chat's name holder, met by every room a
//! person opens or renames, and never asked of a room in a program's own namespace.
use ::program::{Env, MockHost, Origin, code};

use super::*;

const NAMED: [&str; 3] = ["jobs/j-*", "draft/*", "general"];

fn held_by(holder: u64) -> Chat {
    let chat = Chat::default();
    chat.store.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_: Env, _: &[u8]| {
            let holder = Some(programs::Holder::Accounts(vec![holder]));
            Ok(abi::encode(&programs::Reply::Owner { height: 0, holder }))
        }),
    );
    chat
}

fn opening(id: &str, name: &str) -> Op {
    Op::CreateChannel {
        channel_id: id.into(),
        name: name.into(),
        post_policy: PostPolicy::Open,
    }
}

fn naming(patterns: &[&str]) -> Op {
    Op::SetRoomNames {
        patterns: patterns.iter().map(|pattern| pattern.to_string()).collect(),
    }
}

fn renaming(id: &str, name: &str) -> Op {
    Op::RenameChannel {
        channel_id: id.into(),
        name: name.into(),
    }
}

#[test]
fn with_no_names_set_a_room_takes_any_name() {
    let mut chat = Chat::default();
    chat.ok(&ADA, opening("draft-x", "draft-x"));
}

#[test]
fn a_name_no_pattern_matches_is_refused_and_one_that_matches_opens() {
    let mut chat = held_by(1);
    chat.ok(&ADA, naming(&NAMED));
    let refused = chat.refused(&BO, opening("draft-x", "draft-x"));
    assert_eq!(refused, code::INVALID_INPUT);
    for (id, name) in [
        ("draft-x", "draft/x"),
        ("j-766", "jobs/j-766 · Room names"),
        ("general", "general"),
    ] {
        chat.ok(&BO, opening(id, name));
    }
}

#[test]
fn a_rename_meets_the_names_too() {
    let mut chat = held_by(1);
    chat.ok(&ADA, opening("general", "general"));
    chat.ok(&ADA, naming(&NAMED));
    let refused = chat.refused(&ADA, renaming("general", "draft-general"));
    assert_eq!(refused, code::INVALID_INPUT);
    chat.ok(&ADA, renaming("general", "draft/general"));
}

#[test]
fn a_room_in_a_programs_own_namespace_is_named_by_that_program() {
    let mut chat = held_by(1);
    chat.ok(&ADA, naming(&NAMED));
    chat.ok(&FORGE, opening("forge:app:1", "pr/app#1 a change"));
    chat.ok(&FORGE, renaming("forge:app:1", "pr/app#1 retitled"));
}

#[test]
fn only_an_account_holding_chats_name_or_the_vote_sets_the_names() {
    let mut chat = held_by(1);
    assert_eq!(chat.refused(&BO, naming(&NAMED)), code::UNAUTHORIZED);
    chat.ok(&BO, opening("draft-x", "draft-x"));
    chat.ok(&ADA, naming(&NAMED));
    chat.ok(&ADA, naming(&[]));
    chat.ok(&BO, opening("anything", "anything goes"));
}

#[test]
fn the_validators_vote_sets_the_names_without_asking_for_a_holder() {
    let mut chat = Chat::default();
    chat.height += 1;
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let ctx = chat
        .store
        .exec(chat.env(vote, Some(Principal::Account(904))));
    crate::Chat::execute(&ctx, naming(&NAMED)).unwrap();
    let refused = chat.refused(&ADA, opening("draft-x", "draft-x"));
    assert_eq!(refused, code::INVALID_INPUT);
}

#[test]
fn a_star_stands_for_any_run_of_characters() {
    let cases = [
        ("draft/*", "draft/x", true),
        ("draft/*", "draft/", true),
        ("draft/*", "draft-x", false),
        ("general", "general", true),
        ("general", "general2", false),
        ("jobs/j-*", "jobs/j-766 · Room names", true),
        ("*/all", "engineering/all", true),
        ("*", "", true),
        ("a*a", "a", false),
        ("a*b*c", "a-b-c", true),
        ("a*b*c", "acb", false),
    ];
    for (pattern, name, matched) in cases {
        let found = crate::room_names::matches(pattern, name);
        assert_eq!(found, matched, "{pattern} against {name}");
    }
}
