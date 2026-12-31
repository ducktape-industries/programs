//! A conversation given work that ends its turn with nothing left to wake it is told so once, and
//! again only after it hears something new; work under way, or work never given, tells nothing.
//! Work its program takes back is told once, and its conversation then rests untold.
use super::*;

pub(super) fn room(world: &World, id: &str) {
    let op = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn given(world: &World, channel: &str) -> u64 {
    room(world, channel);
    manager_only(world);
    given_work(world, channel, world.ada);
    let asked = Query::Bound {
        agent: world.agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Bound answers Threads")
    };
    let [row] = &page.items[..] else {
        panic!("{:?}", page.items)
    };
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    row.id
}

fn ends(chain: &MockChain, text: &str) {
    model_says(chain, json!([{ "type": "text", "text": text }]), "end_turn");
}

fn told_resting(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| {
            matches!(
                body,
                Body::Harness {
                    notice: HarnessNotice::Resting { .. }
                }
            )
        })
        .count()
}

#[test]
fn a_given_conversation_resting_with_nothing_to_wake_it_is_told_once_until_it_hears_more() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(told_resting(chain, thread), 1);
    chain.at(4, 0);
    ends(chain, "Still noted.");
    assert_eq!(
        told_resting(chain, thread),
        1,
        "told once until something new reaches it"
    );
    assert!(called(chain).is_empty(), "nothing asks the model again");
    world.post(
        ADA,
        "j-a",
        "a1",
        &format!("<@{}> one more thing", world.agent),
    );
    chain.at(5, 0);
    ends(chain, "Done.");
    assert_eq!(told_resting(chain, thread), 2, "something new was heard");
    chain.at(6, 0);
    ends(chain, "Done again.");
    assert_eq!(told_resting(chain, thread), 2);
    assert!(called(chain).is_empty());
}

#[test]
fn a_given_conversation_the_model_refuses_every_step_of_is_told_once_and_asked_no_more() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    super::rules::set_rules_of(&world, "j-a", "Write in French.");
    chain.at(3, 0);
    ends(chain, "Noted.");
    super::refusals::refused_for_good(chain, 4);
    assert_eq!(
        told_resting(chain, thread),
        1,
        "the room's rules, told again after a summary, are nothing new"
    );
}

fn hands_on(world: &World) -> AccountNumber {
    let chain = &world.chain;
    let ranger = super::accounts::agent_on(world, "Ranger", MODEL, PROVIDER);
    chain.at(3, 0);
    let handoff = json!({ "at": room_at("j-a"), "text": format!("<@{ranger}> yours") });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", handoff)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    chain.at(5, 0);
    ranger
}

#[test]
fn a_resume_of_a_conversation_whose_turn_ended_on_its_post_asks_nothing_again() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    hands_on(&world);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    let asked = super::accounts::turns_open(chain, thread);
    assert!(asked.is_empty(), "its last turn stands: {asked:?}");
    let told = notices(chain, thread);
    let picked_up = told.iter().any(|text| text.starts_with("re-asked by "));
    assert!(!picked_up, "no turn of it gave up: {told:?}");
}

#[test]
fn a_handoffs_end_leaves_a_conversation_whose_own_turn_gave_up_as_it_is() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let ranger = hands_on(&world);
    let more = format!("<@{}> one more thing", world.agent);
    world.post(ADA, "j-a", "a1", &more);
    chain.at(6, 0);
    let request = super::accounts::turns_open(chain, thread)
        .pop()
        .expect("what it heard is asked");
    let invalid =
        json!({ "type": "error", "error": { "type": "invalid_request_error", "message": "bad" } });
    answer(chain, &request, Answer::Output(response(400, invalid)));
    assert!(super::accounts::turns_open(chain, thread).is_empty());
    super::answered_by(chain, ranger);
    let asked = super::accounts::turns_open(chain, thread);
    assert!(
        asked.is_empty(),
        "it waits for Retry or new input: {asked:?}"
    );
    assert_eq!(super::final_errors::final_errors(&world).len(), 1);
    assert_eq!(told_resting(chain, thread), 0);
}

#[test]
fn a_given_conversation_that_hands_the_turn_on_by_a_tag_is_told_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let ranger = hands_on(&world);
    assert_eq!(told_resting(chain, thread), 0);
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    let handed_on = wakes
        .iter()
        .any(|wake| matches!(wake, Wake::Handed { taker, .. } if *taker == ranger));
    assert!(handed_on, "{wakes:?}");
    super::answered_by(chain, ranger);
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    let still_handed = wakes.iter().any(|wake| matches!(wake, Wake::Handed { .. }));
    assert!(
        !still_handed,
        "its taker marked it answered, posting nothing: {wakes:?}"
    );
    assert_eq!(
        told_resting(chain, thread),
        1,
        "the conversation that handed it on rests again"
    );
}

fn takes_back(world: &World) {
    has_work(world, &chat::room("j-a"), world.ada, &[]);
}

fn told_taken_back(chain: &MockChain, thread: u64) -> usize {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .filter(|body| {
            matches!(
                body,
                Body::Harness {
                    notice: HarnessNotice::TakenBack { .. }
                }
            )
        })
        .count()
}

#[test]
fn work_its_program_takes_back_is_told_once_and_then_rests_untold() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    takes_back(&world);
    takes_back(&world);
    assert_eq!(told_taken_back(chain, thread), 1);
    chain.at(3, 0);
    ends(chain, "On it.");
    chain.at(4, 0);
    ends(chain, "Left it.");
    assert_eq!(told_resting(chain, thread), 0);
    assert!(!thread_row(chain, thread).closed, "it stays bound there");
}

#[test]
fn work_an_agent_gives_up_itself_is_taken_back_untold() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    has_work(&world, &chat::room("j-a"), world.agent, &[]);
    assert_eq!(told_taken_back(chain, thread), 0);
    chain.at(3, 0);
    ends(chain, "Handed over.");
    assert_eq!(told_resting(chain, thread), 0);
}

#[test]
fn a_given_conversation_whose_work_is_under_way_is_told_nothing() {
    let world = super::under_way::yard();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let laid = super::under_way::lay("Ark");
    super::schedule::turn(&world, 3, &[("y1", "network_call", laid)]);
    super::under_way::rests(&world, 5);
    assert_eq!(told_resting(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_canonical_conversation_handed_work_is_told_it_rests_as_a_bound_one_is() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let thread = world.opened("m1", "j-a is yours now", Some(WINDOW));
    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let its_own = ::program::Origin::Program(resource.program.as_str().into());
    let hand = Op::BindFor {
        account: world.agent,
        thread,
        place: crate::Place::Resource {
            resource,
            root: None,
        },
    };
    chain.submit(its_own, PROGRAM, &hand).unwrap();
    given_work(&world, "j-a", world.ada);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(told_resting(chain, thread), 1);
    takes_back(&world);
    assert_eq!(told_taken_back(chain, thread), 1);
}

#[test]
fn a_conversation_never_given_work_is_never_told_it_rests() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "look at this", Some(WINDOW));
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(told_resting(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_conversation_with_two_works_stays_open_until_neither_is_left() {
    use super::under_way::{YARD, discussed_yard, shut};
    let world = discussed_yard();
    let chain = &world.chain;
    let ship = |id: &str| ::conversations::Resource::new(YARD, "ship", id);
    let at = |id: &str| Place::Resource {
        resource: ship(id),
        root: None,
    };
    let open = Op::OpenThread {
        agent: world.agent,
        place: at("adrift"),
    };
    let opened = chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    let thread: u64 = abi::decode(&opened).unwrap();
    let its_own = ::program::Origin::Program(YARD.into());
    let hand = Op::BindFor {
        account: world.agent,
        thread,
        place: at("waits-on-one"),
    };
    chain.submit(its_own, PROGRAM, &hand).unwrap();
    for (id, closes) in [("adrift", false), ("waits-on-one", true)] {
        shut(&world, id);
        assert_eq!(thread_row(chain, thread).closed, closes, "{id}");
    }
}

fn places_of(chain: &MockChain, conversation: u64) -> (Option<Place>, Vec<Place>) {
    let asked = Query::BoundPlaces {
        conversation,
        page: PageRequest::every(),
    };
    let Reply::BoundPlaces(Some(places)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("BoundPlaces answers BoundPlaces")
    };
    (places.opened, places.added.items)
}

fn takes_on(world: &World, thread: u64, place: Place) {
    let bind = Op::Bind { thread, place };
    world.chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
}

pub(super) fn at_ship(id: &str) -> Place {
    Place::Resource {
        resource: ::conversations::Resource::new(super::under_way::YARD, "ship", id),
        root: None,
    }
}

#[test]
fn a_rooms_conversation_lets_go_of_work_it_took_on_that_is_over_and_goes_on() {
    use super::conversations::{bind, in_room};
    let world = super::under_way::discussed_yard();
    let chain = &world.chain;
    room(&world, "j-a");
    let of_the_room = bind(&world, ADA, in_room("j-a")).unwrap();
    takes_on(&world, of_the_room, at_ship("ark"));
    takes_on(&world, of_the_room, at_ship("waits-on-one"));
    super::under_way::shut(&world, "ark");
    assert!(!thread_row(chain, of_the_room).closed);
    let left = (Some(in_room("j-a")), vec![at_ship("waits-on-one")]);
    assert_eq!(places_of(chain, of_the_room), left);
    let here = Query::BoundHere {
        at: at_ship("ark").address(),
        page: PageRequest::every(),
    };
    let Reply::BoundHere(here) = chain.query(PROGRAM, &here).unwrap() else {
        panic!("BoundHere answers BoundHere")
    };
    assert!(here.items.is_empty(), "{:?}", here.items);

    let opened_again = bind(&world, ADA, at_ship("ark")).unwrap();
    assert_ne!(opened_again, of_the_room);
    let read = chain
        .host(&harness())
        .query(::program::MockHost::env(harness()));
    let heir = crate::state::HEIRS.get(&read, &of_the_room).unwrap();
    assert_eq!(
        heir, None,
        "the room's conversation still does its own work"
    );
    super::under_way::shut(&world, "waits-on-one");
    assert!(!thread_row(chain, of_the_room).closed);
    assert_eq!(
        places_of(chain, of_the_room),
        (Some(in_room("j-a")), Vec::new())
    );
}

#[test]
fn a_conversation_opened_for_work_ends_with_it_whatever_room_it_took_on() {
    use super::conversations::{bind, in_room};
    let world = super::under_way::discussed_yard();
    let chain = &world.chain;
    room(&world, "j-a");
    let of_the_ship = bind(&world, ADA, at_ship("ark")).unwrap();
    takes_on(&world, of_the_ship, in_room("j-a"));
    super::under_way::shut(&world, "ark");
    assert!(thread_row(chain, of_the_ship).closed);
}

#[test]
fn work_a_conversation_took_on_ends_before_the_work_it_was_opened_for_and_it_goes_on() {
    let world = super::under_way::discussed_yard();
    let chain = &world.chain;
    let thread = super::conversations::bind(&world, ADA, at_ship("adrift")).unwrap();
    takes_on(&world, thread, at_ship("ark"));
    super::under_way::shut(&world, "ark");
    assert!(!thread_row(chain, thread).closed);
    assert_eq!(
        places_of(chain, thread),
        (Some(at_ship("adrift")), Vec::new())
    );
    super::under_way::shut(&world, "adrift");
    assert!(thread_row(chain, thread).closed);
}

#[test]
fn work_that_is_over_ends_the_conversations_bound_at_its_place_though_no_agent_was_given_it() {
    use super::under_way::{YARD, discussed_yard, shut};
    let world = discussed_yard();
    let chain = &world.chain;
    let ship = |id: &str| ::conversations::Resource::new(YARD, "ship", id);
    let opened = |id: &str| -> u64 {
        let open = Op::OpenThread {
            agent: world.agent,
            place: Place::Resource {
                resource: ship(id),
                root: None,
            },
        };
        let opened = chain.submit(signed(ADA), PROGRAM, &open).unwrap();
        abi::decode(&opened).unwrap()
    };
    let (ark, dove) = (opened("ark"), opened("dove"));
    shut(&world, "ark");
    assert!(thread_row(chain, ark).closed);
    assert!(!thread_row(chain, dove).closed, "its ship is still built");
}

fn noted_as_bound(chain: &MockChain) -> usize {
    let host = chain.host(&harness());
    let read = host.query(::program::MockHost::env(harness()));
    crate::given::CANONICAL_BOUND.all(&read).unwrap().len()
}

#[test]
fn work_that_is_over_leaves_no_note_that_the_canonical_conversation_was_bound_there() {
    let world = super::under_way::discussed_yard();
    let chain = &world.chain;
    let canonical = world.mention("m1", "the ark is yours to build");
    takes_on(&world, canonical, at_ship("ark"));
    assert_eq!(noted_as_bound(chain), 1);
    super::under_way::shut(&world, "ark");
    assert_eq!(noted_as_bound(chain), 0);
    assert!(!thread_row(chain, canonical).closed);
}

#[test]
fn a_room_that_closes_ends_no_conversation_since_nothing_says_its_work_is_over() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let archive = chat::Op::SetChannelArchived {
        channel_id: "j-a".into(),
        archived: true,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &archive).unwrap();
    assert!(!thread_row(chain, thread).closed);
}

#[test]
fn the_program_closing_its_resource_lets_the_given_work_go() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let resource = crate::timelines::address_of("j-a").unwrap().resource;
    let its_own = ::program::Origin::Program(resource.program.as_str().into());
    let close = Op::CloseBound { resource };
    chain.submit(its_own, PROGRAM, &close).unwrap();
    assert!(thread_row(chain, thread).closed);
    let host = chain.host(&harness());
    let read = host.query(::program::MockHost::env(harness()));
    let left = crate::given::GIVEN
        .scan(&read, crate::given::GIVEN.prefix_of(&thread))
        .unwrap();
    assert!(left.is_empty(), "{left:?}");
}
