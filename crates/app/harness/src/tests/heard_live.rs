//! Who hears a conversation's reply as it is written and where, and that a reply is kept as one
//! whichever of its events landed before the last, which says them all again.
use ::program::ExecCtx;
use ::program::within::Sealed;
use model_wire::forming::{Forming, Hears, Lands};

use super::sight::{alone, asked_as, heard, unnoted};
use super::*;
use crate::state::{CALLS, LIVE, Live, THREADS};
use crate::wire::tests::{TEXT, THINKING, TOOL_USE, events};

fn ctx(chain: &MockChain) -> ExecCtx {
    chain.host(PROGRAM).exec(chain.env(PROGRAM))
}

fn heard_by(request: &Called) -> Hears {
    let forming = Forming::of(&request.ask.head.headers);
    assert_eq!(forming.lands, Lands::Whole);
    forming.hears
}

fn asked_of(conversations: &[u64]) -> Query {
    Query::LiveFeeds {
        conversations: conversations.to_vec(),
    }
}

fn feeds_told(world: &World, reader: &[u8], thread: u64) -> usize {
    let Reply::LiveFeeds(feeds) = asked_as(world, reader, &asked_of(&[thread])) else {
        panic!("LiveFeeds answers LiveFeeds")
    };
    feeds.len()
}

fn feeds(chain: &MockChain, conversations: &[u64]) -> Vec<LiveFeed> {
    let asked = asked_of(conversations);
    let Reply::LiveFeeds(feeds) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("LiveFeeds answers LiveFeeds")
    };
    feeds.iter().map(|feed| feed.read().unwrap()).collect()
}

#[test]
fn everyone_hears_a_reply_in_a_room_everyone_reads_at_the_node_that_writes_it_until_it_lands() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    assert_eq!(heard_by(&request), Hears::Everyone);
    let host = chain.host(PROGRAM);
    let delivery = crate::turns::delivered(&host.query(chain.env(PROGRAM)), thread);
    let asked =
        Sealed::of::<harness_provider_trait::Op>(&harness_provider_trait::Query::Feed { delivery });
    let by_harness = Origin::Program(PROGRAM.into());
    let said = chain.query_as(by_harness, model::PROGRAM, &asked).unwrap();
    let harness_provider_trait::Reply::Feed(Some(said)) = said else {
        panic!("model says where its call is heard")
    };
    let feed = LiveFeed {
        conversation: thread,
        reply: crate::replies::number(&ctx(chain), thread).unwrap(),
        lane: said.lane,
        node: said.node,
        ask: said.ask,
    };
    assert_eq!(feeds(chain, &[thread + 1, thread]), [feed]);

    model_says(
        chain,
        json!([{ "type": "text", "text": "Hello." }]),
        "end_turn",
    );
    assert!(feeds(chain, &[thread]).is_empty());
}

#[test]
fn a_reply_asked_for_in_private_is_heard_by_its_people_and_one_asked_for_in_public_after_it_by_all()
{
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    world.post(ADA, &room, "ask", "a word in private");
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let mut both = vec![world.ada, world.agent];
    both.sort_unstable();
    let its_people = Hears::Accounts(both);
    assert_eq!(heard_by(&request), its_people);
    let thread = world.threads()[0].id;
    assert_eq!(feeds_told(&world, ADA, thread), 1);
    assert_eq!(feeds_told(&world, BO, thread), 0);

    model_says(
        chain,
        json!([{ "type": "text", "text": "Noted." }]),
        "end_turn",
    );
    let asked = heard(&world, "general", "When is the release?");
    super::gists::kept(chain, thread, vec![asked]);
    let next = crate::heard_live::forming(&ctx(chain), thread).unwrap();
    assert_eq!(next.hears, Hears::Everyone);

    unnoted(chain, thread);
    let older = crate::heard_live::forming(&ctx(chain), thread).unwrap();
    assert_eq!(
        older.hears, its_people,
        "as its frames are told until noted"
    );
}

fn kept(fixture: &str, landed: usize) -> (Vec<Body>, Context) {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let (request, _) = open_request(chain);
    let mut events = adapted::adapted(&events(fixture));
    let reply = events.pop().unwrap();
    events.truncate(landed);
    let event = |(seq, data)| model::Event {
        id: request.id,
        seq,
        data,
    };
    for landing in (0u64..).zip(events).map(event) {
        by_node(chain, NodeSaid::Events(vec![landing])).unwrap();
    }
    let last = event((landed as u64, reply));
    by_node(chain, NodeSaid::Completed(last)).unwrap();
    let turns = frames(chain, thread)
        .into_iter()
        .filter(|body| matches!(body, Body::Turn { .. }));
    (turns.collect(), thread_row(chain, thread).context)
}

fn is_kept_as_one(fixture: &str) {
    let before_the_last = events(fixture).len() - 1;
    let in_pieces = kept(fixture, before_the_last);
    assert_eq!(in_pieces.0.len(), 1);
    for landed in 0..before_the_last {
        let kept = kept(fixture, landed);
        assert_eq!(kept, in_pieces, "{landed} of {before_the_last}");
    }
}

#[test]
fn a_text_is_kept_as_one_wherever_its_events_stopped_landing() {
    is_kept_as_one(TEXT);
}

#[test]
fn a_thought_is_kept_as_one_wherever_its_events_stopped_landing() {
    is_kept_as_one(THINKING);
}

#[test]
fn a_call_is_kept_as_one_wherever_its_events_stopped_landing() {
    is_kept_as_one(TOOL_USE);
}

#[test]
fn a_call_an_earlier_build_showed_as_it_was_written_is_let_go_and_what_others_answered_stays() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    chain.at(3, 0);
    let ctx = ctx(chain);
    let ran = Live {
        call: "toolu_a".into(),
        outcome: Some(Body::Notice { text: "ran".into() }),
    };
    let showing = Live {
        call: "toolu_b".into(),
        outcome: None,
    };
    LIVE.put(&ctx, &(thread, 0), &ran).unwrap();
    LIVE.put(&ctx, &(thread, 1), &showing).unwrap();
    let shown = CallRow {
        thread,
        id: "toolu_b".into(),
        tool: "chat_react".into(),
        input: String::new(),
        made: 3,
        state: CallState::Showing,
    };
    CALLS.put(&ctx, &(thread, "toolu_b".into()), &shown);
    let mut row = THREADS.get(&ctx, &thread).unwrap().unwrap();
    row.open_calls = 1;
    THREADS.put(&ctx, &thread, &row);

    crate::earlier_calls::let_go(&ctx).unwrap();
    crate::earlier_calls::let_go(&ctx).unwrap();
    assert_eq!(LIVE.get(&ctx, &(thread, 0)).unwrap(), Some(ran));
    assert_eq!(LIVE.get(&ctx, &(thread, 1)).unwrap(), None);
    assert!(!CALLS.has(&ctx, &(thread, "toolu_b".into())));
    assert_eq!(thread_row(chain, thread).open_calls, 0);
}
