//! A thread belongs to the first conversation of an agent that wrote there: it alone goes on hearing
//! and answering there, whatever is linked or bound around it, until it passes the thread on. Another
//! of the agent's says its own at the top level, and a line in the thread opens that.
use super::buried::{
    another_agent, answer_above, answer_in_the_thread, asked_in_the_thread, heard, in_thread,
    link_in, link_to_thread, opened,
};
use super::covers::{asks_at, opened_for, seat_work, takes_in};
use super::places::{opened_at, post};
use super::post_facts::facts;
use super::refusals::line as message;
use super::schedule::{entry_of, refused, schemed_and_linked, succeeded, turn};
use super::*;
use crate::speaks::SAID_ELSEWHERE;

/// Ada asked in a thread of general and `first` answered her there; `task` is another conversation of
/// the agent's, whose task takes that thread in.
struct Talk {
    world: World,
    first: u64,
    task: u64,
}

fn talking() -> Talk {
    let mut world = schemed_and_linked();
    seat_work(&mut world);
    let first = asked_in_the_thread(&world);
    turn(&world, 3, &[("f1", "post", answer_in_the_thread())]);
    succeeded(&world.chain, first, "f1");
    let task = opened_for(&world, "task");
    takes_in(&world, "task", "general", Some(1));
    Talk { world, first, task }
}

fn asks_the_task(world: &World) {
    let ask = format!("<@{}> say how it went", world.agent);
    asks_at(world, "task", "t0", &ask);
}

fn the_thread() -> Place {
    Place::Thread {
        channel: "general".into(),
        root: 1,
    }
}

fn into_it() -> Value {
    json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [{ "kind": "message", "id": "1" }] })
}

fn above_it() -> Value {
    json!({ "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" }, "anchor": [] })
}

fn said_by(at: Value, id: &str, text: &str) -> Value {
    json!({ "post_text": { "at": at, "message_id": id, "text": text } })
}

fn booked(height: u64, op: Value) -> Value {
    json!({ "height": height, "program": ::conversations::PROGRAM, "op": op })
}

fn to_harness(op: Value) -> Value {
    json!({ "program": PROGRAM, "op": op })
}

fn to_conversations(op: Value) -> Value {
    json!({ "program": ::conversations::PROGRAM, "op": op })
}

/// How a conversation sends these words above the thread.
type Sends<'a> = &'a dyn Fn(&World, u64, &str);

/// What a command on a computer is answered for an op it sends in a conversation.
fn by_a_command(world: &World, thread: u64, op: Value) -> ::workspace::CarriedAnswer {
    let chain = &world.chain;
    let sent_before = carried(chain, thread).len();
    let carried_op = ::workspace::Carried {
        call: 1,
        agent: world.agent,
        program: ::conversations::PROGRAM.into(),
        request: ::workspace::CarriedRequest::Op(op.to_string()),
        ask: format!("ask-{sent_before}"),
    };
    let op = Op::Carried {
        thread,
        call: "s1".into(),
        carried: carried_op,
    };
    let from = Origin::Program(::workspace::PROGRAM.into());
    chain.submit(from, PROGRAM, &op).unwrap();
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

fn lines(chain: &MockChain) -> Vec<::conversations::MsgRow> {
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
    let is_a_line = |row: &::conversations::MsgRow| {
        row.notice()
            .is_some_and(|notice| notice.kind == SAID_ELSEWHERE)
    };
    replies.items.into_iter().filter(is_a_line).collect()
}

/// The conversations rest from this block on, with nothing left that they owe; one that has work is
/// asked once more before it does.
fn rests(world: &World, mut at: u64) {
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
fn whoever_talks_in_a_thread_goes_on_with_the_first_that_answered_and_another_says_its_own_above() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    asks_the_task(&world);
    let later = booked(90, said_by(into_it(), "later", "it still builds"));
    let calls = [
        ("t1", "post", answer_in_the_thread()),
        ("t2", "schedule_run", later),
    ];
    turn(&world, 5, &calls);
    for call in ["t1", "t2"] {
        let told = refused(chain, task, call);
        assert!(told.contains("nothing was sent"), "{told}");
        assert!(told.contains("belongs to your"), "{told}");
    }
    let link = link_in(&refused(chain, task, "t1")).to_owned();
    let text = format!("{link} It **builds** again.\n\nHere is why it did not.");
    turn(&world, 7, &[("t3", "post", answer_above(&text, &[]))]);
    succeeded(chain, task, "t3");

    let above = message(chain, format!("harness-{task}-t3")).expect("it is said above");
    let [line] = lines(chain).try_into().expect("one line opens it");
    let notice = line.notice().unwrap();
    assert_eq!(notice.subject, "It builds again.");
    let opens = ducklink::path(chat::PROGRAM, &["general", &above.seq.to_string()]);
    assert_eq!(notice.link, opens);
    let from = facts(chain, vec![line.message_id.clone()], PageRequest::every());
    assert_eq!(from.items[0].conversation, task, "it says which wrote it");

    in_thread(&world, ADA, "m3", "thanks, tag it too");
    assert!(heard(chain, first, "tag it too"));
    assert!(!heard(chain, task, "tag it too"));
}

#[test]
fn a_line_is_no_word_of_the_agents_in_the_thread() {
    let Talk { world, first, task } = talking();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    in_thread(&world, &key_of(chief), "c1", "I look at the tests");
    asks_the_task(&world);
    let text = format!("it builds {}", link_to_thread(chain, 1));
    turn(&world, 5, &[("t1", "post", answer_above(&text, &[]))]);
    succeeded(chain, task, "t1");
    assert_eq!(lines(chain).len(), 1);
    in_thread(&world, ADA, "m3", "how long will it take");
    assert!(!heard(chain, first, "how long will it take"), "Chief's");
}

#[test]
fn what_another_says_above_leaves_the_answer_the_first_owes_in_the_thread() {
    let Talk { world, task, .. } = talking();
    let chain = &world.chain;
    asks_the_task(&world);
    in_thread(&world, ADA, "m3", "and the docs?");
    let owed = owed_lines(chain, world.agent);
    let [the_tasks, _] = called(chain).try_into().expect("each is asked");
    let text = format!("it builds {}", link_to_thread(chain, 1));
    let says = json!([tool_use("t1", "post", answer_above(&text, &[]))]);
    chain.at(5, 0);
    let said = Answer::Output(reply(says, "tool_use", 10));
    answer(chain, &the_tasks, said);
    chain.at(6, 0);
    let_call_run(chain, "t1");
    succeeded(chain, task, "t1");
    assert_eq!(lines(chain).len(), 1);
    assert_eq!(owed_lines(chain, world.agent), owed);
}

#[test]
fn what_a_conversation_owes_in_a_thread_that_went_to_another_it_answers_above() {
    let world = schemed_and_linked();
    let chain = &world.chain;
    let first = asked_in_the_thread(&world);
    opened(&world, world.agent, the_thread());
    turn(&world, 3, &[("f1", "post", answer_in_the_thread())]);
    let told = refused(chain, first, "f1");
    assert!(told.contains("belongs to your"), "{told}");
    let owed = owed_lines(chain, world.agent);
    assert_eq!(owed.len(), 1);
    let text = format!("it builds {}", link_in(&told));
    turn(&world, 5, &[("f2", "post", answer_above(&text, &owed))]);
    succeeded(chain, first, "f2");
    assert!(owed_lines(chain, world.agent).is_empty());
    assert_eq!(lines(chain).len(), 1);
}

#[test]
fn an_answer_above_ends_what_its_conversation_owes_in_the_thread_by_whichever_way_it_is_sent() {
    let notice = |text: &str| {
        let line = json!({ "kind": "build", "group": "b1", "subject": "it builds", "link": null, "status": "note", "detail": "", "concerns": [] });
        json!({ "notify": { "at": above_it(), "message_id": "mine", "notice": line, "by": null, "text": text } })
    };
    let calls = |world: &World, op: Value| {
        turn(world, 3, &[("f1", "network_call", to_conversations(op))]);
    };
    let post = |text: &str| said_by(above_it(), "mine", text);
    let ways: [(&str, Sends); 4] = [
        ("a call", &|world, _, text| calls(world, post(text))),
        ("a notice", &|world, _, text| calls(world, notice(text))),
        ("a booking", &|world, _, text| {
            turn(world, 3, &[("f1", "schedule_run", booked(10, post(text)))]);
            world.chain.at(11, 0);
        }),
        ("a command", &|world, first, text| {
            by_a_command(world, first, post(text));
        }),
    ];
    for (way, sends) in ways {
        let world = schemed_and_linked();
        let chain = &world.chain;
        let first = asked_in_the_thread(&world);
        opened(&world, world.agent, the_thread());
        assert_eq!(owed_lines(chain, world.agent).len(), 1, "{way}");
        let text = format!("it builds {}", link_to_thread(chain, 1));
        sends(&world, first, &text);
        assert!(message(chain, "mine".into()).is_some(), "{way}");
        assert!(owed_lines(chain, world.agent).is_empty(), "{way}");
        assert_eq!(lines(chain).len(), 1, "{way}");
    }
}

#[test]
fn a_post_that_is_refused_is_kept_as_nobodys_and_leaves_the_one_that_has_its_id_as_it_was() {
    let Talk { world, first, task } = talking();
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
        matches!(&again, ::workspace::CarriedAnswer::Refused(_)),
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
        assert!(told.contains("it alone passes the thread on"), "{told}");
    }
    rests(&world, 7);
    in_thread(&world, ADA, "m3", "let the other one say it");
    turn(&world, 12, &[("f2", "network_call", bind)]);
    succeeded(chain, first, "f2");
    rests(&world, 14);
    in_thread(&world, ADA, "m4", "how did it go");
    assert!(heard(chain, task, "how did it go"));
    assert!(!heard(chain, first, "how did it go"));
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

#[test]
fn a_booked_word_goes_by_whose_the_thread_is_as_it_runs() {
    let world = schemed_and_linked();
    let chain = &world.chain;
    let first = asked_in_the_thread(&world);
    let linking = format!("the report {}", link_to_thread(chain, 1));
    let calls = [
        (
            "b1",
            "schedule_run",
            booked(10, said_by(into_it(), "in-it", "the report")),
        ),
        (
            "b2",
            "schedule_run",
            booked(12, said_by(above_it(), "above-it", &linking)),
        ),
    ];
    turn(&world, 3, &calls);
    let entries = ["b1", "b2"].map(|call| entry_of(chain, first, call));
    rests(&world, 5);
    opened(&world, world.agent, the_thread());
    chain.at(11, 0);
    chain.at(13, 0);
    let ran = entries.map(|entry| {
        let asked = Query::Booking { entry };
        let Reply::Booking(Some(booking)) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("harness answers a booking")
        };
        booking.ran.expect("the run ran")
    });
    let [in_it, above] = ran;
    assert!(in_it.failed, "{}", in_it.text);
    assert!(in_it.text.contains("belongs to your"), "{}", in_it.text);
    assert!(!above.failed, "{}", above.text);
    assert_eq!(lines(chain).len(), 1);
}

#[test]
fn what_a_command_on_a_computer_sends_goes_by_whose_the_thread_is_too() {
    let Talk { world, task, .. } = talking();
    let chain = &world.chain;
    let sends = |id: &str, at: Value, text: &str| by_a_command(&world, task, said_by(at, id, text));
    let in_it = sends("s1", into_it(), "it builds");
    assert!(
        matches!(&in_it, ::workspace::CarriedAnswer::Refused(why) if why.contains("belongs to your")),
        "{in_it:?}"
    );
    let words = "it builds again ".repeat(12);
    let text = format!("{words} {}", link_to_thread(chain, 1));
    let above = sends("s2", above_it(), &text);
    assert!(
        matches!(&above, ::workspace::CarriedAnswer::Answered(_)),
        "{above:?}"
    );
    let [line] = lines(chain).try_into().expect("one line opens it");
    let subject = &line.notice().unwrap().subject;
    assert!(subject.chars().count() <= 121, "{subject}");
    let kept = subject.strip_suffix('…').expect("it is cut");
    let left_out = words.strip_prefix(kept).expect("its first words");
    assert!(left_out.starts_with(' '), "{subject} ends with a word");
}
