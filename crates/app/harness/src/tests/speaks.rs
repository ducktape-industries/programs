//! A thread belongs to the first conversation of an agent that wrote there: whoever writes there goes
//! on with that one, whatever is linked or bound around it, until it passes the thread on. In a room
//! the agent's settings open to all of its conversations another posts there too, and the one that has
//! the thread hears the post; anywhere else its words are handed to that one (`errands`).
use super::buried::{
    another_agent, answer_above, answer_in_the_thread, asked_in_the_thread, heard, in_thread,
    in_thread_of, link_in, opened, ten_minutes_later,
};
use super::covers::{asks_at, job, opened_for, seat_work, takes_in};
use super::places::{channel, opened_at, post};
use super::post_facts::facts;
use super::refusals::line as message;
use super::schedule::{refused, schemed_and_linked, succeeded, turn};
use super::*;

/// Ada asked in a thread of general and `first` answered her there; `task` is another conversation of
/// the agent's, whose task takes that thread in.
pub(super) struct Talk {
    pub(super) world: World,
    pub(super) first: u64,
    pub(super) task: u64,
}

pub(super) fn talking() -> Talk {
    talks_in(schemed_and_linked())
}

/// General is a room each conversation of the agent's may post in.
fn talking_where_each_may_post() -> Talk {
    let world = schemed_and_linked();
    opens_general(&world, &md(&scout()));
    talks_in(world)
}

/// Lets each conversation of the agent post in general, beside what else its settings say.
pub(super) fn opens_general(world: &World, settings: &str) {
    let posting = crate::config::PromptConfig {
        also_posts_in: vec!["general".into()],
        ..crate::config::PromptConfig::parse(settings.as_bytes()).unwrap()
    };
    commit(&world.chain, ADA, CONFIG, &posting.write());
}

fn talks_in(mut world: World) -> Talk {
    seat_work(&mut world);
    let first = asked_in_the_thread(&world);
    turn(&world, 3, &[("f1", "post", answer_in_the_thread())]);
    succeeded(&world.chain, first, "f1");
    let task = opened_for(&world, "task");
    takes_in(&world, "task", in_the_thread());
    Talk { world, first, task }
}

fn in_the_thread() -> ::conversations::Address {
    ::conversations::Address::in_thread(chat::room("general"), Some(1))
}

pub(super) fn asks_the_task(world: &World) {
    asks_at(world, "task", "t0", &world.asks("say how it went"));
}

pub(super) fn posts_there(world: &World, conversation: u64, at: u64, call: &str, text: &str) {
    calls(
        world,
        conversation,
        at,
        (call, "post", into_the_thread(text)),
    );
}

/// The conversation is asked at this block and makes one call, which does what it asks.
pub(super) fn calls(world: &World, conversation: u64, at: u64, made: (&str, &str, Value)) {
    let call = made.0;
    tries(world, conversation, at, made);
    succeeded(&world.chain, conversation, call);
}

pub(super) fn tries(
    world: &World,
    conversation: u64,
    at: u64,
    (call, tool, input): (&str, &str, Value),
) {
    let chain = &world.chain;
    let time = chain.env(PROGRAM).time;
    chain.at(at, time);
    let host = chain.host(PROGRAM);
    let its_own = crate::turns::delivered(&host.query(chain.env(PROGRAM)), conversation);
    let asked = called(chain)
        .into_iter()
        .find(|asked| asked.delivery == its_own)
        .expect("it is asked");
    let says = json!([tool_use(call, tool, input)]);
    answer(chain, &asked, Answer::Output(reply(says, "tool_use", 10)));
    chain.at(at + 1, time);
    let_call_run(chain, call);
}

pub(super) const RESULT: &str = "It **builds** again.\n\nHere is why it did not, in more words than one line of a room holds, since whoever asked for it reads all of it right where they asked.";
pub(super) const ITS_END: &str = "right where they asked.";

pub(super) fn into_the_thread(text: &str) -> Value {
    json!({ "at": room_at("general"), "reply_to": 1, "text": text })
}

pub(super) fn turns_of(chain: &MockChain, conversation: u64) -> usize {
    let made = frames(chain, conversation).into_iter();
    made.filter(|body| matches!(body, Body::Turn { .. }))
        .count()
}

pub(super) fn the_thread() -> Place {
    thread_in_general(1)
}

pub(super) fn thread_in_general(root: u64) -> Place {
    Place::Thread {
        channel: "general".into(),
        root,
    }
}

pub(super) fn general() -> Place {
    Place::Channel {
        channel: "general".into(),
    }
}

pub(super) fn binds(world: &World, conversation: u64, place: Place) -> Result<Vec<u8>, Error> {
    let bind = Op::Bind {
        thread: conversation,
        place,
    };
    world.chain.submit(signed(ADA), PROGRAM, &bind)
}

/// Two conversations of the agent's, each opened for a task of its own, and general with two threads.
pub(super) struct Tasks {
    pub(super) world: World,
    pub(super) first: u64,
    pub(super) second: u64,
}

pub(super) fn two_tasks() -> Tasks {
    let mut world = schemed_and_linked();
    seat_work(&mut world);
    let [first, second] = ["first", "second"].map(|task| opened_for(&world, task));
    Tasks {
        world,
        first,
        second,
    }
}

/// The first of the two is bound to both threads beside its task.
fn bound_to_two_threads() -> Tasks {
    let tasks = two_tasks();
    let world = &tasks.world;
    world.post(ADA, "general", "m1", "the build is red");
    world.post(ADA, "general", "m2", "the docs are old");
    for root in [1, 2] {
        binds(world, tasks.first, thread_in_general(root)).unwrap();
    }
    tasks
}

/// The messages a conversation owes an answer, by their numbers.
pub(super) fn owes(world: &World, conversation: u64) -> Vec<u64> {
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let held = crate::owed::held_by(&ctx, conversation).unwrap();
    held.into_iter().map(|(_, record)| record.seq).collect()
}

fn answers_the_thread(world: &World) -> Vec<AccountNumber> {
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let general = chat::room("general").key();
    let answering = crate::answering::at(&ctx, &general, Some(1)).unwrap();
    answering.at_its_part
}

fn added_to(world: &World, conversation: u64) -> Vec<String> {
    let asked = Query::BoundPlaces {
        conversation,
        page: PageRequest::every(),
    };
    let Reply::BoundPlaces(Some(places)) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers where a conversation is bound")
    };
    let mut added: Vec<String> = places.added.items.iter().map(Place::key).collect();
    added.sort();
    added
}

fn listed_in_general(world: &World) -> Vec<u64> {
    let asked = Query::BoundHere {
        at: ::conversations::Address::of(chat::room("general")),
        page: PageRequest::every(),
    };
    let Reply::BoundHere(bound) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what is bound at a place")
    };
    let bound = bound.items.into_iter();
    bound.map(|bound| bound.conversation).collect()
}

pub(super) fn into_it() -> Value {
    json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [{ "kind": "message", "id": "1" }] })
}

pub(super) fn above_it() -> Value {
    json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] })
}

pub(super) fn said_by(at: Value, id: &str, text: &str) -> Value {
    json!({ "post_text": { "at": at, "message_id": id, "text": text } })
}

pub(super) fn booked(height: u64, op: Value) -> Value {
    json!({ "height": height, "program": ::conversations::PROGRAM, "op": op })
}

pub(super) fn to_harness(op: Value) -> Value {
    json!({ "program": PROGRAM, "op": op })
}

pub(super) fn to_conversations(op: Value) -> Value {
    json!({ "program": ::conversations::PROGRAM, "op": op })
}

/// What a command on a computer is answered for an op it sends in a conversation.
pub(super) fn by_a_command(
    world: &World,
    thread: u64,
    op: Value,
) -> workspace_trait::CarriedAnswer {
    let chain = &world.chain;
    let sent_before = carried(chain, thread).len();
    let carried_op = workspace_trait::Carried {
        call: 1,
        agent: world.agent,
        program: ::conversations::PROGRAM.into(),
        request: workspace_trait::CarriedRequest::Op(op.to_string()),
        ask: format!("ask-{sent_before}"),
    };
    sent_by_a_command(chain, thread, "s1", carried_op);
    let last = carried(chain, thread).pop().expect("it is kept");
    last.answer.expect("it is answered")
}

fn carried(chain: &MockChain, thread: u64) -> Vec<CarriedOp> {
    let asked = Query::Carried {
        thread,
        call: "s1".into(),
        page: PageRequest::every(),
    };
    let Reply::Carried(sent) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what a command sent")
    };
    sent.items
}

pub(super) fn said_there(chain: &MockChain) -> Vec<String> {
    let asked = ::conversations::Query::Thread {
        resource: chat::room("general"),
        root_seq: 1,
        viewer: Vec::new(),
        page: PageRequest::every(),
    };
    let ::conversations::Reply::Thread { replies, .. } =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("conversations answers a thread")
    };
    let replies = replies.items.into_iter();
    replies.map(|row| row.message_id).collect()
}

/// The conversations rest from this block on, with nothing left that they owe; one that has work is
/// asked once more before it does.
pub(super) fn rests(world: &World, mut at: u64) {
    let chain = &world.chain;
    world.answered();
    chain.at(at, 0);
    while !called(chain).is_empty() {
        for asked in called(chain) {
            let words = json!([{ "type": "text", "text": "Done." }]);
            let said = Answer::Output(reply(words, "end_turn", 10));
            answer(chain, &asked, said);
        }
        at += 1;
        chain.at(at, 0);
    }
}

#[test]
fn what_another_posts_where_each_may_stands_whole_and_the_talk_goes_on_with_the_first() {
    let Talk { world, first, task } = talking_where_each_may_post();
    let chain = &world.chain;
    let before = said_there(chain);
    let turns = turns_of(chain, first);
    asks_the_task(&world);
    posts_there(&world, task, 5, "t1", RESULT);

    let id = format!("harness-{task}-t1");
    let result = message(chain, id.clone()).expect("it is said");
    assert_eq!(result.thread, Some(1));
    assert_eq!(result.blocks, ::conversations::parse_message(RESULT));
    assert_eq!(said_there(chain), [before, vec![id.clone()]].concat());
    let from = facts(chain, vec![id], PageRequest::every());
    assert_eq!(from.items[0].conversation, task, "it says which wrote it");

    let told = frames(chain, first)
        .into_iter()
        .find_map(|body| match body {
            Body::Harness {
                notice:
                    HarnessNotice::SaidByAnother {
                        conversation,
                        place,
                        seq,
                        text,
                        ..
                    },
            } => Some((conversation, place, seq, text)),
            _ => None,
        });
    let (writer, place, seq, text) = told.expect("the first hears it");
    assert_eq!((writer, place, seq), (task, the_thread(), result.seq));
    assert!(text.ends_with(ITS_END), "{text}");
    chain.at(8, 0);
    assert!(thread_row(chain, first).asking == crate::Asking::Idle);
    assert_eq!(turns_of(chain, first), turns, "it is asked nothing");

    in_thread(&world, ADA, "m3", "thanks, tag it too");
    assert!(heard(chain, first, "tag it too"));
    assert!(!heard(chain, task, "tag it too"));
}

#[test]
fn what_another_posts_leaves_the_first_its_own_answer_there_and_no_turn_for_the_post() {
    let Talk { world, first, task } = talking_where_each_may_post();
    let chain = &world.chain;
    asks_the_task(&world);
    in_thread(&world, ADA, "m3", "and the docs?");
    let owed = owes(&world, first);
    assert_eq!(owed.len(), 1);
    posts_there(&world, task, 5, "t1", RESULT);
    assert_eq!(owes(&world, first), owed);
    assert_eq!(thread_row(chain, first).held, 1, "it is asked right now");
    let turns = turns_of(chain, first);
    rests(&world, 8);
    assert_eq!(thread_row(chain, first).held, 0);
    assert!(heard(chain, first, ITS_END));
    assert_eq!(turns_of(chain, first), turns + 1, "the one it was asked");
}

#[test]
fn an_agent_that_asked_the_first_waits_for_its_answer_whatever_another_posts_there() {
    let Talk { world, first, task } = talking_where_each_may_post();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    let asking = opened(&world, chief, the_thread());
    asks_the_task(&world);
    in_thread(&world, &key_of(chief), "c1", &world.asks("is it tagged?"));
    posts_there(&world, task, 5, "t1", RESULT);
    assert!(!heard(chain, asking, ITS_END));
    posts_there(&world, first, 8, "f2", "it is tagged");
    assert!(heard(chain, asking, "it is tagged"));
}

#[test]
fn what_another_says_above_a_buried_thread_is_heard_by_the_one_that_has_it() {
    let Talk { world, first, task } = talking_where_each_may_post();
    let chain = &world.chain;
    ten_minutes_later(&world);
    asks_the_task(&world);
    turn(&world, 5, &[("t1", "post", into_the_thread(RESULT))]);
    let told = refused(chain, task, "t1");
    assert!(told.contains("is buried"), "{told}");
    let text = format!("{} {RESULT}", link_in(&told));
    turn(&world, 7, &[("t2", "post", answer_above(&text, &[]))]);
    succeeded(chain, task, "t2");
    assert!(heard(chain, first, ITS_END));
}

#[test]
fn a_post_that_is_refused_is_kept_as_nobodys_and_leaves_the_one_that_has_its_id_as_it_was() {
    let Talk { world, first, task } = talking_where_each_may_post();
    let chain = &world.chain;
    in_thread(&world, ADA, "m3", "say it to all of us");
    let calls = [("f2", "mine"), ("f3", "m1")].map(|(call, id)| {
        let op = to_conversations(said_by(above_it(), id, "it builds"));
        (call, "network_call", op)
    });
    turn(&world, 5, &calls);
    succeeded(chain, first, "f2");
    refused(chain, first, "f3");
    let again = by_a_command(&world, task, said_by(above_it(), "mine", "it is red"));
    assert!(
        matches!(&again, workspace_trait::CarriedAnswer::Refused(_)),
        "{again:?}"
    );
    let messages = vec!["mine".to_owned(), "m1".to_owned()];
    let kept = facts(chain, messages, PageRequest::every()).items;
    let kept: Vec<(&str, u64)> = (kept.iter())
        .map(|post| (post.message.as_str(), post.conversation))
        .collect();
    assert_eq!(kept, [("mine", first)], "m1 is Ada's");
}

#[test]
fn a_thread_is_passed_on_by_the_conversation_it_belongs_to_alone() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let place = json!({ "thread": { "channel": "general", "root": 1 } });
    let bind = to_harness(json!({ "bind": { "thread": task, "place": place } }));
    let open = to_harness(json!({ "open_thread": { "agent": world.agent, "place": place } }));
    let work = json!({ "channel": "general", "root": 1, "handoff": "answer Ada there" });
    asks_the_task(&world);
    let calls = [
        ("t1", "network_call", bind.clone()),
        ("t2", "network_call", open),
        ("t3", "open_work", work),
    ];
    turn(&world, 5, &calls);
    for (call, _, _) in calls {
        let told = refused(chain, task, call);
        assert!(told.contains("it alone passes that place on"), "{told}");
    }
    rests(&world, 7);
    channel(&world, "docs");
    let docs = opened_at(&world, "docs");
    let to_docs = to_harness(json!({ "bind": { "thread": docs, "place": place } }));
    in_thread(&world, ADA, "m3", "let the other one say it");
    let calls = [
        ("f2", "network_call", bind),
        ("f3", "network_call", to_docs),
    ];
    turn(&world, 12, &calls);
    let told = refused(chain, first, "f2");
    let stays = "stays with the one that talks in that room";
    assert!(told.contains(stays), "{told}");
    succeeded(chain, first, "f3");
    rests(&world, 14);
    in_thread(&world, ADA, "m4", "how did it go");
    assert!(heard(chain, docs, "how did it go"));
    assert!(!heard(chain, first, "how did it go"));
}

#[test]
fn a_thread_it_was_bound_to_is_passed_on_with_what_it_owes_there_and_it_keeps_its_other_places() {
    let Tasks {
        world,
        first,
        second,
    } = bound_to_two_threads();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    chain.at(2, 0);
    opened(&world, chief, the_thread());
    assert_eq!(answers_the_thread(&world), [world.agent, chief]);
    in_thread(&world, ADA, "m3", &world.asks("fix the build"));
    in_thread_of(&world, 2, ADA, "m4", &world.asks("mend the docs"));
    assert_eq!(owes(&world, first), [3, 4]);

    binds(&world, second, the_thread()).unwrap();
    assert_eq!(added_to(&world, first), ["chat/general/2"]);
    assert_eq!(added_to(&world, second), ["chat/general/1"]);
    assert_eq!(listed_in_general(&world).len(), 3, "the first is there yet");
    assert_eq!(owes(&world, first), [4]);
    assert_eq!(owes(&world, second), [3]);
    assert!(heard(chain, second, "fix the build"));
    assert!(!heard(chain, second, "mend the docs"));
    assert_eq!(answers_the_thread(&world), [world.agent, chief]);

    in_thread(&world, ADA, "m5", &world.asks("and the tests"));
    in_thread_of(&world, 2, ADA, "m6", &world.asks("and the guide"));
    asks_at(&world, "first", "t1", &world.asks("go on"));
    assert!(heard(chain, second, "and the tests"));
    assert!(!heard(chain, first, "and the tests"));
    assert!(heard(chain, first, "and the guide"));
    assert!(heard(chain, first, "go on"));

    binds(&world, second, thread_in_general(2)).unwrap();
    assert!(added_to(&world, first).is_empty());
    assert!(!listed_in_general(&world).contains(&first), "it has none");
}

#[test]
fn a_place_is_passed_on_from_the_conversation_bound_there_and_taken_from_no_other() {
    let Tasks {
        world,
        first,
        second,
    } = bound_to_two_threads();
    let chain = &world.chain;
    binds(&world, first, general()).unwrap();
    let thread = json!({ "thread": { "channel": "general", "root": 1 } });
    let room = json!({ "channel": { "channel": "general" } });
    let bind = |place: &Value| to_harness(json!({ "bind": { "thread": second, "place": place } }));
    let work = |mut place: Value| {
        place["handoff"] = "answer Ada there".into();
        place
    };
    asks_at(&world, "second", "t1", &world.asks("take general"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let calls = [
        ("s1", "network_call", bind(&thread)),
        ("s2", "network_call", bind(&room)),
        ("s3", "open_work", work(thread["thread"].clone())),
        ("s4", "open_work", work(room["channel"].clone())),
    ];
    turn(&world, 3, &calls);
    for (call, _, _) in &calls {
        let told = refused(chain, second, call);
        assert!(told.contains("it alone passes that place on"), "{told}");
    }
    rests(&world, 5);

    in_thread_of(&world, 2, ADA, "m3", &world.asks("pass general on"));
    let calls = [
        ("f1", "network_call", bind(&room)),
        ("f2", "network_call", bind(&thread)),
        (
            "f3",
            "open_work",
            json!({ "channel": "general", "root": 2, "handoff": "the docs" }),
        ),
    ];
    turn(&world, 12, &calls);
    for (call, _, _) in &calls {
        succeeded(chain, first, call);
    }
    assert!(added_to(&world, first).is_empty());
    assert_eq!(added_to(&world, second), ["chat/general", "chat/general/1"]);
    in_thread_of(&world, 2, ADA, "m4", &world.asks("mend the docs"));
    let hears_it = |one: &u64| heard(chain, *one, "mend the docs");
    let hearing: Vec<u64> = (world.threads().iter())
        .map(|row| row.id)
        .filter(hears_it)
        .collect();
    let [work] = hearing[..] else {
        panic!("one hears it: {hearing:?}")
    };
    assert!(![first, second].contains(&work), "the work conversation");
    assert_eq!(owes(&world, work), [3, 4]);
}

#[test]
fn the_place_a_conversation_was_opened_for_goes_to_another_once_it_is_closed() {
    let Tasks {
        world,
        first,
        second,
    } = bound_to_two_threads();
    world.post(ADA, "general", "m3", "the tests are slow");
    let third = opened(&world, world.agent, thread_in_general(3));
    binds(&world, third, general()).unwrap();
    let told = binds(&world, second, thread_in_general(3)).unwrap_err();
    assert!(told.message.contains("was opened for"), "{}", told.message);
    in_thread_of(&world, 3, ADA, "m4", &world.asks("make them fast"));
    assert!(heard(&world.chain, third, "make them fast"));

    let close = Op::Close { thread: third };
    world.chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    binds(&world, second, thread_in_general(3)).unwrap();
    in_thread_of(&world, 3, ADA, "m5", &world.asks("by tomorrow"));
    assert!(heard(&world.chain, second, "by tomorrow"));
    assert!(!heard(&world.chain, first, "by tomorrow"));
}

#[test]
fn a_thread_goes_to_the_canonical_conversation_as_to_any_other() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    binds(&world, task, the_thread()).unwrap();
    in_thread(&world, ADA, "m3", "say it to the task");
    assert!(heard(chain, task, "say it to the task"));
    binds(&world, first, the_thread()).unwrap();
    assert!(added_to(&world, task).is_empty());
    in_thread(&world, ADA, "m4", "and now to the first");
    assert!(heard(chain, first, "and now to the first"));
    assert!(!heard(chain, task, "and now to the first"));
}

/// The giver answers in a thread of general, owes an answer there and one above it, and then general is
/// passed on: answers the messages it owed, the one in the thread first.
fn passes_general_on(world: &World, giver: u64, to: u64) -> [u64; 2] {
    let chain = &world.chain;
    binds(world, giver, general()).unwrap();
    world.post(ADA, "general", "m1", "the build is red");
    in_thread(world, ADA, "m2", &world.asks("fix it"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    turn(world, 3, &[("f1", "post", answer_in_the_thread())]);
    succeeded(chain, giver, "f1");
    in_thread(world, ADA, "m3", &world.asks("tag it too"));
    world.post_owing(ADA, "general", "m4", &world.asks("the docs are old"));
    let owed = owes(world, giver).try_into().expect("it owes both");
    binds(world, to, general()).unwrap();
    owed
}

#[test]
fn a_room_is_passed_on_but_for_the_threads_a_giver_opened_for_a_room_talks_in() {
    let Tasks { world, second, .. } = two_tasks();
    let chain = &world.chain;
    channel(&world, "docs");
    let giver = opened_at(&world, "docs");
    let [in_the_thread, above] = passes_general_on(&world, giver, second);
    assert_eq!(owes(&world, giver), [in_the_thread]);
    assert_eq!(owes(&world, second), [above]);
    in_thread(&world, ADA, "m5", "and the changelog");
    assert!(heard(chain, giver, "and the changelog"));
    assert!(!heard(chain, second, "and the changelog"));
}

#[test]
fn a_giver_opened_for_something_else_gives_up_its_threads_with_the_room() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    let chain = &world.chain;
    let owed = passes_general_on(&world, first, second);
    assert!(owes(&world, first).is_empty());
    let mut goes_along = owes(&world, second);
    goes_along.sort();
    assert_eq!(goes_along, owed);
    in_thread(&world, ADA, "m5", "and the changelog");
    assert!(heard(chain, second, "and the changelog"));
    assert!(!heard(chain, first, "and the changelog"));
}

#[test]
fn the_words_that_opened_a_thread_go_with_it() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    binds(&world, first, general()).unwrap();
    world.post_owing(ADA, "general", "m1", &world.asks("the build is red"));
    binds(&world, first, the_thread()).unwrap();
    assert_eq!(owes(&world, first), [1]);
    binds(&world, second, the_thread()).unwrap();
    assert!(owes(&world, first).is_empty());
    assert_eq!(owes(&world, second), [1]);
    assert!(heard(&world.chain, second, "the build is red"));
}

#[test]
fn work_given_at_a_place_goes_with_it() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    let third = Place::Resource {
        resource: job("third"),
        root: None,
    };
    binds(&world, first, third.clone()).unwrap();
    let gives = || {
        let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
        let row = crate::agents::thread(&ctx, first).unwrap();
        crate::given::given(&ctx, &row, &third.key());
    };
    let carries = |one: u64| {
        let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
        crate::given::carries(&ctx, one, &third.key())
    };
    gives();
    assert_eq!([first, second].map(carries), [true, false]);
    binds(&world, second, third.clone()).unwrap();
    assert_eq!([first, second].map(carries), [false, true]);
}

#[test]
fn it_goes_on_in_its_thread_once_another_is_bound_to_the_room() {
    let Talk { world, first, .. } = talking();
    let chain = &world.chain;
    let room = opened_at(&world, "general");
    in_thread(&world, ADA, "m3", "and the docs?");
    assert!(heard(chain, first, "and the docs?"));
    assert!(!heard(chain, room, "and the docs?"));
    let calls = [
        ("f2", "network_call", post("d1", "general", Some(1))),
        ("f3", "network_call", post("d2", "general", Some(1))),
    ];
    turn(&world, 5, &calls);
    for (call, _, _) in calls {
        succeeded(chain, first, call);
    }
}
