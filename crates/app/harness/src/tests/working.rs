use super::*;

fn general() -> ::conversations::Address {
    ::conversations::Address::of(chat::room("general"))
}

fn working_at(
    chain: &MockChain,
    at: ::conversations::Address,
    page: PageRequest,
) -> PageResponse<Working> {
    let Reply::Working(page) = chain.query(PROGRAM, &Query::Working { at, page }).unwrap() else {
        panic!()
    };
    page
}

fn conversations_of(page: &PageResponse<Working>) -> Vec<u64> {
    page.items.iter().map(|work| work.conversation).collect()
}

#[test]
fn working_answers_every_thread_of_a_place_and_leaves_out_the_idle() {
    let world = world();
    super::public_activity::bind(&world);
    let first = world.opened("overlap", "first", Some(WINDOW));
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    let in_thread = Place::Thread {
        channel: "general".into(),
        root: 9,
    };
    for id in 100..104 {
        let mut row = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
        row.id = id;
        row.agent = id;
        row.asking = match id {
            100 => Asking::Idle,
            _ => Asking::Asked { upto: 1 },
        };
        row.last_input = row.seen;
        let place = match id {
            101 => in_thread.clone(),
            _ => Place::Channel {
                channel: "general".into(),
            },
        };
        row.place = place.key();
        crate::state::THREADS.put(&ctx, &id, &row);
        crate::state::BOUND.put(
            &ctx,
            &(row.agent, row.place.clone()),
            &crate::state::Binding {
                thread: id,
                place: place.clone(),
            },
        );
        crate::state::ACTIVITY_PLACES.put(&ctx, &("general".into(), id), &place);
    }
    let mut row = crate::state::THREADS.get(&ctx, &first).unwrap().unwrap();
    row.asking = Asking::Idle;
    row.seen = row.last_input;
    crate::state::THREADS.put(&ctx, &first, &row);

    let whole = working_at(&world.chain, general(), PageRequest::first(10));
    assert_eq!(conversations_of(&whole), vec![101, 102, 103]);
    assert!(whole.next.is_none());
    assert_eq!(whole.items[0].place, in_thread);
    assert_eq!(whole.items[0].place.root(), Some(9));
    assert_eq!(whole.items[1].place.root(), None);
    assert!(
        whole
            .items
            .iter()
            .all(|work| work.state == ActivityState::Preparing)
    );

    let from_a_thread = ::conversations::Address::in_thread(chat::room("general"), Some(9));
    let same = working_at(&world.chain, from_a_thread, PageRequest::first(10));
    assert_eq!(conversations_of(&same), vec![101, 102, 103]);

    let first_page = working_at(&world.chain, general(), PageRequest::first(2));
    assert_eq!(conversations_of(&first_page), vec![101, 102]);
    let rest = working_at(
        &world.chain,
        general(),
        PageRequest::resume(first_page.next.clone(), 2),
    );
    assert_eq!(conversations_of(&rest), vec![103]);
    assert!(rest.next.is_none());

    let elsewhere = ::conversations::Address::of(chat::room("elsewhere"));
    assert!(
        working_at(&world.chain, elsewhere, PageRequest::first(10))
            .items
            .is_empty()
    );
}

#[test]
fn a_bound_conversation_given_input_with_no_source_works_at_its_bound_place() {
    let world = world();
    super::public_activity::bind(&world);
    let bound = Place::Channel {
        channel: "general".into(),
    };
    let mut row = world
        .threads()
        .into_iter()
        .find(|row| row.place == bound.key())
        .expect("a conversation bound to general");
    assert!(
        working_at(&world.chain, general(), PageRequest::first(10))
            .items
            .is_empty()
    );
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    crate::turns::say(
        &ctx,
        &mut row,
        Body::Post {
            author: ::program::Principal::Root,
            text: "build what the task asks".into(),
        },
    )
    .unwrap();
    row.asking = Asking::Asked { upto: row.frames };
    crate::state::THREADS.put(&ctx, &row.id, &row);

    let page = working_at(&world.chain, general(), PageRequest::first(10));
    let [work] = &page.items[..] else {
        panic!("one working conversation: {page:?}")
    };
    assert_eq!(work.conversation, row.id);
    assert_eq!(work.place, bound);
    assert_eq!(work.state, ActivityState::Preparing);
}

#[test]
fn a_bound_conversations_sourceless_input_keeps_the_message_it_answers() {
    let world = world();
    super::public_activity::bind(&world);
    let bound = Place::Channel {
        channel: "general".into(),
    };
    let answering = Place::Thread {
        channel: "general".into(),
        root: 3,
    };
    let mut row = world
        .threads()
        .into_iter()
        .find(|row| row.place == bound.key())
        .expect("a conversation bound to general");
    let host = world.chain.host(PROGRAM);
    let ctx = host.exec(world.chain.env(PROGRAM));
    crate::state::ACTIVITY_PLACES.put(&ctx, &("general".into(), row.id), &answering);
    crate::turns::say(
        &ctx,
        &mut row,
        Body::Post {
            author: ::program::Principal::Root,
            text: "the run ended".into(),
        },
    )
    .unwrap();
    row.asking = Asking::Asked { upto: row.frames };
    crate::state::THREADS.put(&ctx, &row.id, &row);

    let page = working_at(&world.chain, general(), PageRequest::first(10));
    let [work] = &page.items[..] else {
        panic!("one working conversation: {page:?}")
    };
    assert_eq!(work.place, answering);
}
