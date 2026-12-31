//! What a conversation writes for a room where another of its agent's talks with people: that one says it
//! there, whole and as its own words, hears what is answered to it, and owes it until it did.
use super::buried::{
    answer_above, asked_in_the_thread, heard, in_thread, in_thread_of, link_to_the_thread, opened,
    starts,
};
use super::conversations::renew_of;
use super::covers::asks_at;
use super::pictures::{attached, png, put};
use super::places::agents_room;
use super::refusals::{line as message, refused_for_good};
use super::schedule::{refused, schemed_and_linked, turn};
use super::speaks::{
    ITS_END, RESULT, Talk, Tasks, above_it, asks_the_task, binds, booked, by_a_command, calls,
    into_it, into_the_thread, owes, posts_there, said_by, said_there, talking, the_thread,
    thread_in_general, to_conversations, to_harness, tries, two_tasks,
};
use super::*;
use crate::HeardWhy;
use crate::buried::NEWER_POSTS;
use crate::speaks::SPEAKS;

const SHOT: &str = "/shared/qa/shot.png";

/// What a conversation is to say for another, each by the number it owes it by.
fn to_say(world: &World, conversation: u64) -> Vec<(u64, String)> {
    let ctx = world.chain.host(PROGRAM).exec(world.chain.env(PROGRAM));
    let held = crate::owed::held_by(&ctx, conversation).unwrap();
    let words = (held.into_iter())
        .filter(|(_, record)| matches!(record.envelope.why, HeardWhy::ToSay { .. }));
    words
        .map(|(owed, record)| (owed, record.envelope.text))
        .collect()
}

pub(super) fn the_words(world: &World, conversation: u64) -> (u64, String) {
    let words = to_say(world, conversation);
    let [words] = &words[..] else {
        panic!("conversation {conversation} is to say one thing: {words:?}")
    };
    words.clone()
}

/// The conversation is asked at this block and ends its turn on words nobody reads.
fn ends(world: &World, conversation: u64, at: u64) {
    let chain = &world.chain;
    chain.at(at, 0);
    let host = chain.host(PROGRAM);
    let its_own = crate::turns::delivered(&host.query(chain.env(PROGRAM)), conversation);
    let asked = called(chain)
        .into_iter()
        .find(|asked| asked.delivery == its_own)
        .expect("it is asked");
    let words = json!([{ "type": "text", "text": "Noted." }]);
    let said = Answer::Output(reply(words, "end_turn", 10));
    answer(chain, &asked, said);
}

#[test]
fn a_result_is_said_where_it_was_asked_for_by_the_one_that_talks_there_which_hears_the_go_to_it() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let before = said_there(chain);
    let picture = png(2, 2);
    let at = put(chain, SHOT, &picture);
    asks_the_task(&world);
    let mut result = into_the_thread(RESULT);
    result["attachments"] = json!([{ "path": SHOT, "content_type": "image/png" }]);
    calls(&world, task, 5, ("t1", "post", result));

    assert_eq!(said_there(chain), before, "the task's says nothing there");
    let told = format!("harness handed-on conversation={first} ");
    assert!(heard(chain, task, &told));
    let from = format!("Your conversation {task}, opened for ");
    assert!(heard(chain, first, &from));

    let (owed, words) = the_words(&world, first);
    let (text, file) = words
        .split_once("\n\nattachments: ")
        .expect("its picture goes with it");
    let mut says = into_the_thread(text);
    says["attachments"] = serde_json::from_str(file).unwrap();
    says["owed"] = json!([owed]);
    calls(&world, first, 8, ("f2", "post", says));
    let said = message(chain, format!("harness-{first}-f2")).expect("it is said");
    let mut whole = ::conversations::parse_message(RESULT);
    whole.push(attached(SHOT, at, "image/png", picture.len()));
    assert_eq!((said.thread, said.blocks), (Some(1), whole));
    assert!(to_say(&world, first).is_empty());

    in_thread(&world, ADA, "m3", "Go ahead");
    assert!(heard(chain, first, "Go ahead"));
    assert!(!heard(chain, task, "Go ahead"));
}

#[test]
fn a_task_starts_no_thread_in_a_room_either() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    asks_the_task(&world);
    world.answered();
    let at_the_top = |text: &str, owed: &[u64]| answer_above(text, owed);
    let out = at_the_top("The release is out.", &[]);
    calls(&world, task, 5, ("t1", "post", out));
    assert!(message(chain, format!("harness-{task}-t1")).is_none());
    chain.at(7, 0);
    let rests = thread_row(chain, task).asking == crate::Asking::Idle;
    assert!(rests, "where its words went asks it nothing");

    let (owed, words) = the_words(&world, first);
    assert_eq!(words, "The release is out.");
    let says = at_the_top(&words, &[owed]);
    calls(&world, first, 8, ("f2", "post", says));
    let said = message(chain, format!("harness-{first}-f2")).expect("it is said");
    assert_eq!(said.thread, None);
    in_thread_of(&world, said.seq, ADA, "m3", "Go ahead");
    assert!(heard(chain, first, "Go ahead"));
    assert!(!heard(chain, task, "Go ahead"));
}

/// How a conversation sends these words into the thread.
type Sends<'a> = &'a dyn Fn(&World, u64);

#[test]
fn whichever_way_it_writes_its_words_go_to_the_one_that_talks_there_with_what_it_owes_there() {
    let notice = || {
        let line = json!({ "kind": "build", "group": "b1", "subject": "it builds", "link": null, "status": "note", "detail": "", "concerns": [] });
        json!({ "notify": { "at": into_it(), "message_id": "mine", "notice": line, "by": null, "text": null } })
    };
    let sent = |world: &World, op: Value| {
        turn(world, 3, &[("f1", "network_call", to_conversations(op))]);
    };
    let post = || said_by(into_it(), "mine", "it builds");
    let ways: [(&str, Sends); 4] = [
        ("a call", &|world, _| sent(world, post())),
        ("a notice", &|world, _| sent(world, notice())),
        ("a booking", &|world, _| {
            turn(world, 3, &[("f1", "schedule_run", booked(10, post()))]);
            world.chain.at(11, 0);
        }),
        ("a command", &|world, first| {
            by_a_command(world, first, post());
        }),
    ];
    for (way, sends) in ways {
        let world = schemed_and_linked();
        let first = asked_in_the_thread(&world);
        let has = opened(&world, world.agent, the_thread());
        let [asked] = owes(&world, first)[..] else {
            panic!("{way}: it owes Ada an answer")
        };
        sends(&world, first);
        assert!(message(&world.chain, "mine".into()).is_none(), "{way}");
        assert!(owes(&world, first).is_empty(), "{way}");
        let (_, words) = the_words(&world, has);
        assert!(words.contains("it builds"), "{way}: {words}");
        assert!(owes(&world, has).contains(&asked), "{way}");
    }
}

#[test]
fn a_post_for_a_room_there_is_not_is_refused_and_nobody_is_to_say_it() {
    let Talk { world, first, task } = talking();
    asks_the_task(&world);
    let nowhere = json!({ "at": room_at("absent"), "text": "hello" });
    tries(&world, task, 5, ("t1", "post", nowhere));
    refused(&world.chain, task, "t1");
    assert!(to_say(&world, first).is_empty());
}

#[test]
fn an_op_whose_words_cannot_be_read_to_hand_them_on_is_refused_to_its_writer() {
    let Talk { world, first, task } = talking();
    asks_the_task(&world);
    let sealed = json!({ "post_mls": { "at": into_it(), "message_id": "mine", "message": "00", "in_timeline": false } });
    let sends = ("t1", "network_call", to_conversations(sealed));
    tries(&world, task, 5, sends);
    let told = refused(&world.chain, task, "t1");
    assert!(told.contains("Write it with the tool `post`"), "{told}");
    assert!(to_say(&world, first).is_empty());
}

#[test]
fn an_agent_that_talks_in_no_conversation_there_yet_begins_one_that_says_it() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    let chain = &world.chain;
    asks_at(&world, "first", "t1", &world.asks("tell them"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let says = answer_above("The docs are new.", &[]);
    calls(&world, first, 3, ("s1", "post", says));
    let mut open: Vec<u64> = world.threads().iter().map(|row| row.id).collect();
    open.retain(|id| ![first, second].contains(id));
    let [talks] = open[..] else {
        panic!("one is opened to say it: {open:?}")
    };
    assert_eq!(the_words(&world, talks).1, "The docs are new.");
}

#[test]
fn words_wait_for_one_that_is_busy_and_go_to_the_one_that_takes_its_place() {
    let Talk { world, task, .. } = talking();
    let chain = &world.chain;
    let talks = opened(&world, world.agent, the_thread());
    asks_the_task(&world);
    in_thread(&world, ADA, "m3", "and the docs?");
    posts_there(&world, task, 5, "t1", RESULT);
    assert_eq!(thread_row(chain, talks).held, 1, "it is asked right now");
    let words = the_words(&world, talks);

    let fresh = renew_of(&world, talks).unwrap();
    assert!(to_say(&world, talks).is_empty());
    assert_eq!(the_words(&world, fresh), words);
    ends(&world, fresh, 8);
    assert!(heard(chain, fresh, ITS_END));
}

#[test]
fn whoever_takes_words_over_is_told_them_however_often_the_one_before_was() {
    let Talk { world, task, .. } = talking();
    let talks = opened(&world, world.agent, the_thread());
    asks_the_task(&world);
    posts_there(&world, task, 5, "t1", RESULT);
    ends(&world, talks, 8);
    let fresh = renew_of(&world, talks).unwrap();
    assert!(!heard(&world.chain, fresh, ITS_END));
    ends(&world, fresh, 10);
    assert!(heard(&world.chain, fresh, ITS_END));
    assert_eq!(to_say(&world, fresh).len(), 1);
}

#[test]
fn words_left_unsaid_are_told_once_more_whole_and_never_leave_a_line_in_the_room() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let before = said_there(chain);
    asks_the_task(&world);
    posts_there(&world, task, 5, "t1", RESULT);
    let times_told = || {
        let told = (frames(chain, first).into_iter()).chain(held(chain, first));
        told.filter(|body| body.text().contains(ITS_END)).count()
    };
    assert_eq!(times_told(), 1);
    ends(&world, first, 8);
    assert_eq!(times_told(), 2, "a summary may have dropped them");
    assert_eq!(to_say(&world, first).len(), 1);
    ends(&world, first, 10);
    chain.at(11, 0);
    assert_eq!(times_told(), 2);
    assert!(to_say(&world, first).is_empty());
    assert_eq!(said_there(chain), before);
}

#[test]
fn words_the_model_refuses_to_say_leave_no_line_in_the_room_either() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let before = said_there(chain);
    asks_the_task(&world);
    posts_there(&world, task, 5, "t1", RESULT);
    ends(&world, task, 8);
    refused_for_good(chain, 9);
    assert!(to_say(&world, first).is_empty());
    assert_eq!(said_there(chain), before);
}

#[test]
fn words_are_owed_until_a_post_names_them_or_they_are_left_unsaid() {
    let Talk { world, first, task } = talking();
    asks_the_task(&world);
    posts_there(&world, task, 5, "t1", RESULT);
    let words = the_words(&world, first);
    posts_there(&world, first, 8, "f2", "I am looking at it.");
    assert_eq!(the_words(&world, first), words, "that was something else");

    let ask = json!({ "hand": { "from": first, "to": task, "text": "Is it so on a phone?" } });
    let mut asks_the_writer = to_harness(ask);
    asks_the_writer["owed"] = json!([words.0]);
    let asks_the_writer = ("f3", "network_call", asks_the_writer);
    calls(&world, first, 10, asks_the_writer);
    assert!(heard(&world.chain, task, "Is it so on a phone?"));
    assert_eq!(the_words(&world, first), words, "it says them still");

    let marks = json!({ "answered": { "at": into_it(), "seq": words.0 } });
    tries(&world, first, 12, ("f4", "network_call", to_harness(marks)));
    let told = refused(&world.chain, first, "f4");
    assert!(told.contains("nothing was marked"), "{told}");
    assert_eq!(the_words(&world, first), words, "they are no message there");

    let leaves = || to_harness(json!({ "leave_unsaid": { "owed": words.0 } }));
    calls(&world, first, 14, ("f5", "network_call", leaves()));
    assert!(to_say(&world, first).is_empty());
    tries(&world, first, 16, ("f6", "network_call", leaves()));
    let told = refused(&world.chain, first, "f6");
    assert!(told.contains("nothing was left unsaid"), "{told}");
}

#[test]
fn words_above_a_buried_thread_are_for_the_one_that_has_the_thread() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let room = super::places::opened_at(&world, "general");
    starts(&world, NEWER_POSTS);
    asks_the_task(&world);
    let text = format!("{} {RESULT}", link_to_the_thread(chain));
    calls(&world, task, 5, ("t1", "post", answer_above(&text, &[])));
    assert!(to_say(&world, room).is_empty(), "it talks above the thread");
    let (owed, words) = the_words(&world, first);
    let says = answer_above(&words, &[owed]);
    calls(&world, first, 8, ("f2", "post", says));
    assert!(message(chain, format!("harness-{first}-f2")).is_some());
    assert!(to_say(&world, first).is_empty());
}

#[test]
fn an_agent_gives_no_thread_of_a_room_to_a_conversation_opened_for_something_else() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    let chain = &world.chain;
    world.post(ADA, "general", "m1", "the build is red");
    asks_at(&world, "first", "t1", &world.asks("look at general"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let place = json!({ "thread": { "channel": "general", "root": 1 } });
    let bind = |to: u64| to_harness(json!({ "bind": { "thread": to, "place": place } }));
    let takes = [
        ("s1", "network_call", bind(first)),
        ("s2", "network_call", bind(second)),
    ];
    turn(&world, 3, &takes);
    for (call, _, _) in takes {
        let told = refused(chain, first, call);
        let stays = "stays with the one that talks in that room";
        assert!(told.contains(stays), "{told}");
    }
    binds(&world, second, the_thread()).expect("a person who manages it may");
}

/// Before, whoever wrote in a thread first had it in any room, and in one of agents alone it still has.
#[test]
fn a_thread_a_task_wrote_in_first_is_its_own_only_while_no_person_sits_in_the_room() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    world.post(ADA, "general", "m3", "the docs are old");
    let old = message(chain, "m3".into()).expect("it stands").seq;
    let chief = key_of(agents_room(&world, "yard"));
    world.post(&chief, "yard", "y1", "the tests are slow");
    let in_the_yard = Place::Thread {
        channel: "yard".into(),
        root: 1,
    };
    let its = |place: Place| (world.agent, place.key());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    SPEAKS.put(&ctx, &its(thread_in_general(old)), &task);
    SPEAKS.put(&ctx, &its(in_the_yard.clone()), &task);
    let has = |place: &Place| {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        let at = place.thread_address(place.root());
        let row = crate::speaks::holding(&ctx, world.agent, &at).unwrap();
        row.map(|row| row.id)
    };
    assert_eq!(has(&the_thread()), Some(first));
    assert_eq!(has(&thread_in_general(old)), None);
    assert_eq!(has(&in_the_yard), Some(task));
    world.post(ADA, "general", "m5", "the tests are slow");
    let given = thread_in_general(message(chain, "m5".into()).expect("it stands").seq);
    binds(&world, task, given.clone()).unwrap();
    assert_eq!(has(&given), Some(task));
    assert_eq!(
        has(&thread_in_general(old)),
        None,
        "it was given one thread"
    );
    in_thread_of(&world, old, ADA, "m4", &world.asks("mend them"));
    assert!(heard(chain, first, "mend them"));
    assert!(!heard(chain, task, "mend them"));

    let yard = || "yard".to_owned();
    let joins = chat::Op::Join {
        channel_id: yard(),
        joined: true,
    };
    chain.submit(signed(ADA), chat::PROGRAM, &joins).unwrap();
    assert_eq!(has(&in_the_yard), None);
    binds(&world, task, Place::Channel { channel: yard() }).unwrap();
    assert_eq!(
        has(&in_the_yard),
        Some(task),
        "it talks in that room by now"
    );
}

#[test]
fn a_command_posts_to_the_rooms_top_through_the_one_that_talks_there_and_is_told_so() {
    let Talk { world, first, task } = talking();
    let said = said_by(above_it(), "mine", "The nightly build is green.");
    let told = by_a_command(&world, task, said);
    let workspace_trait::CarriedAnswer::Answered(told) = told else {
        panic!("it is no refusal: {told:?}")
    };
    assert!(told.contains("handed_on"), "{told}");
    let words = the_words(&world, first).1;
    assert_eq!(words, "The nightly build is green.");
}
