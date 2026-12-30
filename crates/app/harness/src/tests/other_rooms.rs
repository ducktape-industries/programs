//! Harness beside a program in the `rooms` role that shares nothing with chat, while chat runs on beside
//! it with a room of the same id: what an agent's settings, its conversations and its tools call a room
//! is one of whichever program fills the role, and chat's are places as any other program's are.
use ::conversations::{Address, parse_message};
use ::other_rooms::{Hall, Opens};
use messaging_trait::Resource;

use super::*;

const HALL: &str = "hall";

fn hall_opens(world: &mut World) {
    world.chain.seat::<Hall>(HALL);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HALL.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    for (room, name) in [("general", "Town hall"), ("j-7", "The seventh job")] {
        let opens = Opens {
            room: room.into(),
            name: name.into(),
        };
        world.chain.submit(signed(ADA), HALL, &opens).unwrap();
    }
}

fn beside_the_hall() -> World {
    let roles = ::program::MockHost::roles_with(rooms_trait::NAME, HALL);
    let mut world = world_founded(PROGRAM, roles);
    hall_opens(&mut world);
    world
}

fn general_of(program: &str) -> Resource {
    rooms_trait::room(program, "general")
}

fn says(world: &World, program: &str, id: &str, text: &str) {
    let post = ::conversations::Op::Post {
        at: Address::of(general_of(program)),
        message_id: id.into(),
        blocks: parse_message(text),
        in_timeline: false,
    };
    let sent = world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &post);
    sent.unwrap();
}

fn asked_in(world: &World, program: &str) -> String {
    let (request, _) = open_request(&world.chain);
    let sent = provider_body(&world.chain, &request).to_string();
    assert!(sent.contains(&format!("post={program}:room:general")));
    sent
}

fn answers_in(world: &World, height: u64, call: &str, program: &str) {
    let chain = &world.chain;
    let at = json!({ "resource": general_of(program) });
    let post = json!({ "at": at, "text": "They are open." });
    chain.at(height, 0);
    model_says(chain, json!([tool_use(call, "post", post)]), "tool_use");
    chain.at(height + 1, 0);
    let_call_run(chain, call);
}

fn said_in(world: &World, program: &str) -> usize {
    let asked = ::conversations::Query::Roots {
        at: Address::of(general_of(program)),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let read = world.chain.query(::conversations::PROGRAM, &asked).unwrap();
    let ::conversations::Reply::Roots(page) = read else {
        panic!("Roots answers messages")
    };
    page.items.len()
}

#[test]
fn an_agent_tagged_in_a_room_answers_there_and_a_room_of_chats_with_that_id_is_another_place() {
    let world = beside_the_hall();
    let ask = world.asks("are the doors open?");
    says(&world, HALL, "h1", &ask);
    let [thread] = world.threads().try_into().unwrap();
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    let asked = asked_in(&world, HALL);
    assert!(asked.contains("/hall/<channel-id>/<seq>"), "{asked}");
    answers_in(&world, 3, "toolu_h", HALL);
    assert!(!result_of(&world.chain, thread.id, "toolu_h").1);
    assert_eq!(
        (said_in(&world, HALL), said_in(&world, chat::PROGRAM)),
        (2, 0)
    );
    assert!(owed_lines(&world.chain, world.agent).is_empty());

    says(&world, chat::PROGRAM, "c1", &ask);
    assert_eq!(owed_lines(&world.chain, world.agent).len(), 1);
    world.chain.at(6, 0);
    asked_in(&world, chat::PROGRAM);
    answers_in(&world, 7, "toolu_wrong", HALL);
    assert_eq!(
        owed_lines(&world.chain, world.agent).len(),
        1,
        "an answer in the hall's room is none in chat's"
    );
}

#[test]
fn whoever_fills_the_role_says_whether_people_talk_in_a_room_and_in_any_other_they_may() {
    let world = beside_the_hall();
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let talk_in = |program: &str, id: &str| {
        let room = rooms_trait::room(program, id);
        let room = crate::place_names::resource(&ctx, room).unwrap();
        crate::audience::people_talk_in(&ctx, &room)
    };
    assert!(talk_in(HALL, "general"));
    assert!(!talk_in(HALL, "absent"), "nobody talks in no room");
    assert!(talk_in(chat::PROGRAM, "absent"), "the hall can't say");
}

#[test]
fn what_an_agent_owes_is_told_at_the_place_where_a_mark_closes_it() {
    let world = beside_the_hall();
    let chain = &world.chain;
    for (id, program) in [("h1", HALL), ("c1", chat::PROGRAM)] {
        says(&world, program, id, &world.asks("are the doors open?"));
        let asked = Query::Owed {
            agent: world.agent,
            page: PageRequest::every(),
        };
        let Reply::Owed(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("harness answers what an agent owes")
        };
        let [owed] = page.items.try_into().expect("one answer is owed");
        assert_eq!(owed.at.resource, general_of(program));
        world.answered();
        assert!(owed_lines(chain, world.agent).is_empty());
    }
}

#[test]
fn the_rooms_settings_name_by_how_their_id_begins_are_those_of_whoever_fills_the_role() {
    let world = beside_the_hall();
    let hears = Config {
        listen: vec!["general".into(), "j-*".into()],
        ..scout()
    };
    commit(&world.chain, ADA, CONFIG, &md(&hears));
    says(&world, HALL, "h1", &world.asks("hello"));
    let asked = ::conversations::Query::Listening {
        account: world.agent,
        page: PageRequest::every(),
    };
    let read = world.chain.query(::conversations::PROGRAM, &asked).unwrap();
    let ::conversations::Reply::Listening(page) = read else {
        panic!("Listening answers places")
    };
    let mut heard = page.items;
    heard.sort_by(|one, other| one.id.cmp(&other.id));
    assert_eq!(heard, [general_of(HALL), rooms_trait::room(HALL, "j-7")]);
}

#[test]
fn a_conversation_bound_to_a_room_stays_bound_as_the_role_passes_to_a_program_with_that_room() {
    let mut world = world();
    let bound = super::places::opened_at(&world, "general");
    hall_opens(&mut world);
    world.chain.give_role(rooms_trait::NAME, HALL);
    says(&world, HALL, "h1", "the soil is dry");
    let heard = |thread: u64| {
        let bodies = frames(&world.chain, thread).into_iter();
        let bodies = bodies.chain(held(&world.chain, thread));
        bodies
            .filter(|body| matches!(body, Body::Heard { .. }))
            .count()
    };
    assert_eq!(heard(bound), 1);
    says(&world, chat::PROGRAM, "c1", "nobody is bound here");
    assert_eq!(heard(bound), 1);
}

#[test]
fn a_link_to_a_message_in_a_room_is_one_of_whoever_fills_the_role() {
    let world = beside_the_hall();
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let link = |program: &str| {
        let at = crate::place_names::address(&ctx, Address::of(general_of(program))).unwrap();
        crate::messages::link_of(&ctx, &at, 4)
    };
    assert_eq!(link(HALL), ducklink::path(HALL, &["general", "4"]));
    let beside = link(chat::PROGRAM).expect("whoever keeps the conversations opens it");
    let opened_by = ducklink::program_of(&beside);
    assert_eq!(opened_by.as_deref(), Some(::conversations::PROGRAM));
}

#[test]
fn harnesss_own_tools_teach_the_address_of_a_room_by_the_name_of_whoever_fills_the_role() {
    let taught = |rooms: &str| {
        let offers = crate::tools::offers(rooms, &[]).into_iter();
        let words = offers.map(|offer| offer.description + &offer.schema);
        words.collect::<String>()
    };
    assert!(!taught(HALL).contains(chat::PROGRAM));
    assert_eq!(
        taught(chat::PROGRAM).replace(chat::PROGRAM, HALL),
        taught(HALL)
    );
}
