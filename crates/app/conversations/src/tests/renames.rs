//! A renamed program keeps every conversation it had: rows stay under the name they were first
//! written under, an op or a query under either name reaches them, and replies name it as it is.
use resource_trait::{Resources, What};

use super::*;

const RENAMED: &str = "o/rooms";
const AGAIN: &str = "p/rooms";

fn renamed(talk: &mut Talk, from: &str, to: &str) {
    let ctx = talk.next(&ADA);
    <crate::Conversations as Program>::renamed(&ctx, from, to).unwrap();
}

fn general(program: &str) -> Resource {
    Resource::new(program, KIND, GENERAL)
}

fn heads(talk: &Talk, program: &str) -> Vec<(Resource, u64)> {
    let asked = Query::Heads {
        resources: vec![general(program)],
    };
    let Reply::Heads(heads) = talk.ask(asked) else {
        panic!("Heads answers each resource's head");
    };
    heads
}

#[test]
fn a_reply_still_reaches_a_subscription_at_the_threads_stored_address() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.announcing = true;
    talk.post(&ADA, "first", "hello", None);
    let original = announced(&talk.store, crate::POSTED_KIND).remove(0);
    assert!(original.related.is_empty());
    let path = |program| {
        let segments = crate::link::path(&Address::of(general(program)), Some(1));
        let names: Vec<_> = segments.iter().map(String::as_str).collect();
        ducklink::path(crate::PROGRAM, &names).unwrap()
    };
    for (i, (from, to)) in [(ROOMS, RENAMED), (RENAMED, AGAIN)].into_iter().enumerate() {
        talk.store.sibling::<Rooms>(to, &talk.rooms);
        renamed(&mut talk, from, to);
        talk.post(&BO, &format!("reply-{i}"), "hi", Some(1));
        let post = announced(&talk.store, crate::POSTED_KIND).remove(0);
        assert_eq!(post.addresses, [path(to)]);
        assert_eq!(post.related, [path(ROOMS)]);
    }
}

#[test]
fn a_renamed_program_keeps_its_conversations_and_replies_name_it_as_it_is_now() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "first", "hello", None);
    talk.store.sibling::<Rooms>(RENAMED, &talk.rooms);
    renamed(&mut talk, ROOMS, RENAMED);
    let now = Address::at(general(RENAMED), Vec::new());
    talk.ok(
        &BO,
        Op::PostText {
            at: now.clone(),
            message_id: "second".into(),
            text: "hi".into(),
        },
    );
    let roots = |talk: &Talk, at: Address| {
        let asked = Query::Roots {
            at,
            viewer: Vec::new(),
            page: PageRequest::first(10),
        };
        let Reply::Roots(page) = talk.ask(asked) else {
            panic!("Roots answers a page");
        };
        let rows = page.items.into_iter();
        rows.map(|row| (row.root_key, row.seq)).collect::<Vec<_>>()
    };
    let key = general(RENAMED).key();
    let both = vec![(key.clone(), 2), (key, 1)];
    assert_eq!(
        roots(&talk, now),
        both,
        "one conversation, named as it is now"
    );
    assert_eq!(
        roots(&talk, at(GENERAL, None)),
        both,
        "the old name reaches it"
    );
    assert_eq!(
        talk.message(2).root_key,
        super::key(GENERAL),
        "kept under the name it was first written under"
    );
}

#[test]
fn a_link_to_a_message_names_a_renamed_program_as_it_is_now_to_whoever_asks_by_the_trait() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "first", "hello", None);
    talk.store.sibling::<Rooms>(RENAMED, &talk.rooms);
    renamed(&mut talk, ROOMS, RENAMED);
    for linked_as in [ROOMS, RENAMED] {
        let room = Address::of(general(linked_as));
        let link = What::Link {
            tail: crate::link::path(&room, Some(1)),
        };
        let described = <crate::Conversations as Resources>::describe(&talk.reads(), link);
        let described = described.unwrap().unwrap();
        let in_its_thread = Address::in_thread(general(RENAMED), Some(1));
        assert_eq!((described.at, described.seq), (in_its_thread, Some(1)));
    }
}

#[test]
fn every_name_a_program_had_reaches_its_conversations_through_a_rename_back_too() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "first", "hello", None);
    assert!(
        heads(&talk, RENAMED).is_empty(),
        "no conversation under a name not yet taken"
    );
    renamed(&mut talk, ROOMS, RENAMED);
    renamed(&mut talk, RENAMED, AGAIN);
    renamed(&mut talk, RENAMED, AGAIN);
    let now = vec![(general(AGAIN), 1)];
    assert_eq!(heads(&talk, AGAIN), now);
    assert_eq!(heads(&talk, ROOMS), now, "the first name still reaches it");
    renamed(&mut talk, AGAIN, ROOMS);
    let back = vec![(general(ROOMS), 1)];
    assert_eq!(heads(&talk, ROOMS), back);
    assert_eq!(
        heads(&talk, AGAIN),
        back,
        "no other program takes a name one had"
    );
}

#[test]
fn what_an_account_follows_names_a_renamed_program_as_it_is_now() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.seat(GENERAL, &BO, true);
    renamed(&mut talk, ROOMS, RENAMED);
    let asked = Query::Following {
        account: 2,
        page: PageRequest::first(10),
    };
    let Reply::Following(page) = talk.ask(asked) else {
        panic!("Following answers a page");
    };
    assert_eq!(page.items, [general(RENAMED)]);
}

#[test]
fn kept_as_answers_the_name_a_programs_conversations_are_kept_under() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let kept = |talk: &Talk, program: &str| {
        let asked = Query::KeptAs {
            program: program.into(),
        };
        let Reply::KeptAs(kept) = talk.ask(asked) else {
            panic!("KeptAs answers a name");
        };
        kept
    };
    assert_eq!(kept(&talk, ROOMS), ROOMS, "a name never renamed is its own");
    renamed(&mut talk, ROOMS, RENAMED);
    renamed(&mut talk, RENAMED, AGAIN);
    assert_eq!(kept(&talk, AGAIN), ROOMS, "the name it runs under now");
    assert_eq!(kept(&talk, ROOMS), ROOMS, "the name it is kept under");
}

#[test]
fn a_renamed_program_writes_ids_under_the_name_its_conversations_are_kept_under() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.store.sibling::<Rooms>(RENAMED, &talk.rooms);
    renamed(&mut talk, ROOMS, RENAMED);
    let origin = Origin::Program(RENAMED.into());
    let ctx = talk.store.exec(talk.env(origin, Some(ROOM_PROGRAM)));
    let namespace = |id: &str| crate::rules::namespace(id, &ctx);
    assert!(
        namespace("rooms:1:c1").is_ok(),
        "the name its rows are kept under"
    );
    assert!(namespace("o-rooms:1:c1").is_ok(), "its name now");
    assert!(namespace("plain").is_ok(), "an id without a colon");
    assert_eq!(
        namespace("forge:1:c1").unwrap_err().code,
        code::UNAUTHORIZED,
        "another program's namespace"
    );
}
