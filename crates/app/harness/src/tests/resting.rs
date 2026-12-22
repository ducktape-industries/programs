//! A conversation given work that ends its turn with nothing left to wake it is told so once, and
//! again only after it hears something new; a wait on an event, or work never given, tells nothing.
use super::*;

fn room(world: &World, id: &str) {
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
    let resource = crate::rooms::address_of(channel).unwrap().resource;
    let give = Op::Give {
        resource: resource.clone(),
        agent: world.agent,
        by: world.ada,
    };
    let its_own = ::program::Origin::Program(resource.program.as_str().into());
    world.chain.submit(its_own, PROGRAM, &give).unwrap();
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

fn head(chain: &MockChain) -> String {
    match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(Some(row)) => abi::hex(row.id.digest()),
        other => panic!("{other:?}"),
    }
}

fn waits_then_ends(chain: &MockChain, event: Value) {
    chain.at(3, 0);
    let wait = tool_use("w1", "wait_for", json!({ "event": event }));
    model_says(chain, json!([wait]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "w1");
    chain.at(5, 0);
    ends(chain, "Waiting.");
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
fn a_given_conversation_that_hands_the_turn_on_by_a_tag_is_told_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let ranger = super::accounts::agent_on(&world, "Ranger", MODEL, PROVIDER);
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
    assert_eq!(told_resting(chain, thread), 0);
    let Reply::Wakes(wakes) = chain.query(PROGRAM, &Query::Wakes { thread }).unwrap() else {
        panic!("Wakes answers Wakes")
    };
    let handed_on = wakes
        .iter()
        .any(|wake| matches!(wake, Wake::Handed { taker, .. } if *taker == ranger));
    assert!(handed_on, "{wakes:?}");
}

#[test]
fn a_given_conversation_waiting_for_an_event_is_told_nothing() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    waits_then_ends(chain, json!({ "in": 50 }));
    assert_eq!(told_resting(chain, thread), 0);
    assert!(called(chain).is_empty());
}

#[test]
fn a_given_conversation_waiting_only_on_a_file_is_told_it_rests() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let log = json!({ "path": "/shared/jobs/x/log", "seen": head(chain) });
    waits_then_ends(chain, json!({ "file": log }));
    assert_eq!(told_resting(chain, thread), 1);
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
fn the_program_closing_its_resource_lets_the_given_work_go() {
    let world = world();
    let chain = &world.chain;
    let thread = given(&world, "j-a");
    let resource = crate::rooms::address_of("j-a").unwrap().resource;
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
