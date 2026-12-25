//! Reactions: one per principal and emoji, counted on the message.
use super::*;

#[test]
fn a_reaction_counts_once_per_principal_and_knows_its_reader() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "ship it", None);
    chat.ok(&ADA, react(1, "👍", true));
    chat.ok(&BO, react(1, "👍", true));
    let twice = chat.store.borrow().state.clone();
    chat.ok(&BO, react(1, "👍", true));
    assert_eq!(
        chat.store.borrow().state,
        twice,
        "choosing it again changes nothing"
    );
    let seen_by = |viewer: Vec<Principal>| {
        let Reply::Roots(page) = chat.ask(Query::Roots {
            at: Address::of(room("general")),
            viewer,
            page: PageRequest::every(),
        }) else {
            panic!("roots answer roots");
        };
        let reaction = page.items[0].reactions[0].clone();
        (reaction.count, reaction.reacted_by_me)
    };
    assert_eq!(seen_by(vec![ADA]), (2, true));
    assert_eq!(seen_by(vec![CY]), (2, false));
}

#[test]
fn removing_a_reaction_uncounts_it_and_the_last_one_leaves() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "ship it", None);
    chat.ok(&ADA, react(1, "👍", true));
    chat.ok(&BO, react(1, "👍", true));
    chat.ok(&ADA, react(1, "👍", false));
    assert_eq!(chat.message(1).reactions[0].count, 1);
    let unchosen = chat.store.borrow().state.clone();
    chat.ok(&CY, react(1, "👍", false));
    assert_eq!(
        chat.store.borrow().state,
        unchosen,
        "dropping what was never chosen"
    );
    chat.ok(&BO, react(1, "👍", false));
    assert!(chat.message(1).reactions.is_empty());
}

#[test]
fn a_reaction_needs_an_emoji_a_standing_message_and_a_seat() {
    for on in [true, false] {
        let mut chat = Talk::with_room(Posting::Asked);
        chat.post(&ADA, "m1", "members only", None);
        chat.ok(&ADA, react(1, "👍", true));
        for bad in ["", "a/b"] {
            assert_eq!(chat.refused(&ADA, react(1, bad, on)), code::INVALID_INPUT);
        }
        assert_eq!(chat.refused(&BO, react(1, "👍", on)), code::UNAUTHORIZED);
        assert_eq!(chat.refused(&ADA, react(9, "👍", on)), code::NOT_FOUND);
        chat.archive(GENERAL, true);
        assert_eq!(chat.refused(&ADA, react(1, "👍", on)), code::WRONG_STATE);
        chat.archive(GENERAL, false);
        chat.ok(&ADA, delete(1));
        match on {
            true => assert_eq!(chat.refused(&ADA, react(1, "👍", on)), code::WRONG_STATE),
            false => chat.ok(&ADA, react(1, "👍", on)),
        }
    }
}

#[test]
fn reactors_name_who_chose_each_emoji() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "ship it", None);
    chat.post(&BO, "m2", "and this", None);
    chat.post(&BO, "m3", "nobody", None);
    chat.ok(&BO, react(1, "👍", true));
    chat.ok(&ADA, react(1, "👍", true));
    chat.ok(&CY, react(1, "🎉", true));
    chat.ok(&CY, react(2, "👀", true));
    chat.ok(&CY, react(2, "👀", false));
    chat.ok(&ADA, react(2, "👀", true));
    let Reply::Reactors(reactors) = chat.ask(Query::Reactors {
        resource: room("general"),
        seqs: vec![2, 1, 3, 2],
    }) else {
        panic!("reactors answer reactors");
    };
    let by = |seq, emoji: &str, by: Vec<Principal>| ReactedBy {
        seq,
        emoji: emoji.into(),
        by,
    };
    assert_eq!(
        reactors,
        vec![
            by(1, "🎉", vec![CY]),
            by(1, "👍", vec![ADA, BO]),
            by(2, "👀", vec![ADA]),
        ]
    );
}

fn chose(seq: u64, emoji: &str, by: Vec<Principal>, more: bool) -> crate::SomeReactors {
    crate::SomeReactors {
        seq,
        emoji: emoji.into(),
        by,
        more,
    }
}

#[test]
fn a_message_names_some_of_those_who_chose_each_emoji_and_the_rest_come_a_page_at_a_time() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&BO, "m1", "ship it", None);
    chat.post(&BO, "m2", "and this", None);
    for who in [&ADA, &BO, &CY] {
        chat.ok(who, react(1, "👍", true));
    }
    chat.ok(&CY, react(1, "🎉", true));
    chat.ok(&ADA, react(2, "👀", true));
    let Reply::SomeReactors(some) = chat.ask(Query::SomeReactors {
        resource: room("general"),
        seqs: vec![2, 1],
        each: 2,
    }) else {
        panic!("some reactors answer SomeReactors");
    };
    let expected = [
        chose(1, "🎉", vec![CY], false),
        chose(1, "👍", vec![ADA, BO], true),
        chose(2, "👀", vec![ADA], false),
    ];
    assert_eq!(some, expected);
    let page = |after| Query::ReactorsOf {
        resource: room("general"),
        seq: 1,
        emoji: "👍".into(),
        page: PageRequest {
            after,
            limit: Some(2),
        },
    };
    let Reply::ReactorsOf(first) = chat.ask(page(None)) else {
        panic!("an emoji's reactors answer ReactorsOf");
    };
    assert_eq!(first.items, [ADA, BO]);
    let Reply::ReactorsOf(second) = chat.ask(page(first.next)) else {
        panic!("an emoji's reactors answer ReactorsOf");
    };
    assert_eq!((second.items, second.next), (vec![CY], None));
}
