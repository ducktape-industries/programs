//! What an agent owes an answer: who holds the record, what closes it (a post where the message was
//! said, or a mark, refused where it closes nothing), and how a turn that ends without one is asked
//! once more and then ended unanswered.
use super::buried::{asked_on_a_block, block};
use super::*;

fn ends(chain: &MockChain, text: &str) {
    model_says(chain, json!([{ "type": "text", "text": text }]), "end_turn");
}

fn told(chain: &MockChain, thread: u64) -> Vec<Body> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .collect()
}

fn heard_saying(chain: &MockChain, thread: u64, said: &str) -> Vec<String> {
    told(chain, thread)
        .into_iter()
        .filter(|body| matches!(body, Body::Heard { .. }))
        .map(|body| body.text())
        .filter(|text| text.ends_with(said))
        .collect()
}

fn asked_again(chain: &MockChain, thread: u64) -> Vec<Vec<u64>> {
    told(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Harness {
                notice: HarnessNotice::Unanswered { calls },
            } => Some(calls.iter().map(|call| call.owed).collect()),
            _ => None,
        })
        .collect()
}

fn answers(chain: &MockChain, channel: &str, call: &str, owed: &[u64]) {
    let post = json!({ "at": room_at(channel), "text": "on it", "owed": owed });
    model_says(chain, json!([tool_use(call, "post", post)]), "tool_use");
}

fn room(world: &World, id: &str) {
    let op = chat::Op::CreateChannel {
        channel_id: id.into(),
        name: id.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world.chain.submit(signed(ADA), chat::PROGRAM, &op).unwrap();
}

fn posters_in(chain: &MockChain, channel: &str) -> Vec<Principal> {
    let asked = ::conversations::Query::Roots {
        at: ::conversations::Address::of(chat::room(channel)),
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Roots(page) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    page.items.into_iter().map(|row| row.author).collect()
}

fn renewed(chain: &MockChain, op: &Op) -> u64 {
    let output = chain.submit(signed(ADA), PROGRAM, op).unwrap();
    abi::decode(&output).unwrap()
}

fn settlement(chain: &MockChain, thread: u64) -> Option<crate::Settlement> {
    super::gists::told(chain, thread, 1)
        .into_iter()
        .flatten()
        .find_map(|told| match told {
            crate::GistTold::Asked(ask) => ask.heard.0?.settled.0,
            _ => None,
        })
}

#[test]
fn the_heard_input_names_the_answer_it_owes() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let [line] = lines[..] else {
        panic!("{lines:?}")
    };
    let heard = heard_saying(chain, first, "fix the build");
    let [said] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert!(
        said.starts_with(&format!("heard owed={line} from=")),
        "{said}"
    );
}

#[test]
fn a_turn_ended_unanswered_is_asked_again_once_then_ends_it_unanswered() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(asked_again(chain, first), std::slice::from_ref(&lines));
    assert_eq!(owed_lines(chain, world.agent), lines);
    chain.at(4, 0);
    ends(chain, "Still noted.");
    assert_eq!(asked_again(chain, first), [lines]);
    assert_eq!(
        settlement(chain, first),
        Some(crate::Settlement::Unanswered)
    );
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_person_is_answered_though_a_run_is_booked_and_the_booking_ends_nothing_unanswered() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "post the menu at noon", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let noon = json!({
        "time": "1970-01-01T12:00:00Z",
        "program": PROGRAM,
        "op": { "note_to_self": { "text": "post the menu" } },
    });
    super::schedule::turn(&world, 3, &[("b1", "schedule_run", noon)]);
    super::schedule::succeeded(chain, thread, "b1");
    chain.at(5, 0);
    ends(chain, "Booked.");
    assert_eq!(asked_again(chain, thread), std::slice::from_ref(&lines));
    chain.at(6, 0);
    ends(chain, "Still booked.");
    assert_eq!(asked_again(chain, thread), std::slice::from_ref(&lines));
    assert_eq!(owed_lines(chain, world.agent), lines);
}

#[test]
fn the_output_limit_does_not_also_ask_for_the_answer_still_owed() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "Which train?", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    for height in [3, 4] {
        chain.at(height, 0);
        model_says(
            chain,
            json!([{"type":"text", "text":"The ex"}]),
            "max_tokens",
        );
        assert!(asked_again(chain, thread).is_empty());
        assert_eq!(owed_lines(chain, world.agent), lines);
    }
    assert!(called(chain).is_empty());
    assert_eq!(super::final_errors::final_errors(&world).len(), 1);
}

#[test]
fn a_refused_end_still_lets_its_record_go() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert_eq!(asked_again(chain, first), std::slice::from_ref(&lines));
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    chain.at(4, 0);
    ends(chain, "Still noted.");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_post_naming_it_where_it_was_said_answers_it() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    answers(chain, "general", "toolu_p", &lines);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (posted, failed) = result_of(chain, first, "toolu_p");
    assert!(!failed, "{posted}");
    assert!(owed_lines(chain, world.agent).is_empty());
    chain.at(5, 0);
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_post_naming_it_in_another_room_is_said_there_and_leaves_it_owed() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    answers(chain, "j-a", "toolu_p", &lines);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (said, failed) = result_of(chain, first, "toolu_p");
    assert!(!failed, "{said}");
    assert_eq!(posters_in(chain, "j-a"), [Principal::Account(world.agent)]);
    assert_eq!(asked_again(chain, first), std::slice::from_ref(&lines));
    assert_eq!(owed_lines(chain, world.agent), lines);
}

#[test]
fn a_post_naming_it_in_another_thread_of_its_room_is_refused_with_the_thread() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    world.post_owing(BO, "general", "m2", "lunch is at noon");
    let lines = owed_lines(chain, world.agent);
    let [line] = lines[..] else {
        panic!("{lines:?}")
    };
    chain.at(3, 0);
    let post = json!({ "at": room_at("general"), "reply_to": 2, "text": "on it", "owed": lines });
    model_says(
        chain,
        json!([tool_use("toolu_p", "post", post)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let (refused, failed) = result_of(chain, first, "toolu_p");
    assert!(failed, "{refused}");
    assert!(refused.contains("nothing was sent"), "{refused}");
    let way = format!("Owed {line} is answered with reply_to 1");
    assert!(refused.contains(&way), "{refused}");
    assert_eq!(owed_lines(chain, world.agent), lines);
}

#[test]
fn a_conversation_closed_before_answering_hands_it_to_the_live_one() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "remember the deploy", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let [line] = lines[..] else {
        panic!("{lines:?}")
    };
    let second = renewed(chain, &Op::NewThread { agent: world.agent });
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(thread_row(chain, first).closed);
    let carried = heard_saying(chain, second, "remember the deploy");
    let [carried] = &carried[..] else {
        panic!("{carried:?}")
    };
    let from = format!("heard owed={line} closed={first} ");
    assert!(carried.starts_with(&from), "{carried}");
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_line_answered_elsewhere_is_let_go_at_the_turns_end() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened("m1", "fix the build", Some(WINDOW));
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(asked_again(chain, first).is_empty());
    assert!(called(chain).is_empty());
}

#[test]
fn a_mark_answers_it_without_a_post() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    assert!(!owed_lines(chain, world.agent).is_empty());
    assert_eq!(settlement(chain, first), None);
    world.answered();
    assert_eq!(settlement(chain, first), Some(crate::Settlement::Marked));
    assert!(owed_lines(chain, world.agent).is_empty());
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(asked_again(chain, first).is_empty());
}

#[test]
fn a_mark_that_closes_nothing_is_refused_naming_what_stands_in_that_conversation() {
    let world = world();
    let chain = &world.chain;
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let marks = |id: &str, anchor: serde_json::Value, seq: u64| {
        let resource = json!({ "program": chat::PROGRAM, "kind": "room", "id": id });
        let at = serde_json::from_value(json!({ "resource": resource, "anchor": anchor })).unwrap();
        let marked = Op::Answered { at, seq };
        chain.submit(signed(&key_of(world.agent)), harness(), &marked)
    };
    let another_thread = json!([{ "kind": "message", "id": "7" }]);
    let no_such_part = json!([{ "kind": "thread", "id": "1" }]);
    for (anchor, seq) in [(another_thread, 9), (no_such_part, 9), (json!([]), 0)] {
        let refused = marks("general", anchor, seq).unwrap_err().message;
        assert!(refused.contains("nothing was marked"), "{refused}");
        let stands = "what you owe in that conversation is seq 1 at {\"resource\"";
        assert!(refused.contains(stands), "{refused}");
        assert_eq!(owed_lines(chain, world.agent), lines);
    }
    let elsewhere = marks("j-a", json!([]), 9).unwrap_err().message;
    assert!(
        elsewhere.contains("you owe none in that conversation"),
        "{elsewhere}"
    );
    marks("general", json!([]), 1).unwrap();
    assert!(owed_lines(chain, world.agent).is_empty());
    let again = marks("general", json!([]), 1).unwrap_err().message;
    assert!(
        again.contains("you owe none in that conversation"),
        "{again}"
    );
}

#[test]
fn a_post_at_its_place_answers_it_unnamed_and_one_elsewhere_does_not() {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    let elsewhere = json!({ "at": room_at("j-a"), "text": "noting it" });
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", elsewhere)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    assert_eq!(owed_lines(chain, world.agent), lines);
    chain.at(5, 0);
    let here = json!({ "at": room_at("general"), "text": "on it" });
    model_says(
        chain,
        json!([tool_use("toolu_b", "post", here)]),
        "tool_use",
    );
    chain.at(6, 0);
    let_call_run(chain, "toolu_b");
    assert!(owed_lines(chain, world.agent).is_empty());
}

/// The agent posts at the place `pick` takes of those where its ask is told answered: that lets the
/// ask's line go exactly where the place is one of them.
fn posts_at(is_one: bool, pick: impl Fn(&[Place]) -> Option<Place>) {
    let world = world();
    let chain = &world.chain;
    room(&world, "j-a");
    let thread = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let gists = || super::gists::told(chain, thread, 1).concat();
    let asked = gists().into_iter().find_map(|told| match told {
        crate::GistTold::Asked(asked) => Some(asked.answered_at),
        _ => None,
    });
    let places = asked.expect("the ask is told");
    let at = pick(&places).unwrap_or_else(|| panic!("{places:?}"));
    assert_eq!(places.contains(&at), is_one);
    let mut post = json!({ "at": room_at(&at.room()), "text": "on it" });
    if let Place::Thread { root, .. } = &at {
        post["reply_to"] = json!(root);
    }
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("toolu_a", "post", post)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "toolu_a");
    let posted = gists().into_iter().find_map(|told| match told {
        crate::GistTold::Posted { at, .. } => at,
        _ => None,
    });
    assert_eq!(posted, Some(at));
    assert_eq!(
        settlement(chain, thread),
        is_one.then_some(crate::Settlement::Replied {
            time: chain.env(PROGRAM).time
        })
    );
    assert_eq!(owed_lines(chain, world.agent).is_empty(), is_one);
}

#[test]
fn a_post_answers_an_ask_at_each_place_its_gist_names_and_at_no_other() {
    let its_thread = |place: &&Place| matches!(place, Place::Thread { .. });
    let its_room = |place: &&Place| matches!(place, Place::Channel { .. });
    posts_at(true, |places| places.iter().find(its_thread).cloned());
    posts_at(true, |places| places.iter().find(its_room).cloned());
    posts_at(false, |_| {
        Some(Place::Channel {
            channel: "j-a".into(),
        })
    });
}

fn held_by(chain: &MockChain, lines: &[u64]) -> Vec<Option<u64>> {
    let id = harness();
    let ctx = chain.host(&id).exec(chain.env(&id));
    let record = |line: &u64| crate::owed::RECORDS.get(&ctx, line).unwrap();
    lines
        .iter()
        .map(|line| record(line).and_then(|record| record.held_by))
        .collect()
}

#[test]
fn work_opened_at_its_place_takes_what_its_opener_owes_there() {
    let world = world();
    let chain = &world.chain;
    let first = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    let place = Place::Resource {
        resource: ::conversations::Resource::new(chat::PROGRAM, "room", "general"),
        root: Some(1),
    };
    let open = Op::OpenWork {
        thread: first,
        place,
        handoff: "fix the build there".into(),
    };
    let opened = chain
        .submit(signed(&key_of(world.agent)), harness(), &open)
        .unwrap();
    let work: u64 = abi::decode(&opened).unwrap();
    assert_eq!(held_by(chain, &lines), vec![Some(work); lines.len()]);
}

#[test]
fn work_opened_at_a_part_takes_what_its_opener_owes_at_that_part() {
    let (world, first) = asked_on_a_block();
    let chain = &world.chain;
    let lines = owed_lines(chain, world.agent);
    assert_eq!(held_by(chain, &lines), [Some(first)]);
    let open = Op::OpenWork {
        thread: first,
        place: Place::Part {
            at: block("5"),
            root: None,
        },
        handoff: "say whether it is right".into(),
    };
    let opened = chain
        .submit(signed(&key_of(world.agent)), harness(), &open)
        .unwrap();
    let work: u64 = abi::decode(&opened).unwrap();
    assert_eq!(held_by(chain, &lines), [Some(work)]);
}

fn said_in_a_room_of_ada_and_another(world: &World) -> (AccountNumber, ::conversations::MsgRow) {
    let chain = &world.chain;
    let named = identity::Op::CreateAgent {
        name: "Vale".into(),
    };
    let vale = number(identity_op(chain, ADA, named).unwrap());
    let open = chat::Op::CreateDmChannel {
        counterpart: vale,
        name: "ada and vale".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let direct = chat::dm_channel_id(world.ada, vale);
    world.post_owing(ADA, &direct, "d1", "between us");
    let roots = ::conversations::Query::Roots {
        at: ::conversations::Address::of(chat::room(&direct)),
        viewer: vec![],
        page: PageRequest::first(1),
    };
    let ::conversations::Reply::Roots(said) =
        chain.query(::conversations::PROGRAM, &roots).unwrap()
    else {
        panic!("conversations answers a room's messages")
    };
    (vale, said.items[0].clone())
}

pub(super) fn owing_in_a_room_it_does_not_read(world: &World) -> u64 {
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "fix the build", Some(WINDOW));
    let (_, said) = said_in_a_room_of_ada_and_another(world);
    let [line] = owed_lines(chain, world.agent)[..] else {
        panic!("one record")
    };
    let id = harness();
    let ctx = chain.host(&id).exec(chain.env(&id));
    let mut record = crate::owed::RECORDS.get(&ctx, &line).unwrap().unwrap();
    record.message_id = said.message_id;
    crate::owed::RECORDS.put(&ctx, &line, &record);
    thread
}

fn stopped(chain: &MockChain, thread: u64) -> bool {
    told(chain, thread)
        .iter()
        .any(|body| body.text().contains("the agent stopped"))
}

#[test]
fn a_message_is_owed_only_by_an_agent_that_reads_where_it_was_said() {
    let world = world();
    let (vale, said) = said_in_a_room_of_ada_and_another(&world);
    let id = harness();
    let ctx = world.chain.host(&id).query(world.chain.env(&id));
    let owes = |agent| crate::owed::owed_for(&ctx, agent, &message_of(&said)).unwrap();
    assert!(owes(vale));
    assert!(!owes(world.agent));
}

#[test]
fn a_message_its_agent_no_longer_reads_is_owed_no_more_and_stops_no_turn() {
    let world = world();
    let chain = &world.chain;
    let thread = owing_in_a_room_it_does_not_read(&world);
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(!stopped(chain, thread));
    assert!(owed_lines(chain, world.agent).is_empty());
    assert!(asked_again(chain, thread).is_empty());
}

#[test]
fn a_conversation_owing_a_message_its_agent_no_longer_reads_still_closes() {
    let world = world();
    let chain = &world.chain;
    let first = owing_in_a_room_it_does_not_read(&world);
    let second = renewed(chain, &Op::NewThread { agent: world.agent });
    chain.at(3, 0);
    ends(chain, "Noted.");
    assert!(!stopped(chain, first));
    assert!(thread_row(chain, first).closed);
    assert!(owed_lines(chain, world.agent).is_empty());
    assert!(heard_saying(chain, second, "fix the build").is_empty());
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Heard {
    Told(subscriber_trait::Announcement),
}

const HEARER: &str = "hearer";
const HEARD: store::Item<Vec<subscriber_trait::Announcement>> = store::Item::new("heard");

struct Hearer;

impl ::program::Program for Hearer {
    const NAME: &'static str = HEARER;
    type Op = Heard;
    type Query = ();
    type Reply = Vec<subscriber_trait::Announcement>;

    fn execute(ctx: &::program::ExecCtx, Heard::Told(activity): Heard) -> Result<(), Error> {
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(activity);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

fn listened_to() -> World {
    let mut world = world();
    world.chain.seat::<Hearer>(HEARER);
    let subscribe = ::subscriptions::Op::Subscribe {
        address: ducklink::path(PROGRAM, &["owed"]).unwrap(),
        deliver: vec![0],
    };
    let hearer = Origin::Program(HEARER.into());
    (world.chain)
        .submit(hearer, ::subscriptions::PROGRAM, &subscribe)
        .unwrap();
    world
}

fn announced(chain: &MockChain) -> Vec<(String, String)> {
    chain.at(chain.env(PROGRAM).height + 2, 0);
    let heard: Vec<subscriber_trait::Announcement> = chain.query(HEARER, &()).unwrap();
    let read = heard.into_iter().map(|mut said| {
        assert_eq!(said.by, None, "Now shows what the agent did last, not this");
        (said.addresses.remove(0), said.kind)
    });
    read.collect()
}

fn of_the_answer(
    agent: AccountNumber,
    to: &str,
    owed: u64,
    kinds: &[&str],
) -> Vec<(String, String)> {
    let (agent, owed) = (agent.to_string(), owed.to_string());
    let address = ducklink::path(PROGRAM, &["owed", &agent, to, &owed]).unwrap();
    let said = kinds
        .iter()
        .map(|kind| (address.clone(), (*kind).to_owned()));
    said.collect()
}

#[test]
fn an_answer_a_person_waits_for_is_announced_as_it_is_asked_and_as_it_is_given() {
    let world = listened_to();
    let chain = &world.chain;
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    answers(chain, "general", "toolu_p", &lines);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    let went = of_the_answer(world.agent, "people", lines[0], &["asked", "ended"]);
    assert_eq!(announced(chain), went);
}

#[test]
fn an_answer_that_never_came_is_announced_as_one_that_could_not_be_had() {
    let world = listened_to();
    let chain = &world.chain;
    world.opened_owing("m1", "fix the build", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    ends(chain, "Noted.");
    chain.at(4, 0);
    ends(chain, "Still noted.");
    let went = of_the_answer(world.agent, "people", lines[0], &["asked", "errored"]);
    assert_eq!(announced(chain), went);
}

#[test]
fn an_answer_another_agent_waits_for_is_announced_apart_from_what_people_wait_for() {
    let world = listened_to();
    let chain = &world.chain;
    agent_says(chain, "m1", &format!("<@{}> run the tests", world.agent));
    let lines = owed_lines(chain, world.agent);
    let went = of_the_answer(world.agent, "others", lines[0], &["asked"]);
    assert_eq!(announced(chain), went);
}

const MANY: u64 = 1_000;

fn owes(world: &World, many: u64) -> (u64, Vec<u64>) {
    let thread = world.opened_owing("m1", "fix the build", Some(WINDOW));
    for n in 1..many {
        let asks = world.asks("and what of this?");
        world.post_owing(ADA, "general", &format!("more-{n}"), &asks);
    }
    let owed = owed_lines(&world.chain, world.agent);
    assert_eq!(owed.len() as u64, many);
    (thread, owed)
}

#[test]
fn a_conversation_that_owes_a_thousand_answers_ends_them_a_page_at_a_time_and_answers_the_next() {
    let world = world();
    let chain = &world.chain;
    let (thread, owed) = owes(&world, MANY);
    for height in 3..MANY {
        chain.at(height, 0);
        if !called(chain).is_empty() {
            ends(chain, "Noted.");
        }
        if owed_lines(chain, world.agent).is_empty() {
            break;
        }
    }
    let pages = asked_again(chain, thread);
    let longest = pages.iter().map(Vec::len).max().unwrap();
    assert!(longest as u64 <= store::LISTED, "{longest} in one notice");
    let mut asked = pages.concat();
    asked.sort_unstable();
    assert_eq!(asked, owed, "each is asked for once more, and once");
    let rests = chain.env(PROGRAM).height + 2;
    chain.at(rests, 0);
    let asks = world.asks("are you there?");
    world.post_owing(ADA, "general", "last", &asks);
    chain.at(rests + 1, 0);
    answers(chain, "general", "toolu_l", &[]);
    chain.at(rests + 2, 0);
    let_call_run(chain, "toolu_l");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn one_post_that_answers_many_pages_of_messages_has_each_told_as_over() {
    let pages = 10;
    let many = pages * store::LISTED;
    let world = listened_to();
    let chain = &world.chain;
    owes(&world, many);
    chain.at(3, 0);
    answers(chain, "general", "toolu_p", &[]);
    chain.at(4, 0);
    let_call_run(chain, "toolu_p");
    assert!(owed_lines(chain, world.agent).is_empty());
    chain.at(chain.env(PROGRAM).height + pages, 0);
    let ended = announced(chain)
        .into_iter()
        .filter(|(_, kind)| kind == "ended");
    assert_eq!(ended.count() as u64, many);
}
