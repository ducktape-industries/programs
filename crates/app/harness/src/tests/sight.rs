//! What anyone but the people of a private conversation is answered about an agent's work there: that
//! it goes on, when and with which tools, and one line in place of every word, on each query a screen
//! draws an agent's work from.
use super::conversations::{in_room, room, thread_at};
use super::gists::{kept, turn, uses};
use super::kept::done;
use super::service_tools::{as_compute, computed, filled, passed};
use super::*;
use std::collections::BTreeSet;

use ::program::ExecCtx;

use crate::bookings::NOT_DELIVERED;
use crate::calls::ANSWERED_LATE;
use crate::private_work::{
    HANDOFF_FROM, NOTED_AGAIN, PRIVATE_FROM, PRIVATE_WORK, TOPIC_SET, WALK, note_again_page,
    note_page,
};
use crate::{DraftHeld, SAID_PRIVATELY, SessionsOf, Since, Stretch, WORKS_PRIVATELY};

const ASK: &str = "Do I earn too little?";
const THOUGHT: &str = "She sounds worried.";
const NOTE: &str = "Ada earns 71000.";
const TOPIC: &str = "Ada's pay";
const ANSWER: &str = "Ask for nine percent more.";
const WORDS: [&str; 5] = [ASK, THOUGHT, NOTE, TOPIC, ANSWER];

pub(super) fn alone(world: &World) -> String {
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "private".into(),
    };
    let chain = &world.chain;
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    chat::dm_channel_id(world.ada, world.agent)
}

pub(super) fn asked_as(world: &World, reader: &[u8], asked: &Query) -> Reply {
    let chain = &world.chain;
    chain.query_as(signed(reader), PROGRAM, asked).unwrap()
}

/// Everything a screen asks of one conversation, as one text of the bytes `reader` is answered.
pub(super) fn read_by(world: &World, reader: &[u8], thread: u64) -> String {
    let agent = world.agent;
    let page = PageRequest::every;
    let asks = [
        Query::Frames {
            thread,
            page: page(),
        },
        Query::FramesFrom {
            thread,
            from: 1,
            page: page(),
        },
        Query::Held { thread },
        Query::HeldInputs {
            thread,
            page: page(),
        },
        Query::Gists {
            thread,
            from: 1,
            page: page(),
        },
        Query::GistsBetween {
            stretches: vec![Stretch {
                thread,
                since: Since::Time(0),
                to: None,
            }],
            page: PageRequest::first(50),
        },
        Query::Moments {
            thread,
            kinds: Vec::new(),
            page: PageRequest::first(50),
        },
        Query::Calls {
            thread,
            page: page(),
        },
        Query::Partial { thread },
        Query::PartialSince {
            thread,
            after: None,
            page: page(),
        },
        Query::Topic { thread },
        Query::TurnsNow {
            conversations: vec![thread],
        },
        Query::Drafts {
            held: vec![DraftHeld {
                conversation: thread,
                message: None,
                bytes: 0,
            }],
        },
        Query::AtWork { page: page() },
        Query::WorkOf {
            conversations: vec![thread],
            page: page(),
        },
        Query::Conversations {
            agent,
            page: page(),
        },
        Query::Sessions {
            agent,
            status: None,
            page: page(),
        },
        Query::SessionRows {
            of: SessionsOf::Named {
                conversations: vec![thread],
            },
            page: page(),
        },
        Query::Cards { page: page() },
        Query::AgentCard { agent },
        Query::AgentNow { agent },
        Query::Bookings {
            agent,
            page: page(),
        },
        Query::PostDetails {
            messages: vec![format!("harness-{thread}-answer")],
            page: page(),
        },
        Query::LinkPreviews(::store::labels::LinkPreviews {
            paths: vec![conversation_path(agent, thread).to_vec()],
            page: page(),
        }),
    ];
    let answers = asks.iter().map(|asked| {
        let answer = abi::encode(&asked_as(world, reader, asked));
        String::from_utf8_lossy(&answer).into_owned()
    });
    answers.collect::<Vec<_>>().join("\n")
}

fn words_in(read: &str) -> Vec<&'static str> {
    let words = WORDS.into_iter();
    words.filter(|word| read.contains(word)).collect()
}

fn latest(world: &World, reader: &[u8], thread: u64) -> String {
    let asked = Query::TurnsNow {
        conversations: vec![thread],
    };
    let Reply::TurnsNow(turns) = asked_as(world, reader, &asked) else {
        panic!("TurnsNow answers turns")
    };
    turns[0].read().unwrap().latest
}

#[test]
fn what_a_person_asks_an_agent_alone_is_read_by_those_two_in_every_answer_about_its_work() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let room = alone(&world);
    world.post(ADA, &room, "ask", ASK);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let thread = world.threads()[0].id;
    chain.at(3, 0);
    let note = json!({ "path": "/shared/pay.md", "content": NOTE });
    model_says(
        chain,
        json!([
            { "type": "text", "text": THOUGHT },
            tool_use("topic", "thread_topic", json!({ "topic": TOPIC })),
            tool_use("note", "files_write", note),
        ]),
        "tool_use",
    );
    assert_eq!(latest(&world, BO, thread), WORKS_PRIVATELY);
    assert_ne!(latest(&world, ADA, thread), WORKS_PRIVATELY);
    chain.at(4, 0);
    let_call_run(chain, "topic");
    let_call_run(chain, "note");
    chain.at(5, 0);
    let answer = json!({ "at": room_at(&room), "text": ANSWER });
    model_says(
        chain,
        json!([tool_use("answer", "post", answer)]),
        "tool_use",
    );
    chain.at(6, 0);
    let_call_run(chain, "answer");

    let agents_key = key_of(world.agent);
    for reader in [ADA, agents_key.as_slice()] {
        assert_eq!(words_in(&read_by(&world, reader, thread)), WORDS);
    }
    let read = read_by(&world, BO, thread);
    assert_eq!(words_in(&read), [""; 0]);
    assert!(read.contains(SAID_PRIVATELY));
    for told in ["files_write", "note", "answer"] {
        assert!(read.contains(told), "{told} is told of");
    }
}

pub(super) fn heard(world: &World, room: &str, text: &str) -> Body {
    heard_at(world, chat::room(room), text)
}

fn heard_at(world: &World, resource: ::conversations::Resource, text: &str) -> Body {
    let spot = Spot {
        resource,
        post: None,
        label: None,
    };
    let envelope = Envelope {
        author: Principal::Account(world.ada),
        name: "Ada".into(),
        client: None,
        why: HeardWhy::Mention,
        place: spot,
        seq: Some(1),
        thread: None,
        threads: true,
        text: text.into(),
        names: None,
    };
    let via = Via::Heard;
    Body::Heard {
        items: vec![HeardInput { envelope, via }],
    }
}

fn said(text: &str) -> Body {
    turn(vec![Said::Text(text.into())])
}

fn takes(call: &str) -> Said {
    uses(
        call,
        "files_write",
        json!({ "path": call, "content": call }),
    )
}

fn made(chain: &MockChain, thread: u64, call: &str) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let row = CallRow {
        thread,
        id: call.into(),
        tool: "files_write".into(),
        input: json!({ "path": call, "content": call }).to_string(),
        made: chain.env(PROGRAM).height,
        state: CallState::Writing,
    };
    crate::state::CALLS.put(&exec, &(thread, call.to_owned()), &row);
}

/// A canonical conversation asked in public and in private by turns, with a call of the private work
/// that ends only in public work, and a private message kept as an earlier build kept one.
fn mixed() -> (World, u64) {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Thursday." }]),
        "end_turn",
    );
    let earlier = Body::Post {
        author: Principal::Account(world.ada),
        text: format!("Ada wrote to you directly in chat channel {room}, message 5:\n{ASK}"),
    };
    let back = |call: &str, text: &str| super::gists::back(call, "files_write", json!(text), false);
    let story: [(&[&str], Vec<Body>); 5] = [
        (&[], vec![heard(&world, &room, ASK)]),
        (
            &["slow"],
            vec![
                turn(vec![Said::Text(THOUGHT.into()), takes("slow")]),
                said(ANSWER),
                heard(&world, "general", "And the notes?"),
            ],
        ),
        (
            &["notes"],
            vec![
                turn(vec![takes("notes")]),
                back("notes", "Written."),
                back("slow", NOTE),
                said("They are out."),
                heard(&world, "general", "Thanks."),
            ],
        ),
        (&[], vec![said("Welcome.")]),
        (&[], vec![earlier, said(ANSWER)]),
    ];
    for (height, (calls, bodies)) in (10..).zip(story) {
        chain.at(height, height * 1_000);
        for call in calls {
            made(chain, thread, call);
        }
        kept(chain, thread, bodies);
    }
    (world, thread)
}

const SEEN_BY_ALL: [bool; 14] = [
    true, true, false, false, false, true, true, true, false, false, true, true, false, false,
];

fn seen(world: &World, reader: &[u8], thread: u64) -> Vec<bool> {
    let frames = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(read) = asked_as(world, reader, &frames) else {
        panic!("Frames answers frames")
    };
    let whole = super::frames(&world.chain, thread);
    let read = read.items.into_iter().map(|frame| frame.body);
    read.zip(whole).map(|(read, whole)| read == whole).collect()
}

#[test]
fn work_asked_in_public_is_read_by_all_and_a_late_end_of_private_work_takes_what_follows_with_it() {
    let (world, thread) = mixed();
    assert_eq!(seen(&world, BO, thread), SEEN_BY_ALL);
    assert_eq!(seen(&world, ADA, thread), [true; 14]);
    assert_eq!(seen(&world, &key_of(world.agent), thread), [true; 14]);
    assert_eq!(words_in(&read_by(&world, BO, thread)), [""; 0]);
}

const SHUT: &str = "shut";

struct Shut;

impl ::program::Program for Shut {
    const NAME: &'static str = SHUT;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[test]
fn work_at_a_place_whose_program_cannot_say_who_reads_it_is_seen_by_its_agent_alone() {
    let mut world = world();
    world.chain.seat::<Shut>(SHUT);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    let resource = ::conversations::Resource::new(SHUT, "room", "1");
    let asked = heard_at(&world, resource, ASK);
    world.chain.at(10, 10_000);
    kept(&world.chain, thread, vec![asked, said(ANSWER)]);
    for reader in [ADA, BO] {
        assert!(seen(&world, reader, thread).ends_with(&[false, false]));
    }
    let agents_key = key_of(world.agent);
    assert!(seen(&world, &agents_key, thread).ends_with(&[true, true]));
}

/// Leaves a conversation as an earlier build kept it, which noted nothing of who reads it.
pub(super) fn unnoted(chain: &MockChain, thread: u64) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let rows = PRIVATE_FROM.scan(&exec, PRIVATE_FROM.prefix_of(&thread));
    for (row, _) in rows.unwrap() {
        PRIVATE_FROM.remove(&exec, &row);
    }
    PRIVATE_WORK.remove(&exec, &thread);
    HANDOFF_FROM.remove(&exec, &thread);
}

fn walked(chain: &MockChain) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    store::REACHED.remove(&exec, &WALK.to_owned());
    upgraded(chain);
}

#[test]
fn the_walk_notes_the_work_of_private_conversations_kept_before() {
    let (world, thread) = mixed();
    let chain = &world.chain;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    unnoted(chain, thread);
    let topic = json!({ "topic": TOPIC });
    crate::state::TOPICS.put(&exec, &thread, &TOPIC.to_owned());
    let says_topic = turn(vec![uses("topic", "thread_topic", topic)]);
    kept(chain, thread, vec![says_topic, said(ANSWER)]);
    assert!(words_in(&read_by(&world, BO, thread)).contains(&TOPIC));

    walked(chain);
    assert!(TOPIC_SET.has(&exec, &thread));
    assert_eq!(seen(&world, BO, thread)[..14], SEEN_BY_ALL);
    assert_eq!(words_in(&read_by(&world, BO, thread)), [""; 0]);
    let later = heard(&world, "general", "Hello again.");
    kept(chain, thread, vec![later, said("Hello.")]);
    assert_eq!(seen(&world, BO, thread)[14..], [false, false, true, true]);
}

#[test]
fn frames_kept_while_the_walk_is_at_a_conversation_are_noted_by_it() {
    let (world, thread) = mixed();
    let chain = &world.chain;
    unnoted(chain, thread);
    let page = |after| {
        let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        note_page(&exec, after, 4).unwrap()
    };
    let mut after = page(None);
    assert!(after.is_some());
    let later = heard(&world, "general", "Hello again.");
    kept(chain, thread, vec![later, said("Hello.")]);
    while after.is_some() {
        after = page(after);
    }
    let general = heard(&world, "general", "Bye.");
    kept(chain, thread, vec![general, said("Bye.")]);
    let read = seen(&world, BO, thread);
    assert_eq!(read[..14], SEEN_BY_ALL);
    assert_eq!(read[14..], [true; 4]);
}

#[test]
fn frames_older_code_kept_in_between_are_noted_when_the_walk_begins_again() {
    let (world, thread) = mixed();
    let chain = &world.chain;
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let room = chat::dm_channel_id(world.ada, world.agent);
    let noted = PRIVATE_WORK.get(&run(), &thread).unwrap().unwrap();
    PRIVATE_WORK.remove(&run(), &thread);
    let bodies = vec![
        heard(&world, "general", "Hello again."),
        said("Hello."),
        heard(&world, &room, ASK),
        said(ANSWER),
    ];
    kept(chain, thread, bodies);
    PRIVATE_WORK.put(&run(), &thread, &noted);

    moves::begin_again(&run(), crate::upgrade::MOVES, WALK);
    let reached = || store::REACHED.get(&run(), &WALK.to_owned()).unwrap();
    while reached() != Some(store::MoveReached::End) {
        chain.submit(signed(BO), PROGRAM, &Op::CarryOn).unwrap();
    }
    let read = seen(&world, BO, thread);
    assert_eq!(read[..14], SEEN_BY_ALL);
    assert_eq!(read[14..], [true, true, false, false]);
}

fn notice(text: String) -> Body {
    Body::Post {
        author: Principal::Root,
        text,
    }
}

/// A conversation of `mixed`'s kind from before `HarnessNotice`, whose notices are words: the end of a
/// private call and of one of everyone's, a run booked in private, and a wait.
fn told_in_words() -> (World, u64) {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    chain.at(3, 0);
    let answer = json!([{ "type": "text", "text": "Thursday." }]);
    model_says(chain, answer, "end_turn");
    let booking = Booking {
        entry: 77,
        agent: world.agent,
        thread: Some(thread),
        booked: 11,
        height: 15,
        target: chat::PROGRAM.into(),
        payload: Vec::new(),
        ran: None,
    };
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::BOOKINGS.put(&exec, &77, &booking);
    let ended = |call: &str, said: &str| {
        let about = "/shared/pay.md";
        notice(format!("files_write call {call} ({about}) ended: {said}"))
    };
    let ran = "Your run 77, booked at block 11 for block 15, ran as you: chat answered";
    let story: [(&[&str], Vec<Body>); 8] = [
        (&[], vec![heard(&world, &room, ASK)]),
        (&["slow"], vec![turn(vec![takes("slow")]), said(ANSWER)]),
        (
            &[],
            vec![
                ended("slow", NOTE),
                said(ANSWER),
                heard(&world, "general", "And the notes?"),
            ],
        ),
        (&["notes"], vec![turn(vec![takes("notes")]), said("Soon.")]),
        (&[], vec![ended("notes", "Written."), said("They are out.")]),
        (&[], vec![notice(format!("{ran} {NOTE}")), said(ANSWER)]),
        (
            &[],
            vec![
                notice("Wait 3 is over: block 16 has come.".into()),
                said(ANSWER),
            ],
        ),
        (
            &[],
            vec![heard(&world, "general", "Thanks."), said("Welcome.")],
        ),
    ];
    for (height, (calls, bodies)) in (10..).zip(story) {
        chain.at(height, height * 1_000);
        for call in calls {
            made(chain, thread, call);
        }
        kept(chain, thread, bodies);
    }
    (world, thread)
}

const TOLD_IN_WORDS: [bool; 18] = [
    true, true, false, false, false, false, false, true, true, true, true, true, false, false,
    false, false, true, true,
];

#[test]
fn a_notice_kept_as_words_takes_what_follows_with_the_work_it_tells_of() {
    let (world, thread) = told_in_words();
    assert_eq!(seen(&world, BO, thread), TOLD_IN_WORDS);
    assert_eq!(seen(&world, ADA, thread), [true; 18]);
    assert_eq!(words_in(&read_by(&world, BO, thread)), [""; 0]);
}

#[test]
fn a_private_message_a_public_conversation_waited_for_is_read_by_its_own_people() {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    chain.at(3, 0);
    let answer = json!([{ "type": "text", "text": "Thursday." }]);
    model_says(chain, answer, "end_turn");
    let over = |room: &str| {
        format!(
            "Wait 3 is over: Ada wrote to you directly in chat channel {room}, message 5:\n{ASK}"
        )
    };
    chain.at(10, 10_000);
    let bodies = vec![
        notice(over("general")),
        said("Noted."),
        notice(over(&room)),
        said(ANSWER),
        heard(&world, "general", "Thanks."),
        said("Welcome."),
        unheard(over("general")),
        unheard(over(&room)),
    ];
    kept(chain, thread, bodies);
    let told = [true, true, false, false, true, true, false, false];
    assert_eq!(seen(&world, BO, thread)[2..], told);
    assert_eq!(seen(&world, ADA, thread)[2..], [true; 8]);
}

fn unheard(said: impl std::fmt::Display) -> Body {
    let text = format!("{NOT_DELIVERED}{said}");
    Body::Notice { text }
}

#[test]
fn what_came_too_late_to_be_heard_is_seen_as_what_it_tells_of() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    let late = |call: &str| Body::Notice {
        text: format!("call {call}{ANSWERED_LATE}, and the model is not told again: {NOTE}"),
    };
    let ended = |call: &str| {
        let about = "/shared/pay.md";
        unheard(format!("files_write call {call} ({about}) ended: {NOTE}"))
    };
    chain.at(18, 18_000);
    let bodies = vec![
        late("slow"),
        late("notes"),
        ended("slow"),
        ended("notes"),
        unheard("Wait 3 is over: block 18 has come."),
        unheard("Your run 77, booked at block 11 for block 15, ran as you: chat answered"),
        said("Bye."),
    ];
    kept(chain, thread, bodies);
    let told = [false, true, false, true, false, false, true];
    assert_eq!(seen(&world, BO, thread)[18..], told);
    assert_eq!(seen(&world, ADA, thread)[18..], [true; 7]);

    noted_first(&world, thread);
    assert_eq!(seen(&world, BO, thread)[18..], told);
}

#[test]
fn a_private_message_a_closed_conversation_waited_for_is_read_by_its_own_people() {
    let (world, _) = mixed();
    let chain = &world.chain;
    let room = chat::dm_channel_id(world.ada, world.agent);
    super::public_activity::bind(&world);
    let work = world.threads()[0].id;
    let over = |room: &str| {
        let from = "Ada wrote to you directly in chat channel";
        unheard(format!("Wait 3 is over: {from} {room}, message 5:\n{ASK}"))
    };
    let waited = |room: &str| unheard(heard(&world, room, ASK).text());
    let story = vec![
        heard(&world, "general", "Build it."),
        turn(vec![takes("slow")]),
        over("general"),
        over(&room),
        waited("general"),
        waited(&room),
        unheard(format!(
            "heard from=ada why=direct link=a/room seq=5\n{ASK}"
        )),
        super::gists::back("slow", "files_write", json!("Built."), false),
        said("It is built."),
    ];
    kept(chain, work, story);
    closes(chain, work);
    let told = [true, true, true, false, true, false, false, true, true];
    assert_eq!(seen(&world, BO, work), told);
    assert_eq!(seen(&world, ADA, work)[..6], [true; 6]);

    unnoted(chain, work);
    pages(chain, note_page, None);
    assert_eq!(seen(&world, BO, work), told);
}

fn under_way(waiter: Waiter, world: &World, hears: u64) -> HarnessNotice {
    HarnessNotice::WorkEnded {
        of: UnderWay {
            ticket: 5,
            program: "compute".into(),
            waiter,
            agent: world.agent,
            conversation: Some(hears),
            tool: Some("build".into()),
            about: None,
            since: 11,
        },
        outcome: awaits_role::WorkEnd::done(NOTE),
    }
}

fn ended(call: &str) -> HarnessNotice {
    HarnessNotice::Call {
        tool: "files_write".into(),
        call: call.into(),
        about: "/shared/pay.md".into(),
        said: CallSaid::Ended { said: NOTE.into() },
    }
}

fn tells(world: &World, thread: u64, notice: HarnessNotice) -> Option<u64> {
    let chain = &world.chain;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::bookings::note(&exec, world.agent, Some(thread), notice).unwrap()
}

fn closes(chain: &MockChain, thread: u64) {
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let threads = crate::state::THREADS;
    let mut row = threads.get(&exec, &thread).unwrap().unwrap();
    row.closed = true;
    threads.put(&exec, &thread, &row);
}

#[test]
fn a_notice_a_closed_conversation_keeps_is_seen_as_what_it_tells_of() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    chain.at(18, 18_000);
    closes(chain, thread);
    let made = |call| under_way(Waiter::call(thread, call, 0), &world, thread);
    let ran = |entry| HarnessNotice::Ran {
        entry,
        booked: 11,
        height: 15,
        target: chat::PROGRAM.into(),
        failed: false,
        answer: NOTE.into(),
    };
    let told = [
        (ended("slow"), false),
        (ended("notes"), true),
        (made("slow"), false),
        (made("notes"), true),
        (ran(77), false),
        (under_way(Waiter::Run { entry: 77 }, &world, thread), false),
    ];
    for (notice, is_told) in told {
        assert_eq!(tells(&world, thread, notice.clone()), None);
        let kept = super::frames(chain, thread).pop().unwrap();
        assert!(matches!(&kept, Body::Notice { text } if text.starts_with(NOT_DELIVERED)));
        let last = seen(&world, BO, thread).pop();
        assert_eq!(last, Some(is_told), "{notice:?}");
    }
    assert_eq!(seen(&world, ADA, thread), [true; 24]);
}

#[test]
fn the_end_of_a_call_is_seen_as_that_call_by_whoever_reads_the_conversation_told_instead() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    chain.at(18, 18_000);
    let heir = super::places::renewed(&world);
    kept(chain, heir, vec![said("Here.")]);
    let hears = |notice: HarnessNotice| {
        assert_eq!(tells(&world, thread, notice), Some(heir));
        kept(chain, heir, vec![said(ANSWER)]);
        let read = seen(&world, BO, heir);
        read[read.len() - 2..].to_vec()
    };
    assert_eq!(hears(ended("notes")), [true, true]);
    assert_eq!(hears(ended("slow")), [false, false]);
    kept(
        chain,
        heir,
        vec![heard(&world, "general", "Thanks."), said("Welcome.")],
    );
    let read = seen(&world, BO, heir);
    assert_eq!(read[read.len() - 2..], [true, true]);

    closes(chain, heir);
    let carried = under_way(Waiter::call(thread, "slow", 0), &world, heir);
    assert_eq!(tells(&world, heir, carried), None);
    assert_eq!(seen(&world, BO, heir).pop(), Some(false));
}

#[test]
fn a_topic_told_in_words_is_read_by_who_reads_the_conversation_it_was_set_in() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    TOPIC_SET.put(&exec, &thread, &11);
    let closed = |conversation: u64| {
        notice(format!(
            "Work conversation {conversation}, bound to its place, closed at block 18. Its topic: {TOPIC}"
        ))
    };
    chain.at(18, 18_000);
    let bodies = vec![closed(thread), said(ANSWER), closed(77), said("Thanks.")];
    kept(chain, thread, bodies);
    assert_eq!(seen(&world, BO, thread)[18..], [false, false, true, true]);
}

/// Leaves what a conversation of `told_in_words` was noted as by the first build that noted one, which
/// took each of those notices for everyone's.
fn noted_first(world: &World, thread: u64) {
    let chain = &world.chain;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let asked = chat::room(&chat::dm_channel_id(world.ada, world.agent));
    let rows = PRIVATE_FROM.scan(&exec, PRIVATE_FROM.prefix_of(&thread));
    for (row, _) in rows.unwrap() {
        PRIVATE_FROM.remove(&exec, &row);
    }
    PRIVATE_FROM.put(&exec, &(thread, 10, 3), &BTreeSet::from([asked]));
    PRIVATE_FROM.put(&exec, &(thread, 12, 6), &BTreeSet::new());
}

fn pages(chain: &MockChain, walk: fn(&ExecCtx, After, u64) -> Result<After, Error>, from: After) {
    let mut after = from;
    loop {
        let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        after = walk(&exec, after, 4).unwrap();
        if after.is_none() {
            return;
        }
    }
}

type After = Option<Vec<u8>>;

#[test]
fn what_the_first_build_took_for_everyones_is_noted_once_more_while_the_work_goes_on() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    noted_first(&world, thread);
    assert!(words_in(&read_by(&world, BO, thread)).contains(&NOTE));

    let after = note_again_page(&run(), None, 4).unwrap();
    assert!(after.is_some());
    chain.at(20, 20_000);
    let room = chat::dm_channel_id(world.ada, world.agent);
    kept(chain, thread, vec![heard(&world, &room, ASK), said(ANSWER)]);
    assert_eq!(seen(&world, BO, thread)[18..], [false, false]);
    pages(chain, note_again_page, after);
    let read = seen(&world, BO, thread);
    assert_eq!(read[..18], TOLD_IN_WORDS);
    assert_eq!(read[18..], [false, false]);
    assert!(NOTED_AGAIN.all(&run()).unwrap().is_empty());
    kept(chain, thread, vec![said("Still at it.")]);
    let bye = heard(&world, "general", "Bye.");
    kept(chain, thread, vec![bye, said("Bye.")]);
    assert_eq!(seen(&world, BO, thread)[20..], [false, true, true]);
}

#[test]
fn a_frame_noted_once_more_is_told_to_nobody_it_was_not_told_to() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    noted_first(&world, thread);
    let asked = chat::room(&chat::dm_channel_id(world.ada, world.agent));
    PRIVATE_FROM.put(&run(), &(thread, 17, 17), &BTreeSet::from([asked]));
    let by_its_own_place = [true, false];
    assert_eq!(seen(&world, BO, thread)[16..], by_its_own_place);
    pages(chain, note_again_page, None);
    let read = seen(&world, BO, thread);
    assert_eq!(read[..16], TOLD_IN_WORDS[..16]);
    assert_eq!(read[16..], by_its_own_place);
}

#[test]
fn a_conversation_the_walk_was_in_the_middle_of_is_noted_from_its_first_frame() {
    let (world, thread) = told_in_words();
    let chain = &world.chain;
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    unnoted(chain, thread);
    let after = note_page(&run(), None, 8).unwrap();
    assert!(after.is_some());
    noted_first(&world, thread);
    pages(chain, note_again_page, None);
    pages(chain, note_page, after);
    assert_eq!(seen(&world, BO, thread), TOLD_IN_WORDS);
}

#[test]
fn a_fork_keeps_who_reads_each_frame_it_copies() {
    let (world, thread) = mixed();
    let chain = &world.chain;
    chain.at(40, 40_000);
    let fork = Op::ForkThread { agent: world.agent };
    let output = chain.submit(signed(ADA), PROGRAM, &fork).unwrap();
    let forked: u64 = abi::decode(&output).unwrap();
    assert_ne!(forked, thread);
    assert_eq!(seen(&world, BO, forked), SEEN_BY_ALL);
}

#[test]
fn what_is_asked_in_public_after_a_note_of_a_private_run_is_read_by_all() {
    let world = computed(world());
    let chain = &world.chain;
    let room = alone(&world);
    world.post(ADA, &room, "ask", ASK);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let thread = world.threads()[0].id;
    let build = json!({ "command": ["true"] });
    super::service_tools::turn(chain, 3, &[("c1", "build", build)]);
    for height in 5..8 {
        chain.at(height, (height - 4) * 1_000);
    }
    filled(chain);
    super::started::assert_rests(chain, thread);
    let says = |text: &str| json!([{ "type": "text", "text": text }]);
    world.mention("m2", "When is the release?");
    chain.at(8, 4_000);
    model_says(chain, says("Thursday."), "end_turn");
    as_compute(chain, &passed(0));
    chain.at(9, 5_000);
    model_says(chain, says("It passed."), "end_turn");

    let told = super::frames(chain, thread);
    let note = told
        .iter()
        .position(|body| body.text().contains("compute accepted run 1"));
    let read = seen(&world, BO, thread);
    assert_eq!(
        read[note.unwrap()..],
        [false, true, true, false, false],
        "the note, the question and its answer, the end and what came of it: {told:?}"
    );

    unnoted(chain, thread);
    walked(chain);
    assert_eq!(seen(&world, BO, thread), read, "as a walk notes them");
    chain.at(40, 40_000);
    let fork = Op::ForkThread { agent: world.agent };
    let output = chain.submit(signed(ADA), PROGRAM, &fork).unwrap();
    let forked: u64 = abi::decode(&output).unwrap();
    assert_eq!(seen(&world, BO, forked), read, "as a fork copies them");
}

#[test]
fn private_words_handed_on_or_posted_from_public_work_are_seen_by_their_own_people() {
    let (world, private) = mixed();
    let chain = &world.chain;
    let room = chat::dm_channel_id(world.ada, world.agent);
    super::public_activity::bind(&world);
    let work = world.threads()[0].id;
    assert_ne!(work, private);
    let handed = |height, text: &str| Body::Harness {
        notice: HarnessNotice::Handed {
            from: private,
            place: None,
            height,
            text: text.into(),
        },
    };
    let posts = |at: &str, text: &str| json!({ "at": room_at(at), "text": text });
    let calls = json!({ "calls": [
        { "tool": "post", "input": posts("general", "The build is green.") },
        { "tool": "functions.post", "input": posts(&room, ANSWER) },
    ] });
    let bodies = vec![
        handed(13, "Build it."),
        said("On it."),
        handed(10, NOTE),
        turn(vec![uses("both", "gather", calls)]),
    ];
    kept(chain, work, bodies);
    assert_eq!(seen(&world, BO, work), [true, true, false, false]);
    assert_eq!(seen(&world, ADA, work), [true; 4]);
    let read = read_by(&world, BO, work);
    assert_eq!(words_in(&read), [""; 0]);
    assert!(read.contains("The build is green."));
    assert!(
        !read.contains("reply_to"),
        "a post told without its words names no more than its agent wrote"
    );
}

fn thoughts(world: &World, reader: &[u8], thread: u64) -> Vec<String> {
    let frames = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(read) = asked_as(world, reader, &frames) else {
        panic!("Frames answers frames")
    };
    let said = read.items.into_iter().flat_map(|frame| match frame.body {
        Body::Turn { said, .. } => said,
        _ => Vec::new(),
    });
    said.filter_map(|said| match said {
        Said::Thinking { text, .. } => Some(text),
        _ => None,
    })
    .collect()
}

#[test]
fn a_thought_is_read_by_who_reads_the_work_it_is_of_and_the_place_its_turn_posts_to() {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    chain.at(3, 0);
    done(chain);
    let thinks = |thought: &str, then: Vec<Said>| {
        let thought = Said::Thinking {
            text: thought.into(),
            signature: "sealed".into(),
        };
        turn([vec![thought], then].concat())
    };
    let posts = |at: &str, text: &str| {
        let post = json!({ "at": room_at(at), "text": text });
        uses("said", "post", post)
    };
    const OPEN: &str = "The notes are nearly done.";
    let asked_in_public = vec![
        heard(&world, "general", "And the notes?"),
        thinks(OPEN, vec![posts("general", "Tomorrow.")]),
        thinks(THOUGHT, vec![Said::Text(NOTE.into()), posts(&room, ANSWER)]),
    ];
    let asked_in_private = vec![
        heard(&world, &room, ASK),
        thinks(THOUGHT, vec![Said::Text(ANSWER.into())]),
    ];
    for (height, bodies) in (10..).zip([asked_in_public, asked_in_private]) {
        chain.at(height, height * 1_000);
        kept(chain, thread, bodies);
    }
    assert_eq!(thoughts(&world, BO, thread), [OPEN]);
    assert_eq!(thoughts(&world, ADA, thread), [OPEN, THOUGHT, THOUGHT]);
    assert_eq!(words_in(&read_by(&world, BO, thread)), [""; 0]);
}

#[test]
fn what_another_conversation_posted_in_private_is_read_by_its_own_people() {
    let (world, _) = mixed();
    let room = chat::dm_channel_id(world.ada, world.agent);
    super::public_activity::bind(&world);
    let work = world.threads()[0].id;
    let posted = |channel: &str| Body::Harness {
        notice: HarnessNotice::SaidByAnother {
            conversation: 1,
            opened_for: None,
            place: Place::Thread {
                channel: channel.into(),
                root: 1,
            },
            seq: 2,
            text: NOTE.into(),
        },
    };
    kept(&world.chain, work, vec![posted("general"), posted(&room)]);
    assert_eq!(seen(&world, BO, work), [true, false]);
    assert_eq!(seen(&world, ADA, work), [true; 2]);
}

#[test]
fn a_reply_that_forms_is_seen_by_who_reads_the_place_it_posts_to() {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    let thread = world.opened("m1", "When is the release?", Some(WINDOW));
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let number = |reader: &[u8]| {
        let Reply::ReplyForming(number) = asked_as(&world, reader, &Query::ReplyForming { thread })
        else {
            panic!("ReplyForming answers the number of the reply forming")
        };
        number
    };
    let written = |tool: &str, input: &str| {
        let mut partial = Partial::new(Wire::Harness);
        partial.said = vec![
            Said::Text("Let me say so.".into()),
            Said::ToolUse {
                id: "forming".into(),
                name: tool.into(),
                input: input.into(),
            },
        ];
        let before = crate::replies::number(&exec, thread).unwrap();
        crate::replies::fresh(&exec, thread, &partial).unwrap();
        let is_told = [ADA, BO].map(|reader| number(reader) == Some(before + 1));
        assert_eq!(is_told, [true; 2], "whoever may read its words");
        let read = |reader: &[u8]| {
            let Reply::Partial(read) = asked_as(&world, reader, &Query::Partial { thread }) else {
                panic!("Partial answers the forming reply")
            };
            read.is_some()
        };
        (read(ADA), read(BO))
    };
    let forms = |input: &str| written("post", input);
    let to = |at: &str| {
        let place = json!({ "at": room_at(at) }).to_string();
        format!(
            "{},\"text\":\"Ask for",
            place.trim_end_matches('}').to_owned() + "}}"
        )
    };
    assert_eq!(forms(&to("general")), (true, true));
    assert_eq!(forms(&to(&room)), (true, false));
    assert_eq!(forms("{\"at\":{\"resource\""), (true, true));
    assert_eq!(forms("{\"text\":\"Ask for"), (false, false));

    let holds = |tool: &str, at: &str| {
        let post = json!({ "at": room_at(at), "text": "Ask for" });
        json!({ "calls": [{ "tool": tool, "input": post }] }).to_string()
    };
    for tool in ["post", "functions.post"] {
        assert_eq!(written("gather", &holds(tool, "general")), (true, true));
        assert_eq!(written("gather", &holds(tool, &room)), (true, false));
    }
    assert_eq!(written("gather", "{\"calls\":["), (false, false));
    crate::replies::clear(&exec, thread).unwrap();
    assert_eq!([number(ADA), number(BO)], [None; 2], "none is written");
}

#[test]
fn a_conversation_first_asked_in_private_is_read_by_all_where_it_is_asked_in_public() {
    let world = world();
    let chain = &world.chain;
    let room = alone(&world);
    world.post(ADA, &room, "ask", ASK);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    let answer = json!([{ "type": "text", "text": ANSWER }]);
    model_says(chain, answer, "end_turn");
    let row = &world.threads()[0];
    assert!(!row.place.is_empty(), "it names where it first heard");
    let asked = heard(&world, "general", "When is the release?");
    kept(chain, row.id, vec![asked, said("Thursday.")]);

    let public = row.frames as usize;
    let told = seen(&world, BO, row.id);
    assert_eq!(told[public..], [true, true]);
    assert_eq!(words_in(&read_by(&world, BO, row.id)), [""; 0]);
    unnoted(chain, row.id);
    assert_eq!(words_in(&read_by(&world, BO, row.id)), [""; 0]);
    walked(chain);
    assert_eq!(seen(&world, BO, row.id), told);
}

#[test]
fn a_conversation_bound_in_public_is_read_by_all_but_what_it_was_asked_in_private() {
    let (world, _) = mixed();
    let chain = &world.chain;
    let room = chat::dm_channel_id(world.ada, world.agent);
    super::public_activity::bind(&world);
    let work = world.threads()[0].id;
    let story = vec![
        heard(&world, "general", "Build it."),
        said("On it."),
        heard(&world, &room, ASK),
        said(ANSWER),
        heard(&world, "general", "Thanks."),
        said("Welcome."),
    ];
    kept(chain, work, story);
    let told = [true, true, false, false, true, true];
    assert_eq!(seen(&world, BO, work), told);
    unnoted(chain, work);
    assert_ne!(seen(&world, BO, work), told);
    walked(chain);
    assert_eq!(seen(&world, BO, work), told);
}

#[test]
fn a_handoff_is_read_by_who_reads_the_conversation_it_was_written_in() {
    let world = world();
    let chain = &world.chain;
    let private = alone(&world);
    room(&world, "j-w");
    world.post(ADA, &private, "ask", ASK);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let opener = world.threads()[0].id;
    chain.at(3, 0);
    let opens = json!({ "channel": "j-w", "handoff": NOTE });
    model_says(
        chain,
        json!([tool_use("work", "open_work", opens)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "work");
    let work = thread_at(chain, world.agent, &in_room("j-w").key()).unwrap();
    chain.at(5, 0);
    kept(chain, work, vec![said("On it.")]);

    let agents_key = key_of(world.agent);
    let is_kept_apart = || {
        for reader in [ADA, agents_key.as_slice()] {
            assert!(read_by(&world, reader, work).contains(NOTE));
        }
        let read = read_by(&world, BO, work);
        assert_eq!(words_in(&read), [""; 0]);
        assert!(read.contains("On it."));
    };
    is_kept_apart();
    let close = Op::Close { thread: work };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    is_kept_apart();
    unnoted(chain, opener);
    unnoted(chain, work);
    assert!(read_by(&world, BO, work).contains(NOTE));
    walked(chain);
    is_kept_apart();
}

#[test]
fn the_walk_finds_where_a_handoff_was_written_by_the_word_that_its_work_closed() {
    let (world, private) = mixed();
    let chain = &world.chain;
    super::public_activity::bind(&world);
    let work = world.threads()[0].id;
    let handoff = Body::Post {
        author: Principal::Account(world.agent),
        text: NOTE.into(),
    };
    kept(chain, work, vec![handoff, said("On it.")]);
    assert_eq!(seen(&world, BO, work), [true, true]);
    chain.at(20, 20_000);
    let closed = Body::Harness {
        notice: HarnessNotice::WorkClosed {
            conversation: work,
            place: None,
            height: 20,
            topic: None,
        },
    };
    kept(chain, private, vec![closed]);
    unnoted(chain, private);
    walked(chain);
    assert_eq!(seen(&world, BO, work), [false, true]);
    assert_eq!(seen(&world, ADA, work), [true, true]);
}

#[test]
fn an_agent_that_manages_is_told_of_each_message_its_agent_dropped_where_it_was_said() {
    let world = world();
    let chain = &world.chain;
    manager_only(&world);
    let create = identity::Op::CreateAgent {
        name: "Chief".into(),
    };
    let chief = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, chief, CONFIG);
    let hand_over = identity::Op::SetManager {
        account: world.agent,
        manager: chief,
    };
    identity_op(chain, ADA, hand_over).unwrap();
    let hers = alone(&world);
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "direct".into(),
    };
    chain.submit(signed(BO), chat::PROGRAM, &open).unwrap();
    let his = chat::dm_channel_id(world.bo, world.agent);
    world.post(ADA, &hers, "d1", ASK);
    world.post(BO, &his, "d2", "The spare key is under the mat.");
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let turn_failed = "thread 1: its turn failed".to_owned();
    crate::resume::queue_report(&exec, chief, 1, turn_failed).unwrap();
    chain.at(3, 0);

    let asked = Query::Threads {
        agent: chief,
        page: PageRequest::every(),
    };
    let Reply::Threads(threads) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Threads answers conversations")
    };
    let told = threads.items[0].id;
    let read = |reader: &[u8]| {
        let told_as = seen(&world, reader, told).into_iter();
        let bodies = frames(chain, told).into_iter().zip(told_as);
        let heard =
            bodies.filter(|(body, _)| matches!(body, Body::Post { .. } | Body::Heard { .. }));
        heard.map(|(_, is_seen)| is_seen).collect::<Vec<_>>()
    };
    let each_first_in_its_room = "neither takes the other's place, though both have one number";
    assert_eq!(read(ADA), [true, true, false], "{each_first_in_its_room}");
    assert_eq!(read(BO), [true, false, true], "{each_first_in_its_room}");
    assert!(crate::state::DROPPED_AT.all(&exec).unwrap().is_empty());
}

#[test]
fn a_run_booked_in_no_conversation_is_read_by_its_agent_alone() {
    let (world, _) = mixed();
    let chain = &world.chain;
    super::public_activity::bind(&world);
    let thread = world.threads()[0].id;
    let exec = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let booking = Booking {
        entry: 77,
        agent: world.agent,
        thread: None,
        booked: 3,
        height: 9,
        target: chat::PROGRAM.into(),
        payload: NOTE.into(),
        ran: Some(Ran {
            height: 9,
            failed: false,
            text: ANSWER.into(),
        }),
    };
    crate::state::BOOKINGS.put(&exec, &77, &booking);
    crate::state::BOOKED.insert(&exec, &(world.agent, 77));
    let ran = Body::Harness {
        notice: HarnessNotice::Ran {
            entry: 77,
            booked: 3,
            height: 9,
            target: chat::PROGRAM.into(),
            failed: false,
            answer: ANSWER.into(),
        },
    };
    kept(chain, thread, vec![ran, said("It ran.")]);
    assert_eq!(seen(&world, BO, thread), [false, true]);
    assert_eq!(words_in(&read_by(&world, BO, thread)), [""; 0]);
    let own = read_by(&world, &key_of(world.agent), thread);
    for word in [NOTE, ANSWER] {
        assert!(own.contains(word), "{word}");
    }
}
