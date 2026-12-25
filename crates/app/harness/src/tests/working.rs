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

#[test]
fn a_message_a_busy_conversation_holds_shows_held_where_it_was_said_until_it_is_read() {
    let world = world();
    let chain = &world.chain;
    super::places::channel(&world, "ops");
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let said = format!("<@{}> and this too", world.agent);
    world.post(ADA, "ops", "o1", &said);
    let ops = ::conversations::Address::of(chat::room("ops"));
    let held = working_at(chain, ops.clone(), PageRequest::first(10));
    let [work] = &held.items[..] else {
        panic!("one mark where the held message was said: {:?}", held.items)
    };
    assert_eq!(work.conversation, thread);
    assert_eq!(work.state, ActivityState::Held);
    assert_eq!(work.place.room(), "ops");
    chain.at(3, 0);
    let words = json!([{ "type": "text", "text": "Hi." }]);
    model_says(chain, words, "end_turn");
    let read = working_at(chain, ops, PageRequest::first(10));
    assert!(
        read.items
            .iter()
            .all(|work| work.state != ActivityState::Held),
        "a message read is no longer held: {:?}",
        read.items
    );
}

fn seq_of(chain: &MockChain, id: &str) -> u64 {
    let asked = ::conversations::Query::MessageById {
        message_id: id.into(),
    };
    let ::conversations::Reply::Message(Some(row)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("{id} is kept")
    };
    row.seq
}

fn reply_in(world: &World, root: u64, id: &str, text: &str) {
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(text),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
}

#[test]
fn every_message_a_busy_conversation_holds_in_a_room_it_works_in_has_its_own_mark() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    world.post(BO, "general", "r1", "one topic");
    world.post(BO, "general", "r2", "another topic");
    let (one, two) = (seq_of(chain, "r1"), seq_of(chain, "r2"));
    let tag = format!("<@{}> this one", world.agent);
    reply_in(&world, one, "t1", &tag);
    reply_in(&world, two, "t2", &tag);
    let mut marks = Vec::new();
    let mut next = None;
    loop {
        let page = working_at(chain, general(), PageRequest::resume(next, 1));
        marks.extend(page.items);
        next = page.next;
        if next.is_none() {
            break;
        }
    }
    let held: Vec<Option<u64>> = (marks.iter())
        .filter(|work| work.conversation == thread && work.state == ActivityState::Held)
        .map(|work| work.place.root())
        .collect();
    assert_eq!(held, vec![Some(one), Some(two)], "{marks:?}");
}
