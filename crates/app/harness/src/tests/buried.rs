//! An agent's late answer goes above the thread with its link, which settles the answer and hands
//! the turn back. Chat goes by time and a page by the posts since a person last wrote there.
use super::covers::{job, opened_for, seat_work, takes_in};
use super::places::agents_room;
use super::schedule::{answered, refused, schemed, succeeded, turn};
use super::*;
use crate::buried::NEWER_POSTS;

pub(super) fn linked() -> World {
    let roles = ::program::MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<super::listen::Heard>("crosspond");
    world
}

pub(super) fn said(world: &World, key: &[u8], at: ::conversations::Address, id: &str, text: &str) {
    let op = ::conversations::Op::Post {
        at,
        message_id: id.into(),
        blocks: ::conversations::parse_message(text),
        in_timeline: false,
    };
    let chain = &world.chain;
    chain
        .submit(signed(key), ::conversations::PROGRAM, &op)
        .unwrap();
}

pub(super) fn in_thread_of(world: &World, root: u64, key: &[u8], id: &str, text: &str) {
    let at = ::conversations::Address::in_thread(chat::room("general"), Some(root));
    said(world, key, at, id, text);
}

pub(super) fn in_thread(world: &World, key: &[u8], id: &str, text: &str) {
    in_thread_of(world, 1, key, id, text);
}

pub(super) const TEN_MINUTES: u64 = 600_000;

pub(super) fn ten_minutes_later(world: &World) {
    let now = world.chain.env(PROGRAM);
    world.chain.at(now.height, now.time + TEN_MINUTES);
}

fn noticed(world: &World, id: &str, thread: Option<u64>) {
    let op = ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), thread),
        message_id: id.into(),
        notice: ::conversations::Notice {
            kind: "task".into(),
            group: id.into(),
            subject: "a task".into(),
            link: None,
            status: ::conversations::message::Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        },
        by: None,
        text: None,
    };
    let chain = &world.chain;
    chain
        .submit(signed(BO), ::conversations::PROGRAM, &op)
        .unwrap();
}

pub(super) fn asked_in_the_thread(world: &World) -> u64 {
    world.post_owing(ADA, "general", "m1", "the build is red");
    in_thread(world, ADA, "m2", &format!("<@{}> fix it", world.agent));
    let thread = world.threads()[0].id;
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    thread
}

pub(super) fn another_agent(world: &World, name: &str) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = number(identity_op(&world.chain, ADA, create).unwrap());
    scripted(&world.chain, made, CONFIG);
    keyed(&world.chain, made);
    made
}

pub(super) fn opened(world: &World, agent: AccountNumber, place: Place) -> u64 {
    let open = Op::OpenThread { agent, place };
    abi::decode(&world.chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap()
}

pub(super) fn answer_in_the_thread() -> Value {
    json!({ "at": room_at("general"), "reply_to": 1, "text": "it builds" })
}

pub(super) fn answer_above(text: &str, owed: &[u64]) -> Value {
    json!({ "at": room_at("general"), "text": text, "owed": owed })
}

pub(super) fn link_in(refusal: &str) -> &str {
    let from = refusal.find("duck://").expect("the refusal names a link");
    refusal[from..].split_whitespace().next().unwrap()
}

pub(super) fn link_to_the_thread(chain: &MockChain) -> String {
    link_to_thread(chain, 1)
}

pub(super) fn link_to_thread(chain: &MockChain, root: u64) -> String {
    link_into(chain, "general", root)
}

fn link_into(chain: &MockChain, room: &str, root: u64) -> String {
    let label = String::from_utf8(chain.env(PROGRAM).chain_id.to_vec()).unwrap();
    let here = ducklink::ChainId::of(&label, &[0x11; 32]).unwrap();
    ducklink::mint(&here.to_string(), chat::PROGRAM, &[room, &root.to_string()]).unwrap()
}

pub(super) fn heard(chain: &MockChain, thread: u64, words: &str) -> bool {
    (frames(chain, thread).into_iter())
        .chain(held(chain, thread))
        .any(|body| body.text().contains(words))
}

#[test]
fn a_busy_room_does_not_bury_a_thread_before_ten_minutes() {
    let world = linked();
    let chain = &world.chain;
    let thread = asked_in_the_thread(&world);
    chain.at(2, TEN_MINUTES - 1);
    for n in 0..6 {
        world.post_owing(BO, "general", &format!("s{n}"), "another matter");
    }
    noticed(&world, "n1", None);
    turn(&world, 3, &[("p1", "post", answer_in_the_thread())]);
    succeeded(chain, thread, "p1");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_buried_thread_sends_the_answer_to_the_top_level_with_the_link_that_settles_it() {
    let world = linked();
    let chain = &world.chain;
    let thread = asked_in_the_thread(&world);
    let owed = owed_lines(chain, world.agent);
    assert_eq!(owed.len(), 1);
    ten_minutes_later(&world);
    turn(&world, 3, &[("p1", "post", answer_in_the_thread())]);
    let told = refused(chain, thread, "p1");
    assert!(told.contains("nothing was sent"), "{told}");
    assert!(told.contains("10 minutes"), "{told}");
    assert!(
        told.contains("message 1 in chat channel general is buried"),
        "{told}"
    );
    assert_eq!(owed_lines(chain, world.agent), owed);
    let text = format!("it builds {}", link_in(&told));
    turn(&world, 5, &[("p2", "post", answer_above(&text, &owed))]);
    succeeded(chain, thread, "p2");
    assert!(owed_lines(chain, world.agent).is_empty());
    let gists = super::gists::told(chain, thread, 1).concat();
    let answered_at = gists.iter().find_map(|told| match told {
        crate::GistTold::Asked(asked) => Some(&asked.answered_at),
        _ => None,
    });
    let linked = gists.iter().rev().find_map(|told| match told {
        crate::GistTold::Posted { linked, .. } => Some(linked),
        _ => None,
    });
    let its_thread = Place::Thread {
        channel: "general".into(),
        root: 1,
    };
    assert_eq!(answered_at, Some(&vec![its_thread]));
    assert_eq!(linked, answered_at, "the link says whose answer it is");
}

#[test]
fn an_answer_above_a_buried_thread_without_its_link_is_refused_with_the_link() {
    let world = linked();
    let chain = &world.chain;
    let thread = asked_in_the_thread(&world);
    let owed = owed_lines(chain, world.agent);
    ten_minutes_later(&world);
    let unlinked = answer_above("it builds", &owed);
    turn(&world, 3, &[("p1", "post", unlinked)]);
    let told = refused(chain, thread, "p1");
    assert!(told.contains("does not answer owed"), "{told}");
    assert!(told.contains("is buried"), "{told}");
    assert_eq!(owed_lines(chain, world.agent), owed);
    let text = format!("it builds {}", link_in(&told));
    turn(&world, 5, &[("p2", "post", answer_above(&text, &owed))]);
    succeeded(chain, thread, "p2");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn another_persons_word_opens_a_buried_thread_again_for_ten_minutes() {
    let world = linked();
    let thread = asked_in_the_thread(&world);
    ten_minutes_later(&world);
    in_thread(&world, BO, "m9", "any news?");
    world.chain.at(2, 2 * TEN_MINUTES - 1);
    let mut first = answer_in_the_thread();
    first["ends_turn"] = json!(false);
    turn(&world, 3, &[("p1", "post", first)]);
    succeeded(&world.chain, thread, "p1");
    world.chain.at(4, 2 * TEN_MINUTES);
    turn(&world, 5, &[("p2", "post", answer_in_the_thread())]);
    assert!(refused(&world.chain, thread, "p2").contains("10 minutes"));
}

#[test]
fn a_deleted_reply_does_not_reopen_the_thread() {
    let world = linked();
    let thread = asked_in_the_thread(&world);
    ten_minutes_later(&world);
    in_thread(&world, BO, "m3", "wrong thread");
    let delete = ::conversations::Op::Delete {
        resource: chat::room("general"),
        seq: 3,
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &delete)
        .unwrap();
    turn(&world, 3, &[("p1", "post", answer_in_the_thread())]);
    assert!(refused(&world.chain, thread, "p1").contains("10 minutes"));
}

fn listens_in_general(world: &World, agent: AccountNumber) {
    let listen = ::conversations::Op::Listen {
        resource: chat::room("general"),
        listening: true,
    };
    let chain = &world.chain;
    chain
        .submit(signed(&key_of(agent)), ::conversations::PROGRAM, &listen)
        .unwrap();
}

/// ADA asks at the top level tagging nobody, and the agent listening there answers above the buried
/// thread.
fn answered_above_what_nobody_was_tagged_in() -> (World, u64) {
    let world = linked();
    let chain = &world.chain;
    listens_in_general(&world, world.agent);
    world.post_owing(ADA, "general", "m1", "is the build red?");
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let owed = owed_lines(chain, world.agent);
    ten_minutes_later(&world);
    let text = format!("no, green {}", link_to_the_thread(chain));
    turn(&world, 3, &[("p1", "post", answer_above(&text, &owed))]);
    succeeded(chain, thread, "p1");
    (world, thread)
}

#[test]
fn a_reply_under_a_message_answered_above_reaches_the_agent_that_answered() {
    let (world, thread) = answered_above_what_nobody_was_tagged_in();
    in_thread(&world, BO, "m2", "since when?");
    assert!(heard(&world.chain, thread, "since when?"));
    in_thread(&world, ADA, "m3", "and the tests?");
    assert!(heard(&world.chain, thread, "and the tests?"));
}

#[test]
fn what_a_person_adds_under_their_own_message_reaches_the_agent_before_it_answers() {
    let world = linked();
    let chain = &world.chain;
    listens_in_general(&world, world.agent);
    world.post_owing(ADA, "general", "m1", "is the build red?");
    let thread = world.threads()[0].id;
    in_thread(&world, ADA, "m2", "the one of last night");
    assert!(heard(chain, thread, "the one of last night"));
}

#[test]
fn a_thread_another_person_speaks_in_is_between_people() {
    let world = linked();
    let chain = &world.chain;
    listens_in_general(&world, world.agent);
    world.post_owing(ADA, "general", "m1", "anyone for lunch?");
    let thread = world.threads()[0].id;
    in_thread(&world, BO, "m2", "kimchi stew");
    in_thread(&world, ADA, "m3", "noon then");
    assert!(!heard(chain, thread, "kimchi stew"));
    assert!(!heard(chain, thread, "noon then"));
}

#[test]
fn a_link_to_a_thread_the_agent_had_no_turn_in_only_cites_it() {
    let world = linked();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "keep an eye on the builds", Some(WINDOW));
    let owed = owed_lines(chain, world.agent);
    world.post_owing(ADA, "general", "m2", "the build is red");
    ten_minutes_later(&world);
    let text = format!("seen {}", link_to_thread(chain, 2));
    turn(&world, 3, &[("p1", "post", answer_above(&text, &owed))]);
    succeeded(chain, thread, "p1");
    in_thread_of(&world, 2, BO, "m3", "who broke it?");
    assert!(!heard(chain, thread, "who broke it?"));
}

#[test]
fn a_link_takes_no_thread_from_the_agent_tagged_in_it() {
    let world = linked();
    let chain = &world.chain;
    listens_in_general(&world, world.agent);
    world.post_owing(ADA, "general", "m1", "is the build red?");
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let (other, _) = super::outside::outside(&world);
    let ask = format!("<@{other}> you look");
    in_thread(&world, ADA, "m2", &ask);
    answered_by(chain, world.agent);
    ten_minutes_later(&world);
    let text = format!("unrelated, see {}", link_to_the_thread(chain));
    turn(&world, 3, &[("p1", "post", answer_above(&text, &[]))]);
    succeeded(chain, thread, "p1");
    in_thread(&world, ADA, "m3", "and the tests?");
    assert!(!heard(chain, thread, "and the tests?"));
    assert!(super::outside::owes(&world, other).contains(&"m3".to_owned()));
}

#[test]
fn neither_another_agent_nor_a_notice_reopens_the_thread() {
    let world = linked();
    let chief = another_agent(&world, "Chief");
    let thread = asked_in_the_thread(&world);
    ten_minutes_later(&world);
    noticed(&world, "n1", Some(1));
    in_thread(&world, &key_of(chief), "m9", "I looked at it too");
    turn(&world, 3, &[("p1", "post", answer_in_the_thread())]);
    let told = refused(&world.chain, thread, "p1");
    assert!(told.contains("is buried"), "{told}");
}

#[test]
fn an_answer_above_reaches_the_conversation_that_asked_in_the_thread() {
    let world = linked();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    world.post_owing(ADA, "general", "m1", "the build is red");
    let asking = opened(
        &world,
        chief,
        Place::Thread {
            channel: "general".into(),
            root: 1,
        },
    );
    let ask = format!("<@{}> is it fixed?", world.agent);
    in_thread(&world, &key_of(chief), "m2", &ask);
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    ten_minutes_later(&world);
    let text = format!("it builds {}", link_to_the_thread(chain));
    turn(&world, 3, &[("p1", "post", answer_above(&text, &[]))]);
    succeeded(chain, thread, "p1");
    assert!(heard(chain, asking, "it builds"));
}

#[test]
fn one_answer_above_several_buried_threads_reaches_each_conversation_that_asked() {
    let world = linked();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    let grace = another_agent(&world, "Grace");
    let mut asking = Vec::new();
    for (root, asker) in [(1, chief), (2, grace), (3, chief)] {
        world.post_owing(ADA, "general", &format!("m{root}"), "a matter");
        let place = Place::Thread {
            channel: "general".into(),
            root,
        };
        asking.push(opened(&world, asker, place));
    }
    let ask = format!("<@{}> is it fixed?", world.agent);
    for (root, asker) in [(1, chief), (2, grace), (3, chief)] {
        in_thread_of(&world, root, &key_of(asker), &format!("q{root}"), &ask);
    }
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let owed = owed_lines(chain, world.agent);
    assert_eq!(owed.len(), 3);
    ten_minutes_later(&world);
    let links = [1, 2, 3].map(|root| link_to_thread(chain, root));
    let text = format!("it builds {}", links.join(" "));
    turn(&world, 3, &[("p1", "post", answer_above(&text, &owed))]);
    succeeded(chain, thread, "p1");
    assert!(owed_lines(chain, world.agent).is_empty());
    for waiting in asking {
        assert!(heard(chain, waiting, "it builds"), "conversation {waiting}");
    }
}

/// Chief began a thread in a room of agents alone, which the task takes in.
fn task_covers_a_thread_of_chiefs(world: &mut World) -> AccountNumber {
    seat_work(world);
    let chief = agents_room(world, "yard");
    world.post_owing(&key_of(chief), "yard", "m1", "the build is red");
    takes_in(world, "task", in_the_yard(1));
    chief
}

fn in_the_yard(root: u64) -> ::conversations::Address {
    ::conversations::Address::in_thread(chat::room("yard"), Some(root))
}

#[test]
fn a_conversation_bound_elsewhere_may_reply_under_the_answer_that_reached_it() {
    let mut world = linked();
    let chief = task_covers_a_thread_of_chiefs(&mut world);
    let chain = &world.chain;
    let asking = opened(
        &world,
        chief,
        Place::Resource {
            resource: job("task"),
            root: None,
        },
    );
    let ask = format!("<@{}> is it fixed?", world.agent);
    said(&world, &key_of(chief), in_the_yard(1), "m2", &ask);
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    ten_minutes_later(&world);
    let text = format!("it builds {}", link_into(chain, "yard", 1));
    let above = json!({ "at": room_at("yard"), "text": text });
    turn(&world, 3, &[("p1", "post", above)]);
    succeeded(chain, thread, "p1");
    assert!(heard(chain, asking, "it builds"));
    let its_seq = 3;
    let under_it = json!({ "at": room_at("yard"), "reply_to": its_seq, "text": "good" });
    turn(&world, 5, &[("c1", "post", under_it)]);
    succeeded(chain, asking, "c1");
}

#[test]
fn a_conversation_bound_elsewhere_answers_above_the_thread_it_heard_and_nowhere_else() {
    let mut world = linked();
    let chief = key_of(task_covers_a_thread_of_chiefs(&mut world));
    let chain = &world.chain;
    let work = opened_for(&world, "task");
    let ask = format!("<@{}> fix it", world.agent);
    said(&world, &chief, in_the_yard(1), "m2", &ask);
    assert!(heard(chain, work, "fix it"));
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let owed = owed_lines(chain, world.agent);
    ten_minutes_later(&world);
    let there = |text: &str, reply_to: Option<u64>, owed: &[u64]| json!({ "at": room_at("yard"), "reply_to": reply_to, "text": text, "owed": owed });
    let in_it = there("it builds", Some(1), &[]);
    turn(&world, 3, &[("p1", "post", in_it)]);
    let told = refused(chain, work, "p1");
    assert!(told.contains("is buried"), "{told}");
    turn(&world, 5, &[("p2", "post", there("it builds", None, &[]))]);
    let elsewhere = refused(chain, work, "p2");
    assert!(elsewhere.contains("is bound to"), "{elsewhere}");
    let text = format!("it builds {}", link_in(&told));
    turn(&world, 7, &[("p3", "post", there(&text, None, &owed))]);
    succeeded(chain, work, "p3");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_booked_post_is_judged_as_it_runs() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "report at block 10", Some(WINDOW));
    let post = json!({ "post": {
        "at": {
            "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" },
            "anchor": [{ "kind": "message", "id": "1" }],
        },
        "message_id": "late",
        "blocks": [{ "paragraph": [{ "text": "the report", "marks": [] }] }],
        "in_timeline": false,
    } });
    let run = json!({ "height": 10, "program": ::conversations::PROGRAM, "op": post });
    turn(&world, 3, &[("b1", "schedule_run", run)]);
    let entry = answered(chain, thread, "b1")["entry"].as_u64().unwrap();
    chain.at(5, 0);
    let words = json!([{ "type": "text", "text": "Booked." }]);
    model_says(chain, words, "end_turn");
    chain.at(10, TEN_MINUTES);
    chain.at(11, TEN_MINUTES);
    let Reply::Booking(Some(booking)) = chain.query(PROGRAM, &Query::Booking { entry }).unwrap()
    else {
        panic!("harness answers a booking")
    };
    let ran = booking.ran.expect("the run ran");
    assert!(ran.failed && ran.text.contains("is buried"), "{}", ran.text);
}

const SHEETS: &str = "sheets";

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum SheetsOp {
    Discuss = 0,
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum SheetsQuery {
    Discussable { kind: String, id: String } = 0,
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum SheetsReply {
    Discussable(Option<::conversations::Access>) = 0,
}

struct Sheets;

impl ::program::Program for Sheets {
    const NAME: &'static str = SHEETS;
    type Op = SheetsOp;
    type Query = SheetsQuery;
    type Reply = SheetsReply;

    fn execute(ctx: &::program::ExecCtx, op: SheetsOp) -> Result<(), Error> {
        let SheetsOp::Discuss = op;
        let hooks = ::conversations::Op::Register {
            hooks: ::conversations::Hooks {
                discussable: ::conversations::Tags { query: 0, reply: 0 },
                may_post: None,
                told: None,
                link: None,
                hand: None,
                label: None,
            },
        };
        let no_threads = ::conversations::Op::Switch {
            switch: ::conversations::Switch::Threads,
            on: false,
        };
        let tells_the_sheet = ::conversations::Op::Switch {
            switch: ::conversations::Switch::NotifyParent,
            on: true,
        };
        for op in [hooks, no_threads, tells_the_sheet] {
            ctx.emit(::conversations::PROGRAM, &op, ::program::Reply::None);
        }
        Ok(())
    }

    fn query(_: &::program::QueryCtx, _: SheetsQuery) -> Result<SheetsReply, Error> {
        Ok(SheetsReply::Discussable(Some(
            ::conversations::Access::OPEN,
        )))
    }
}

pub(super) fn sheet() -> ::conversations::Resource {
    ::conversations::Resource::new(SHEETS, "sheet", "1")
}

pub(super) fn block(id: &str) -> ::conversations::Address {
    let part = ::conversations::Part::new("block", id);
    ::conversations::Address::at(sheet(), vec![part])
}

fn on_block(world: &World, id: &str, message: &str, text: &str) {
    said(world, BO, block(id), message, text);
}

fn starts_on_the_sheet(world: &World, posts: u64) {
    for n in 0..posts {
        let at = ::conversations::Address::of(sheet());
        said(world, BO, at, &format!("s{n}"), "another matter");
    }
}

pub(super) fn with_a_sheet() -> World {
    let mut world = linked();
    world.chain.seat::<Sheets>(SHEETS);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: SHEETS.into(),
    };
    let chain = &world.chain;
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    chain
        .submit(signed(ADA), SHEETS, &SheetsOp::Discuss)
        .unwrap();
    world
}

pub(super) fn asked_on_a_block() -> (World, u64) {
    let world = with_a_sheet();
    let chain = &world.chain;
    on_block(
        &world,
        "5",
        "c1",
        &format!("<@{}> is this right?", world.agent),
    );
    let thread = world.threads()[0].id;
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    (world, thread)
}

fn answer_on_the_sheet(anchor: Value, text: &str) -> Value {
    let resource = json!({ "program": SHEETS, "kind": "sheet", "id": "1" });
    json!({ "at": { "resource": resource, "anchor": anchor }, "text": text })
}

fn block_five() -> Value {
    json!([{ "kind": "block", "id": "5" }])
}

#[test]
fn a_blocks_comments_stay_open_through_the_notices_other_blocks_leave_on_the_page() {
    let (world, thread) = asked_on_a_block();
    ten_minutes_later(&world);
    starts_on_the_sheet(&world, NEWER_POSTS - 1);
    for n in 0..NEWER_POSTS {
        on_block(&world, "6", &format!("o{n}"), "elsewhere on the page");
    }
    let answer = answer_on_the_sheet(block_five(), "it is");
    turn(&world, 3, &[("p1", "post", answer)]);
    succeeded(&world.chain, thread, "p1");
}

#[test]
fn a_mention_it_does_not_answer_is_told_to_its_author_where_no_threads_are_kept() {
    let world = with_a_sheet();
    manager_only(&world);
    let asks = format!("<@{}> is this right?", world.agent);
    on_block(&world, "5", "c1", &asks);
    let asked = ::conversations::Query::MessageById {
        message_id: undelivered(world.agent, "c1"),
    };
    let told = world.chain.query(::conversations::PROGRAM, &asked).unwrap();
    let ::conversations::Reply::Message(Some(told)) = told else {
        panic!("{told:?}")
    };
    assert_eq!(told.author, Principal::Account(world.agent));
    assert_eq!(told.thread, None);
    let words = "doesn't take messages from you";
    assert!(told.text.contains(words), "{}", told.text);
}

#[test]
fn a_buried_blocks_answer_lands_in_the_pages_own_conversation() {
    let (world, thread) = asked_on_a_block();
    let chain = &world.chain;
    let owed = owed_lines(chain, world.agent);
    assert_eq!(owed.len(), 1);
    starts_on_the_sheet(&world, NEWER_POSTS);
    let answer = answer_on_the_sheet(block_five(), "it is");
    turn(&world, 3, &[("p1", "post", answer)]);
    let told = refused(chain, thread, "p1");
    assert!(told.contains("block 5"), "{told}");
    assert_eq!(owed_lines(chain, world.agent), owed);
    let text = format!("it is {}", link_in(&told));
    let answer = answer_on_the_sheet(json!([]), &text);
    turn(&world, 5, &[("p2", "post", answer)]);
    succeeded(chain, thread, "p2");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn an_answer_for_a_buried_block_reaches_who_asked_there_and_who_asked_on_the_page() {
    let world = with_a_sheet();
    let chain = &world.chain;
    let chief = another_agent(&world, "Chief");
    let grace = another_agent(&world, "Grace");
    let ask = format!("<@{}> is this right?", world.agent);
    said(&world, &key_of(grace), block("5"), "c1", &ask);
    let thread = world.threads()[0].id;
    starts_on_the_sheet(&world, NEWER_POSTS);
    let page = ::conversations::Address::of(sheet());
    said(&world, &key_of(chief), page, "c2", &ask);
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    turn(
        &world,
        3,
        &[("p1", "post", answer_on_the_sheet(block_five(), "it is"))],
    );
    let told = refused(chain, thread, "p1");
    let text = format!("it is {}", link_in(&told));
    let answer = answer_on_the_sheet(json!([]), &text);
    turn(&world, 5, &[("p2", "post", answer)]);
    succeeded(chain, thread, "p2");
    for asker in [chief, grace] {
        let [conversation] = conversations_of(&world, asker)[..] else {
            panic!("the answer opened one conversation of agent {asker}")
        };
        assert!(heard(chain, conversation, "it is"), "agent {asker}");
    }
}

fn conversations_of(world: &World, agent: AccountNumber) -> Vec<u64> {
    let asked = Query::Threads {
        agent,
        page: PageRequest::every(),
    };
    let Reply::Threads(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers an agent's conversations")
    };
    page.items.iter().map(|row| row.id).collect()
}

#[test]
fn the_post_tool_says_the_rule_harness_holds() {
    let rule = format!("{NEWER_POSTS} newer posts");
    let said = crate::tools::find("post").unwrap().description;
    assert!(said.contains("10 minutes"), "{said}");
    assert!(said.contains(&rule), "{said}");
}
