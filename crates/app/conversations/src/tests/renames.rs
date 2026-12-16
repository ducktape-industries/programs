//! A renamed program keeps every conversation it had: rows stay under the name they were first
//! written under, an op or a query under either name reaches them, and replies name it as it is.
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
fn renames_follow_to_the_first_name_and_a_rename_back_ends_the_follow() {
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
    assert_eq!(heads(&talk, ROOMS), vec![(general(ROOMS), 1)]);
    assert!(
        heads(&talk, AGAIN).is_empty(),
        "a name given back holds nothing"
    );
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
fn a_view_matches_what_a_renamed_program_writes_by_the_name_it_is_kept_under() {
    let mut talk = Talk::with_room(Posting::Anyone);
    renamed(&mut talk, ROOMS, RENAMED);
    let asked = Query::Renamed {
        page: PageRequest::first(10),
    };
    let Reply::Renamed(names) = talk.ask(asked) else {
        panic!("Renamed answers a page of names");
    };
    let stored = crate::view::Stored::of(names.items);
    let kept = super::key(GENERAL);
    let written = vec![
        crate::tables::MESSAGES.key(&(kept.clone(), 1u64)),
        crate::tables::HEADS.key(&kept),
    ];
    let now = Address::at(general(RENAMED), Vec::new());
    let seqs = crate::view::messages_written(&written, &now, &stored).seqs;
    assert_eq!(seqs, std::collections::BTreeSet::from([1]));
    let heads = crate::view::heads_written(&written, &stored);
    assert_eq!(heads, std::collections::BTreeSet::from([general(RENAMED)]));
    assert_eq!(stored.resource(&general(RENAMED)), general(ROOMS));
    let rows = crate::view::rows_written(&written, &stored);
    let row_now = (general(RENAMED).key(), 1);
    assert_eq!(rows, std::collections::BTreeSet::from([row_now]));
}

#[test]
fn a_readers_lists_are_matched_under_the_kept_name_and_named_as_the_program_is_now() {
    let mut talk = Talk::with_room(Posting::Anyone);
    renamed(&mut talk, ROOMS, RENAMED);
    let asked = Query::Renamed {
        page: PageRequest::first(10),
    };
    let Reply::Renamed(names) = talk.ask(asked) else {
        panic!("Renamed answers a page of names");
    };
    let stored = crate::view::Stored::of(names.items);
    let (me, kept) = (7u64, super::key(GENERAL));
    let written = vec![
        crate::tables::LISTENING.key(&(me, kept.clone())),
        crate::tables::POSTED_IN.key(&(me, kept.clone())),
        crate::tables::SAVED.key(&(me, 0u64, kept, 1u64)),
    ];
    let now = std::collections::BTreeSet::from([general(RENAMED)]);
    let listening = crate::view::listening_written(&written, me, &stored);
    assert_eq!(listening, now, "listening, named as it is now");
    let posted = crate::view::posted_in_written(&written, me, &stored);
    assert_eq!(posted, now, "posted in, named as it is now");
    let saves = crate::view::saves_written(&written, me, &stored);
    let saved: Vec<(Resource, u64)> = (saves.into_iter())
        .map(|(_, resource, seq)| (resource, seq))
        .collect();
    assert_eq!(
        saved,
        vec![(general(RENAMED), 1)],
        "a save, named as it is now"
    );
    let unrenamed = crate::view::Stored::default();
    let unmatched = crate::view::listening_written(&written, me, &unrenamed);
    assert_eq!(
        unmatched,
        std::collections::BTreeSet::from([general(ROOMS)])
    );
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
