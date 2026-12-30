//! A thread belongs to the first conversation of an agent that wrote there: it alone goes on hearing
//! and answering there, whatever is linked or bound around it, until it passes the thread on. Another
//! of the agent's says its own at the top level, and a line in the thread opens that.
use super::buried::{
    another_agent, answer_above, answer_in_the_thread, asked_in_the_thread, heard, in_thread,
    in_thread_of, link_in, link_to_thread, opened,
};
use super::covers::{asks_at, job, opened_for, seat_work, takes_in};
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
    asks_at(world, "task", "t0", &world.asks("say how it went"));
}

fn the_thread() -> Place {
    thread_in_general(1)
}

fn thread_in_general(root: u64) -> Place {
    Place::Thread {
        channel: "general".into(),
        root,
    }
}

fn general() -> Place {
    Place::Channel {
        channel: "general".into(),
    }
}

fn binds(world: &World, conversation: u64, place: Place) -> Result<Vec<u8>, Error> {
    let bind = Op::Bind {
        thread: conversation,
        place,
    };
    world.chain.submit(signed(ADA), PROGRAM, &bind)
}

/// Two conversations of the agent's, each opened for a task of its own, and general with two threads.
struct Tasks {
    world: World,
    first: u64,
    second: u64,
}

fn two_tasks() -> Tasks {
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
fn owes(world: &World, conversation: u64) -> Vec<u64> {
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
fn by_a_command(world: &World, thread: u64, op: Value) -> workspace_trait::CarriedAnswer {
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
    in_thread(&world, ADA, "m3", "let the other one say it");
    turn(&world, 12, &[("f2", "network_call", bind)]);
    succeeded(chain, first, "f2");
    rests(&world, 14);
    in_thread(&world, ADA, "m4", "how did it go");
    assert!(heard(chain, task, "how did it go"));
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
        ("f1", "network_call", bind(&thread)),
        ("f2", "network_call", bind(&room)),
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

#[test]
fn a_room_is_passed_on_but_for_the_threads_the_one_that_gives_it_talks_in() {
    let Tasks {
        world,
        first,
        second,
    } = two_tasks();
    let chain = &world.chain;
    binds(&world, first, general()).unwrap();
    world.post(ADA, "general", "m1", "the build is red");
    in_thread(&world, ADA, "m2", &world.asks("fix it"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    turn(&world, 3, &[("f1", "post", answer_in_the_thread())]);
    succeeded(chain, first, "f1");
    in_thread(&world, ADA, "m3", &world.asks("tag it too"));
    world.post_owing(ADA, "general", "m4", &world.asks("the docs are old"));
    let [in_the_thread, above] = owes(&world, first)[..] else {
        panic!("it owes both: {:?}", owes(&world, first))
    };

    binds(&world, second, general()).unwrap();
    assert_eq!(owes(&world, first), [in_the_thread]);
    assert_eq!(owes(&world, second), [above]);
    in_thread(&world, ADA, "m5", "and the changelog");
    assert!(heard(chain, first, "and the changelog"));
    assert!(!heard(chain, second, "and the changelog"));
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
        matches!(&in_it, workspace_trait::CarriedAnswer::Refused(why) if why.contains("belongs to your")),
        "{in_it:?}"
    );
    let words = "it builds again ".repeat(12);
    let text = format!("{words} {}", link_to_thread(chain, 1));
    let above = sends("s2", above_it(), &text);
    assert!(
        matches!(&above, workspace_trait::CarriedAnswer::Answered(_)),
        "{above:?}"
    );
    let [line] = lines(chain).try_into().expect("one line opens it");
    let subject = &line.notice().unwrap().subject;
    assert!(subject.chars().count() <= 121, "{subject}");
    let kept = subject.strip_suffix('…').expect("it is cut");
    let left_out = words.strip_prefix(kept).expect("its first words");
    assert!(left_out.starts_with(' '), "{subject} ends with a word");
}
