//! An agent whose turns another program does whole (whole_turns.rs), run here by the real `acp` with
//! the test as its computer: what each turn is sent, how its calls run and their results come back,
//! what becomes of a turn that breaks, and what harness never sends for it.
use std::cell::Cell;

use ::program::Program as _;
use abi::carrier::{self, halo as carried};
use abi::role::halo::Capability;
use acp_adapter_antigravity::PROGRAM as ANTIGRAVITY;
use acp_adapter_claude_code::PROGRAM as CLAUDE_CODE;
use harness_provider_trait::Answering;
use model_wire::{Block, Class, Event as Says, Failure, Filled, Over, Stop as Stops, Usage};

use super::buried::{TEN_MINUTES, link_to_the_thread, linked};
use super::conversations::bind;
use super::pictures::{attached, put, put_with};
use super::under_way::{YARD, discussed_yard_on, finish, shut};
use super::*;
use crate::schema::tests::packed;
use crate::{Draft, DraftHeld, PostFate, PostHeard};

mod long;

const COMMAND: &str = "coder";
/// A file no adapter knows.
const CODER: &str = "/home/ada/.local/bin/coder";
const ROOM: &str = "general";

fn by_ada(chain: &MockChain, op: halo::Op) {
    chain.submit(signed(ADA), halo::PROGRAM, &op).unwrap();
}

fn powers(chain: &MockChain, program: &str, grants: Vec<Capability>) {
    let granted = halo::Op::Grants {
        program: program.into(),
        grants: Some(halo::Grants {
            grants,
            targets: Vec::new(),
        }),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &granted).unwrap();
}

/// Ada's computer lets acp start this file there.
fn approves(chain: &MockChain, file: &str) {
    approves_as(chain, COMMAND, file);
}

fn approves_as(chain: &MockChain, name: &str, file: &str) {
    let approve = halo::Op::ApproveCommand {
        node: NODE.to_vec(),
        program: acp::PROGRAM.into(),
        name: name.into(),
        command: halo::Command {
            file: file.into(),
            words: vec!["acp".into()],
            parts: None,
            sha256: Some([9; 32]),
            folder: "/home/ada/garden".into(),
            connect: vec![443],
        },
    };
    by_ada(chain, approve);
}

/// Ada's computer runs acp for her.
fn computer(world: &World) {
    let chain = &world.chain;
    powers(
        chain,
        acp::PROGRAM,
        vec![Capability::Command, Capability::Submit],
    );
    let store = chain.host(halo::PROGRAM);
    let env = ::program::Env {
        origin: signed(&NODE),
        ..::program::MockHost::env(halo::PROGRAM)
    };
    let accepts = Capability::ALL.to_vec();
    let act = carrier::Act::Halo(carried::Act::Describe { accepts });
    store
        .attempt(|| halo::Halo::carrier(&store.exec(env), act))
        .unwrap();
    let ada_alone = halo::Callers::Named(Vec::new());
    let does = [Capability::Command];
    halo::mock::places(chain, ADA, &NODE, acp::PROGRAM, &does, ada_alone);
}

fn settings(provider: &str, tools: &[&str]) -> String {
    let config = Config {
        model: acp::ITS_OWN_CHOICE.into(),
        ..scout()
    };
    let pin = Pin {
        tools: Some(tools.iter().map(|tool| (*tool).to_owned()).collect()),
        ..pin_of(provider)
    };
    one_conversation(&config, pin)
}

/// Scout answers Ada alone, on her computer, with the tools named here.
pub(super) fn brought(tools: &[&str]) -> World {
    brought_to(world(), tools)
}

fn brought_to(world: World, tools: &[&str]) -> World {
    let world = named(world, acp::PROGRAM, tools);
    let chain = &world.chain;
    approves(chain, CODER);
    let allow = acp::Op::AllowQuestions {
        agent: world.agent,
        node: NODE.to_vec(),
        command: COMMAND.into(),
        allowed: true,
    };
    chain.submit(signed(ADA), acp::PROGRAM, &allow).unwrap();
    world
}

/// Scout's settings name `provider`, and nothing is approved on Ada's computer yet. The adapters answer
/// whoever fills the role `acp`.
fn named(mut world: World, provider: &str, tools: &[&str]) -> World {
    world.chain.give_role("acp", acp::PROGRAM);
    world.chain.seat_awaiting::<acp::Acp>(acp::PROGRAM);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: acp::PROGRAM.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    computer(&world);
    manager_only(&world);
    commit(&world.chain, ADA, CONFIG, &settings(provider, tools));
    world
}

/// A turn the computer was handed, and the request it is asked with.
struct Turn {
    id: u64,
    /// The provider its agent's settings name.
    handed_to: String,
    asked: Value,
    /// The place of its answer's next event, after the one that says it has begun.
    next: Cell<u64>,
}

impl Turn {
    fn talk(&self) -> String {
        self.asked["cache_key"].as_str().unwrap().to_owned()
    }

    fn told(&self) -> String {
        self.asked["messages"].to_string()
    }

    fn tools(&self) -> Vec<&str> {
        let tools = self.asked["tools"].as_array().unwrap().iter();
        tools.map(|tool| tool["name"].as_str().unwrap()).collect()
    }
}

fn next_block(chain: &MockChain) {
    let height = chain.env(PROGRAM).height;
    chain.at(height + 1, chain.env(PROGRAM).time);
}

pub(super) fn turns_open(chain: &MockChain) -> Vec<u64> {
    pictures_looked(chain);
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let open = acp::TURNS.all(&ctx).unwrap().into_iter();
    open.map(|(id, _)| id).collect()
}

fn read(chain: &MockChain, parts: &[BlobId]) -> Value {
    let host = chain.host(acp::PROGRAM).borrow();
    let joined: Vec<u8> = parts
        .iter()
        .flat_map(|part| host.blobs[part].body.clone())
        .collect();
    serde_json::from_slice(&joined).expect("the parts join into JSON")
}

fn turn(chain: &MockChain) -> Turn {
    next_block(chain);
    let [id] = turns_open(chain).try_into().expect("one turn is open");
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let waits_for_a_computer = halo_queue::waiting(&ctx, id).unwrap().is_some();
    if waits_for_a_computer {
        by_the_computer(chain, acp::Op::Take { id });
        next_block(chain);
    }
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let call = halo_queue::call_of(&ctx, id).unwrap().unwrap();
    let handed: acp::Handed = abi::decode(&call.ask).unwrap();
    Turn {
        id,
        handed_to: handed.provider,
        asked: read(chain, &handed.body),
        next: Cell::new(1),
    }
}

fn by_the_computer(chain: &MockChain, op: acp::Op) {
    chain.submit(signed(&NODE), acp::PROGRAM, &op).unwrap();
}

fn begins(chain: &MockChain, turn: &Turn) {
    let began = acp::Op::Began {
        id: turn.id,
        talk: acp::Talk {
            name: turn.talk(),
            session: "s-1".into(),
        },
    };
    by_the_computer(chain, began);
}

fn event(turn: &Turn, says: &Says) -> acp::Event {
    let seq = turn.next.get();
    turn.next.set(seq + 1);
    acp::event(turn.id, seq, says)
}

/// The block at `place` of the answer, whole: the first is at 1, after what says the turn has begun.
fn whole(turn: &Turn, place: u64, block: Block) -> Vec<acp::Event> {
    let opens = Says::Block {
        index: place,
        block,
    };
    let is_whole = Says::End { index: place };
    vec![event(turn, &opens), event(turn, &is_whole)]
}

fn says(chain: &MockChain, turn: &Turn, place: u64, block: Block) {
    by_the_computer(chain, acp::Op::Events(whole(turn, place, block)));
}

/// The agent took what came of a call.
fn has(chain: &MockChain, turn: &Turn, call: &str) {
    let had = Says::Had { call: call.into() };
    by_the_computer(chain, acp::Op::Events(vec![event(turn, &had)]));
}

fn text(words: &str) -> Block {
    Block::Text {
        text: words.into(),
        citations: Vec::new(),
    }
}

fn a_call(id: &str, tool: &str, input: Value) -> Block {
    Block::ToolUse {
        id: id.into(),
        name: tool.into(),
        input: input.to_string(),
    }
}

fn a_step(id: &str) -> Block {
    Block::ServerToolUse {
        id: id.into(),
        name: "read a file".into(),
        input: "{}".into(),
    }
}

fn a_step_is_over(id: &str) -> Block {
    let sealed = json!({ "type": "tool_result", "tool_use_id": id, "content": "done" });
    Block::ServerToolResult {
        sealed: sealed.to_string(),
    }
}

fn ends(chain: &MockChain, turn: &Turn) {
    ends_with(chain, turn, Usage::default(), None);
}

fn ends_with(chain: &MockChain, turn: &Turn, usage: Usage, context: Option<Filled>) {
    ends_saying(chain, turn, Vec::new(), usage, context);
}

fn ends_saying(
    chain: &MockChain,
    turn: &Turn,
    last: Vec<acp::Event>,
    usage: Usage,
    context: Option<Filled>,
) {
    let over = Over {
        model: acp::ITS_OWN_CHOICE.into(),
        stop: Stops::EndTurn,
        usage,
        context,
    };
    ends_at(chain, turn, last, over);
}

/// What harness says where the agent could stop, which it may once it did something or as it begins to answer.
fn is_to_stop(chain: &MockChain, turn: &Turn, has_worked: bool) -> bool {
    let asked = acp::Query::Interrupts {
        id: turn.id,
        has_worked,
    };
    let reply: acp::Reply = chain.query(acp::PROGRAM, &asked).unwrap();
    matches!(reply, acp::Reply::Enough(true))
}

const USED_UNTIL_IT_STOPPED: Usage = Usage {
    input: 61_000,
    output: 940,
    cache_read: 12_000,
    cache_write: 0,
};

/// The agent stopped as harness said, and all it still had to say of its answer lands with the end.
fn stops(chain: &MockChain, turn: &Turn, last: Vec<acp::Event>) {
    let over = Over {
        model: acp::ITS_OWN_CHOICE.into(),
        stop: Stops::ToolUse,
        usage: USED_UNTIL_IT_STOPPED,
        context: None,
    };
    ends_at(chain, turn, last, over);
}

/// What the last turn of a conversation counts as used.
fn used(chain: &MockChain, thread: u64) -> Option<crate::Usage> {
    let mut newest_first = frames(chain, thread).into_iter().rev();
    newest_first.find_map(|body| match body {
        Body::Turn { usage, .. } => Some(usage),
        _ => None,
    })
}

const CUT_OFF: &str = "(This was cut off.)";

/// The turn ends as one whose program was started again in the middle of it.
fn breaks_off(chain: &MockChain, turn: &Turn, place: u64) {
    says(chain, turn, place, text(CUT_OFF));
    let over = Over {
        model: acp::ITS_OWN_CHOICE.into(),
        stop: Stops::Pause,
        usage: Usage::default(),
        context: None,
    };
    ends_at(chain, turn, Vec::new(), over);
}

fn ends_at(chain: &MockChain, turn: &Turn, mut last: Vec<acp::Event>, over: Over) {
    last.push(event(turn, &Says::Over(over)));
    let end = acp::Op::End {
        id: turn.id,
        last,
        events: turn.next.get(),
        answer: answered(),
        forgets: None,
    };
    by_the_computer(chain, end);
}

fn answered() -> Vec<u8> {
    abi::encode(&http::Response {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
        body: Vec::new(),
    })
}

/// The turn is over as it ends (`ends`), and its command stays open.
fn ends_staying(chain: &MockChain, turn: &Turn) {
    let over = Says::Over(Over {
        model: acp::ITS_OWN_CHOICE.into(),
        stop: Stops::EndTurn,
        usage: Usage::default(),
        context: None,
    });
    let stays_open = acp::Op::StaysOpen {
        id: turn.id,
        last: vec![event(turn, &over)],
        events: turn.next.get(),
        answer: answered(),
        kept: Vec::new(),
    };
    by_the_computer(chain, stays_open);
}

/// The whole of a turn that says one thing, whose command stays open.
fn answers_and_stays(chain: &MockChain, words: &str) -> Turn {
    let turn = turn(chain);
    begins(chain, &turn);
    says(chain, &turn, 1, text(words));
    ends_staying(chain, &turn);
    turn
}

/// The commands the computer is to stop, by the turn that started each.
fn stopping(chain: &MockChain) -> Vec<u64> {
    let env = chain.env(PROGRAM);
    chain.at(env.height + 2, env.time);
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let stopping = acp::STOPPING.all(&ctx).unwrap().into_iter();
    stopping.map(|(_, started_by)| started_by).collect()
}

/// The whole of a turn that says one thing.
fn answers(chain: &MockChain, words: &str) -> Turn {
    let turn = turn(chain);
    begins(chain, &turn);
    says(chain, &turn, 1, text(words));
    ends(chain, &turn);
    turn
}

fn posted(chain: &MockChain, thread: u64) -> ::conversations::MsgRow {
    let height = chain.env(PROGRAM).height;
    super::light::posted(chain, thread, height + 1)
}

fn in_thread(world: &World, id: &str, root: u64, words: &str) {
    let post = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room(ROOM), Some(root)),
        message_id: id.into(),
        blocks: ::conversations::parse_message(&format!("<@{}> {words}", world.agent)),
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &post)
        .unwrap();
}

fn mentions(world: &World, id: &str, words: &str) {
    let said = format!("<@{}> {words}", world.agent);
    world.post_owing(ADA, ROOM, id, &said);
}

fn the_thread(world: &World) -> u64 {
    let [thread] = world.threads().try_into().expect("one conversation");
    thread.id
}

fn returned(chain: &MockChain, turn: &Turn, call: &str) -> Option<Value> {
    let asked = acp::Query::Returned {
        id: turn.id,
        calls: vec![call.into()],
    };
    let reply = chain.query(acp::PROGRAM, &asked).unwrap();
    let acp::Reply::Returned(mut calls) = reply else {
        panic!("Returned answers what came of calls, not {reply:?}")
    };
    let parts = calls.pop().flatten()?;
    Some(read(chain, &parts))
}

fn runs(chain: &MockChain, call: &str) {
    next_block(chain);
    let_call_run(chain, call);
}

const A_LIST: &str = "network_accounts";
/// What the list says of Scout, and nothing else it is told does.
const LISTED: &str = "an agent managed by";

#[test]
fn a_thread_is_one_talk_that_is_told_only_what_is_new_there() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let first = answers(chain, "At noon.");
    assert_eq!(first.tools(), [A_LIST]);
    assert!(first.told().contains("when is lunch?"));
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.author, Principal::Account(world.agent));
    assert_eq!(answer.thread, Some(1));
    assert_eq!(answer.blocks, ::conversations::parse_message("At noon."));
    assert!(owed_lines(chain, world.agent).is_empty());
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "nothing is left to ask it");

    in_thread(&world, "m2", 1, "and dinner?");
    let second = turn(chain);
    assert_eq!(second.talk(), first.talk());
    assert!(second.told().contains("and dinner?"));
    for told_before in ["when is lunch?", "At noon."] {
        assert!(!second.told().contains(told_before), "{}", second.told());
    }
}

#[test]
fn its_final_text_answers_even_where_the_network_says_to_use_a_tool() {
    use super::network_context::{ROOT, told_of_a_network};
    let world = brought(&["post", "network_call"]);
    let chain = &world.chain;
    told_of_a_network(chain);
    let rule = "Always use post or network_call with owed.";
    commit(chain, ADA, &format!("{ROOT}/network.md"), rule);
    mentions(&world, "m1", "hi~");
    let first = answers(chain, "Hi.");
    let system = first.asked["system"].to_string();
    let (_, after) = system.split_once(rule).expect("the network's own rule");
    assert!(after.contains("closes those `owed` numbers for you"));
    assert!(after.contains("Use no tool to send or close this reply, even if network"));
    assert!(after.contains("For a different thread or place, use `post` if available"));
    let tools = first.asked["tools"].as_array().unwrap();
    for name in ["post", "network_call"] {
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        let owed = &tool["schema"]["properties"]["owed"]["description"];
        assert!(
            owed.as_str()
                .unwrap()
                .contains("answered by your final text")
        );
        if name == "post" {
            let says = tool["description"].as_str().unwrap();
            assert!(says.contains("not to acknowledge or answer here"));
            assert!(!says.contains("before you read anything"));
        }
    }
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.thread, Some(1));
    assert_eq!(answer.blocks, ::conversations::parse_message("Hi."));
    assert!(owed_lines(chain, world.agent).is_empty());
    next_block(chain);
    assert!(turns_open(chain).is_empty());
}

#[test]
fn a_whole_turn_keeps_the_same_reply_rule_with_a_light_manual() {
    let world = brought(&[]);
    let chain = &world.chain;
    let pin = Pin {
        light: Some(crate::config::Light { tools: Vec::new() }),
        ..pin_of(acp::PROGRAM)
    };
    let config = Config {
        model: acp::ITS_OWN_CHOICE.into(),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &one_conversation(&config, pin));
    mentions(&world, "m1", "hi~");
    let first = answers(chain, "Hi.");
    let system = first.asked["system"].to_string();
    assert!(system.contains("Answer by writing"));
    assert!(system.contains("Use no tool to send or close this reply"));
    assert!(first.tools().is_empty());
    assert_eq!(posted(chain, the_thread(&world)).thread, Some(1));
}

#[test]
fn a_talk_keeps_the_system_prompt_it_began_with_and_is_told_what_changed() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let first = answers(chain, "At noon.");
    let began_with = first.asked["system"].to_string();
    assert!(began_with.contains("the last message you heard that still waits"));
    assert!(!began_with.contains("Answer there: post at"));
    posted(chain, the_thread(&world));

    let edited = format!("{}\n\nLunch is at one now.", settings(acp::PROGRAM, &[]));
    commit(chain, ADA, CONFIG, &edited);
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "a change alone asks nothing");
    in_thread(&world, "m2", 1, "and dinner?");
    let second = turn(chain);
    assert_eq!(second.asked["system"].to_string(), began_with);
    assert!(second.told().contains("Lunch is at one now."));
    let again = begins_again_with_no_session(chain, &second);
    let anew = again.asked["system"].to_string();
    assert!(anew.contains("Lunch is at one now."), "{anew}");
}

#[test]
fn threads_and_direct_rooms_are_heard_in_the_same_talk() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let lunch = answers(chain, "At noon.");
    posted(chain, the_thread(&world));
    mentions(&world, "m2", "where is Bo?");
    let bo = answers(chain, "In the garden.");
    assert_eq!(posted(chain, the_thread(&world)).thread, Some(3));
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "scout".into(),
    };
    chain.submit(signed(ADA), chat::PROGRAM, &open).unwrap();
    let room = chat::dm_channel_id(world.ada, world.agent);
    world.post_owing(ADA, &room, "d1", "are you there?");
    next_block(chain);
    let direct = turn(chain);
    assert_eq!(world.threads().len(), 1);
    let mut talks = vec![lunch.talk(), bo.talk(), direct.talk()];
    talks.sort();
    talks.dedup();
    assert_eq!(talks.len(), 1, "{talks:?}");
    assert!(!direct.told().contains("where is Bo?"));
}

#[test]
fn comments_on_three_paragraphs_then_the_page_reach_one_talk_and_each_answer_goes_back() {
    use super::buried::{block, said, sheet, with_a_sheet};
    let world = brought_to(with_a_sheet(), &[]);
    let chain = &world.chain;
    let mut talks = Vec::new();
    for (id, at, request, answer) in [
        (
            "m1",
            block("lead"),
            "can we link the freely updated to extending doc",
            "Linked.",
        ),
        (
            "m2",
            block("mission"),
            "lets create our missions page (seaparte in blog)",
            "Created.",
        ),
        ("m3", block("body"), "make better", "I edited it."),
        (
            "m4",
            ::conversations::Address::of(sheet()),
            "need u to preserve my tone",
            "I kept your wording.",
        ),
    ] {
        said(&world, ADA, at.clone(), id, &world.asks(request));
        let sent = answers(chain, answer);
        assert!(sent.told().contains(request), "{}", sent.told());
        assert!(!sent.told().contains("no longer remember"));
        talks.push(sent.talk());
        let reply = posted(chain, the_thread(&world));
        assert_eq!(reply.root_key, at.root_key());
        assert_eq!(reply.thread, None);
        assert_eq!(reply.blocks, ::conversations::parse_message(answer));
    }
    talks.dedup();
    assert_eq!(talks.len(), 1);
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_second_thread_writing_while_an_answer_goes_out_is_heard_next_and_answered_there() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let lunch = turn(chain);
    begins(chain, &lunch);
    says(chain, &lunch, 1, text("At noon."));
    next_block(chain);
    mentions(&world, "m2", "where is Bo?");
    assert_eq!(turns_open(chain), [lunch.id]);
    ends(chain, &lunch);
    assert_eq!(posted(chain, the_thread(&world)).thread, Some(1));
    let bo = answers(chain, "In the garden.");
    assert_eq!(lunch.talk(), bo.talk());
    assert!(bo.told().contains("where is Bo?"));
    assert_eq!(posted(chain, the_thread(&world)).thread, Some(2));
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_session_lost_between_threads_is_told_the_record_at_both() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    answers(chain, "At noon.");
    posted(chain, the_thread(&world));
    mentions(&world, "m2", "where is Bo?");
    answers(chain, "In the garden.");
    posted(chain, the_thread(&world));
    in_thread(&world, "m3", 1, "and dinner?");
    let again = begins_again_with_no_session(chain, &turn(chain));
    for word in [
        "You spoke here before",
        "At noon.",
        "In the garden.",
        "and dinner?",
    ] {
        assert_eq!(again.told().matches(word).count(), 1, "{}", again.told());
    }
}

fn with_one_conversation() -> World {
    let world = brought(&[]);
    let chain = &world.chain;
    let config = Config {
        single_conversation: true,
        model: acp::ITS_OWN_CHOICE.into(),
        ..scout()
    };
    let pin = Pin {
        tools: Some(Vec::new()),
        ..pin_of(acp::PROGRAM)
    };
    commit(chain, ADA, CONFIG, &one_conversation(&config, pin));
    world
}

#[test]
fn renewing_the_single_conversation_stops_its_turn_and_gives_the_question_to_its_heir() {
    let world = with_one_conversation();
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let first = turn(chain);
    begins(chain, &first);
    let original = the_thread(&world);
    let heir = super::conversations::renew_of(&world, original).unwrap();
    assert!(!goes_on(chain, &first));
    assert_eq!(
        super::conversations::renew_of(&world, original).unwrap(),
        heir
    );
    let next = answers(chain, "At noon.");
    assert_ne!(first.talk(), next.talk());
    assert_eq!(
        next.told().matches("when is lunch?").count(),
        1,
        "{}",
        next.told()
    );
    assert_eq!(posted(chain, heir).thread, Some(1));
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn renewing_the_single_conversation_starts_fresh_and_reopening_it_keeps_that_talk() {
    let world = with_one_conversation();
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let lunch = answers(chain, "At noon.");
    let first = the_thread(&world);
    posted(chain, first);
    assert_eq!(
        bind(&world, ADA, super::conversations::in_room(ROOM)).unwrap(),
        first
    );
    let renewed = super::conversations::renewed(chain, ADA, &Op::Renew { thread: first }).unwrap();
    let noticed = answers(chain, "Starting afresh.");
    assert!(
        noticed.told().contains("harness renewed"),
        "{}",
        noticed.told()
    );
    mentions(&world, "m2", "where is Bo?");
    let bo = answers(chain, "In the garden.");
    assert_ne!(lunch.talk(), bo.talk());
    posted(chain, renewed);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: renewed })
        .unwrap();
    mentions(&world, "m3", "and now?");
    assert_eq!(turn(chain).talk(), bo.talk());
}

#[test]
fn a_command_is_stopped_once_nothing_goes_on_with_its_talk() {
    let world = with_one_conversation();
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let lunch = answers_and_stays(chain, "At noon.");
    let first = the_thread(&world);
    posted(chain, first);
    assert_eq!(stopping(chain), Vec::<u64>::new());
    let renewed = super::conversations::renew_of(&world, first).unwrap();
    assert_eq!(stopping(chain), [lunch.id], "its talk is another");
    by_the_computer(chain, acp::Op::Stopped { id: lunch.id });
    let afresh = answers_and_stays(chain, "Starting afresh.");
    assert_eq!(stopping(chain), Vec::<u64>::new());
    let close = Op::Close { thread: renewed };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert_eq!(stopping(chain), [afresh.id]);
}

#[test]
fn a_command_goes_on_where_its_place_is_opened_again() {
    let (world, thread, turn) = builds_the_ark();
    let chain = &world.chain;
    says(chain, &turn, 1, text("I began."));
    ends_staying(chain, &turn);
    let heir = super::conversations::renew_of(&world, thread).unwrap();
    assert_eq!(stopping(chain), Vec::<u64>::new(), "its talk goes on");
    let next = answers_and_stays(chain, "I went on.");
    assert_eq!(next.talk(), turn.talk());
    let close = Op::Close { thread: heir };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert_eq!(stopping(chain), [turn.id]);
}

#[test]
fn an_old_discussion_moves_with_its_record_but_a_place_opened_for_work_stays() {
    use super::buried::{block, said, with_a_sheet};
    let world = brought_to(with_a_sheet(), &[]);
    let chain = &world.chain;
    let own = bind(&world, ADA, Place::of(block("budget"), None)).unwrap();
    next_block(chain);
    let at = block("body");
    let former = bind(&world, ADA, Place::of(at.clone(), None)).unwrap();
    said(&world, ADA, at.clone(), "m1", &world.asks("make better"));
    let old = answers(chain, "I edited it.");
    posted(chain, former);
    mentions(&world, "m2", "when is lunch?");
    let common = answers(chain, "At noon.");
    let current = world
        .threads()
        .into_iter()
        .find(|row| row.id != own && row.id != former)
        .unwrap();
    posted(chain, current.id);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::cut_off::SINCE.put(&ctx, &chain.env(PROGRAM).height);
    let mut after = None;
    loop {
        after = crate::conversations::shared_talks_page(&ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert!(!crate::agents::thread(&ctx, own).unwrap().closed);
    assert!(crate::agents::thread(&ctx, former).unwrap().closed);
    said(
        &world,
        ADA,
        at.clone(),
        "m3",
        &world.asks("preserve my tone"),
    );
    let new = answers(chain, "I kept your wording.");
    assert_eq!(new.talk(), common.talk());
    assert_ne!(new.talk(), old.talk());
    for word in ["make better", "I edited it.", "preserve my tone"] {
        assert_eq!(new.told().matches(word).count(), 1, "{}", new.told());
    }
    assert!(!new.told().contains("no longer remember"));
    assert_eq!(posted(chain, current.id).root_key, at.root_key());
}

#[test]
fn what_is_said_at_a_place_it_bound_to_a_conversation_of_its_own_goes_on_with_that_talk() {
    let world = brought(&[]);
    let chain = &world.chain;
    bind(&world, ADA, super::conversations::in_room(ROOM)).unwrap();
    mentions(&world, "m1", "dig the beds");
    let first = answers(chain, "The beds are dug.");
    let thread = the_thread(&world);
    posted(chain, thread);
    world.post_owing(ADA, ROOM, "m2", "How the beds are looked over.");
    answers(chain, "Looked over.");
    posted(chain, thread);
    let asked = ::conversations::Query::MessageById {
        message_id: "m2".into(),
    };
    let ::conversations::Reply::Message(Some(opened)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("m2 stands");
    };
    let bind = |thread: u64| Op::Bind {
        thread,
        place: Place::Thread {
            channel: ROOM.into(),
            root: opened.seq,
        },
    };
    let nobodys = refused(&world, PROGRAM, abi::encode(&bind(thread + 1)));
    assert!(nobodys.is_some(), "only a conversation of its own");
    assert_eq!(refused(&world, PROGRAM, abi::encode(&bind(thread))), None);
    chain.submit(signed(ADA), PROGRAM, &bind(thread)).unwrap();
    in_thread(&world, "m3", opened.seq, "dig the left one deeper");
    let second = answers(chain, "It is deeper now.");
    assert_eq!(second.talk(), first.talk());
    assert_eq!(second.asked["system"], first.asked["system"]);
    let system = first.asked["system"].to_string();
    assert!(system.contains("the last message you heard that still waits"));
    assert!(second.told().contains("only messages from these places"));
    assert!(second.told().contains("dig the left one deeper"));
    assert!(!second.told().contains("dig the beds"), "{}", second.told());
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.thread, Some(opened.seq));
}

#[test]
fn a_talk_it_no_longer_remembers_is_told_what_was_said_there() {
    let world = brought(&[]);
    let chain = &world.chain;
    let rule = "Use the local time.";
    super::rules::set_rules(&world, rule);
    mentions(&world, "m1", "when is lunch?");
    assert_eq!(answers(chain, "At noon.").told().matches(rule).count(), 1);
    posted(chain, the_thread(&world));
    in_thread(&world, "m2", 1, "and dinner?");
    let gone = turn(chain);
    assert!(!gone.told().contains(rule));
    let again = begins_again_with_no_session(chain, &gone);
    assert_eq!(again.told().matches(rule).count(), 1, "{}", again.told());
    for told in [
        "You spoke here before and no longer remember it.",
        "when is lunch?",
        "At noon.",
        "and dinner?",
    ] {
        assert!(again.told().contains(told), "{told}: {}", again.told());
    }
    assert!(
        !again.told().contains("In the thread of message"),
        "it has one place"
    );
}

#[test]
fn a_rule_that_is_already_in_the_news_is_not_repeated_as_a_talk_begins_again() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    answers(chain, "At noon.");
    posted(chain, the_thread(&world));
    let rule = "Use the local time.";
    super::rules::set_rules(&world, rule);
    in_thread(&world, "m2", 1, "and dinner?");
    let gone = turn(chain);
    assert_eq!(gone.told().matches(rule).count(), 1);
    let again = begins_again_with_no_session(chain, &gone);
    assert_eq!(again.told().matches(rule).count(), 1, "{}", again.told());
}

/// The computer finds that the turn's session is gone, and the turn is asked again.
fn begins_again_with_no_session(chain: &MockChain, gone: &Turn) -> Turn {
    let failure = Failure::new(Class::Dropped, "the session is gone");
    let answer = http::Response {
        status: 502,
        headers: vec![("content-type".into(), "application/json".into())],
        body: serde_json::to_vec(&failure).unwrap(),
    };
    let end = acp::Op::End {
        id: gone.id,
        last: Vec::new(),
        events: 0,
        answer: abi::encode(&answer),
        forgets: Some(gone.talk()),
    };
    by_the_computer(chain, end);
    next_block(chain);
    let again = turn(chain);
    assert_eq!(again.talk(), gone.talk());
    again
}

#[test]
fn a_talk_of_several_places_it_no_longer_remembers_is_told_what_was_said_at_each() {
    let world = brought(&[]);
    let chain = &world.chain;
    bind(&world, ADA, super::conversations::in_room(ROOM)).unwrap();
    mentions(&world, "m1", "dig the beds");
    answers(chain, "The beds are dug.");
    let thread = the_thread(&world);
    let answer = posted(chain, thread);
    let beds = "beds";
    super::conversations::room(&world, beds);
    for before in 1..answer.seq {
        let id = format!("b{before}");
        world.post_owing(ADA, beds, &id, "Looked over: the left one is flat.");
    }
    let bind = Op::Bind {
        thread,
        place: super::conversations::in_room(beds),
    };
    chain.submit(signed(ADA), PROGRAM, &bind).unwrap();
    let said = format!("<@{}> dig it deeper", world.agent);
    world.post_owing(ADA, beds, "b", &said);
    let gone = turn(chain);
    let again = begins_again_with_no_session(chain, &gone);
    for told in [
        "You spoke here before and no longer remember it.",
        "dig the beds",
        "The beds are dug.",
        "Looked over: the left one is flat.",
    ] {
        assert!(again.told().contains(told), "{told}: {}", again.told());
    }
    let times = again.told().matches("dig it deeper").count();
    assert_eq!(times, 1, "{}", again.told());
    let ids = ["b".to_owned(), answer.message_id];
    let [asked, answer] = ids.map(|message_id| {
        let asked = ::conversations::Query::MessageById { message_id };
        match chain.query(::conversations::PROGRAM, &asked).unwrap() {
            ::conversations::Reply::Message(Some(row)) => row,
            other => panic!("it stands: {other:?}"),
        }
    });
    assert_eq!(asked.seq, answer.seq, "one number in two places");
}

#[test]
fn a_call_runs_while_the_turn_goes_on_and_its_result_is_handed_to_it_once() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    mentions(&world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, a_call("c1", A_LIST, json!({})));
    assert_eq!(returned(chain, &first, "c1"), None);
    runs(chain, "c1");
    let result = returned(chain, &first, "c1").expect("the turn has the result");
    assert_eq!(result["call"], "c1");
    assert_eq!(result["failed"], false);
    assert!(result.to_string().contains(LISTED), "{result}");
    has(chain, &first, "c1");
    assert_eq!(turns_open(chain), [first.id], "the same turn goes on");
    says(chain, &first, 2, text("Scout does."));
    ends(chain, &first);
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.blocks, ::conversations::parse_message("Scout does."));
    next_block(chain);
    assert!(turns_open(chain).is_empty());
    in_thread(&world, "m2", 1, "and who else?");
    let second = turn(chain);
    assert!(!second.told().contains(LISTED), "{}", second.told());
}

/// A turn ends while a call of it is under way, whose result is there by then.
fn ends_with_a_call_under_way(world: &World) {
    let chain = &world.chain;
    mentions(world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, a_call("c1", A_LIST, json!({})));
    let under_way = acp::Op::UnderWay {
        id: first.id,
        call: "c1".into(),
    };
    by_the_computer(chain, under_way);
    runs(chain, "c1");
    assert!(returned(chain, &first, "c1").is_some());
    says(chain, &first, 2, text("I am looking."));
    ends(chain, &first);
    posted(chain, the_thread(world));
}

#[test]
fn a_result_the_turn_waits_no_longer_for_is_told_with_the_next() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    ends_with_a_call_under_way(&world);
    let second = turn(chain);
    assert!(second.told().contains(LISTED), "{}", second.told());
}

/// Scout's settings have it wait for every call it made.
fn waits_for_each_call(world: &World, tools: &[&str]) {
    let settings = settings(acp::PROGRAM, tools);
    let waits = "+++\ntool_continuation = \"sync\"\n";
    commit(
        &world.chain,
        ADA,
        CONFIG,
        &settings.replacen("+++\n", waits, 1),
    );
}

/// The calls the turn is to go on without.
fn left_under_way(chain: &MockChain, turn: &Turn) -> Vec<String> {
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let of_the_turn = acp::UNDER_WAY.prefix_of(&turn.id);
    let calls = acp::UNDER_WAY.scan(&ctx, of_the_turn).unwrap().into_iter();
    calls.map(|(_, call)| call).collect()
}

/// The agent was told that a call goes on.
fn goes_on_without(chain: &MockChain, turn: &Turn, call: &str) {
    let under_way = Says::UnderWay { call: call.into() };
    by_the_computer(chain, acp::Op::Events(vec![event(turn, &under_way)]));
}

/// A turn that asked who works here by each of these calls, of an agent that waits for each or doesn't.
fn asks_for_lists(world: &World, waits: bool, calls: &[(&str, Value)]) -> Turn {
    let chain = &world.chain;
    if waits {
        waits_for_each_call(world, &[A_LIST]);
    }
    mentions(world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    for (place, (call, input)) in (1..).zip(calls) {
        says(chain, &first, place, a_call(call, A_LIST, input.clone()));
    }
    next_block(chain);
    first
}

#[test]
fn a_turn_goes_on_without_its_calls_unless_the_settings_wait_for_each() {
    for (waits, goes_on_without) in [(false, vec!["c1", "c2"]), (true, Vec::new())] {
        let world = brought(&[A_LIST]);
        let chain = &world.chain;
        let calls = [("c1", json!({})), ("c2", json!({}))];
        let first = asks_for_lists(&world, waits, &calls);
        assert_eq!(left_under_way(chain, &first), goes_on_without);
        runs(chain, "c1");
        assert!(returned(chain, &first, "c1").is_some(), "it is handed over");
    }
}

#[test]
fn a_turn_goes_on_without_a_detached_call_and_may_end_before_it_whatever_the_settings_say() {
    for waits in [false, true] {
        let world = brought(&[A_LIST]);
        let chain = &world.chain;
        let first = asks_for_lists(&world, waits, &[("c1", json!({ "detach": true }))]);
        assert_eq!(left_under_way(chain, &first), ["c1"]);
        assert!(may_end(chain, &first));
    }
}

#[test]
fn a_post_is_answered_soon_enough_to_be_waited_for() {
    let world = brought(&[A_LIST, "post"]);
    let chain = &world.chain;
    let first = asks_for_lists(&world, false, &[]);
    let room = json!({ "program": chat::PROGRAM, "kind": "room", "id": ROOM });
    let post = json!({ "at": { "resource": room }, "reply_to": 1, "text": "I look." });
    says(chain, &first, 1, a_call("c1", "post", post));
    let nothing: [&str; 0] = [];
    assert_eq!(left_under_way(chain, &first), nothing);
    runs(chain, "c1");
    assert!(returned(chain, &first, "c1").is_some());
}

/// What harness says once the agent has nothing left to say and calls of its still run.
fn may_end(chain: &MockChain, turn: &Turn) -> bool {
    let asked = acp::Query::Enough { id: turn.id };
    let reply: acp::Reply = chain.query(acp::PROGRAM, &asked).unwrap();
    matches!(reply, acp::Reply::Enough(true))
}

#[test]
fn a_turn_stays_open_until_its_agent_has_what_came_of_its_calls() {
    for waits in [false, true] {
        let world = brought(&[A_LIST]);
        let chain = &world.chain;
        let first = asks_for_lists(&world, waits, &[("c1", json!({}))]);
        assert!(!may_end(chain, &first), "the call runs");
        runs(chain, "c1");
        assert!(!may_end(chain, &first), "its result is told in this turn");
        has(chain, &first, "c1");
        assert!(may_end(chain, &first));
    }
}

#[test]
fn a_turn_that_only_waits_for_its_calls_may_end_once_something_else_is_to_be_heard() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    let first = asks_for_lists(&world, false, &[("c1", json!({}))]);
    assert!(!may_end(chain, &first));
    in_thread(&world, "m2", 1, "only the gardeners");
    assert!(may_end(chain, &first));
}

#[test]
fn a_persons_message_ends_a_turn_that_goes_on_without_its_call() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    let first = asks_for_lists(&world, false, &[("c1", json!({}))]);
    in_thread(&world, "m2", 1, "only the gardeners");
    assert_eq!(
        turns_open(chain),
        [first.id],
        "its agent waits for the call"
    );
    goes_on_without(chain, &first, "c1");
    assert!(is_to_stop(chain, &first, true));
    stops(chain, &first, Vec::new());
    let second = turn(chain);
    assert_ne!(second.id, first.id);
    assert!(second.told().contains("only the gardeners"));
}

#[test]
fn a_result_a_turn_broke_off_on_is_told_again_once_it_is_asked_on() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    let first = asks_for_lists(&world, false, &[("c1", json!({ "detach": true }))]);
    goes_on_without(chain, &first, "c1");
    runs(chain, "c1");
    assert!(returned(chain, &first, "c1").is_some());
    breaks_off(chain, &first, 2);
    let second = turn(chain);
    for told in [GOES_ON, "Result of tool call c1", LISTED] {
        assert!(second.told().contains(told), "{}", second.told());
    }
}

#[test]
fn a_later_result_is_posted_where_the_call_was_asked_for() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    ends_with_a_call_under_way(&world);
    let second = turn(chain);
    begins(chain, &second);
    says(chain, &second, 1, text("Scout does."));
    ends(chain, &second);
    let told = posted(chain, the_thread(&world));
    assert_eq!(told.author, Principal::Account(world.agent));
    assert_eq!(told.thread, Some(1), "where the call was asked for");
    assert_eq!(told.blocks, ::conversations::parse_message("Scout does."));
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "its own words wake nobody");
}

fn is_posted_beside(world: &World, elapsed: u64, own: Value) -> bool {
    let chain = &world.chain;
    ends_with_a_call_under_way(world);
    let second = turn(chain);
    chain.at(chain.env(PROGRAM).height, elapsed);
    begins(chain, &second);
    says(chain, &second, 1, a_call("c2", "post", own));
    runs(chain, "c2");
    has(chain, &second, "c2");
    says(chain, &second, 2, text("I told Ada."));
    let before = super::light::last_answer(chain);
    ends(chain, &second);
    super::light::last_answer(chain) != before
}

fn in_its_thread() -> Value {
    json!({ "at": room_at(ROOM), "reply_to": 1, "text": "Scout does." })
}

#[test]
fn consecutive_posts_of_one_answer_stay_together_across_ten_minutes() {
    let world = brought(&["post"]);
    let chain = &world.chain;
    mentions(&world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    for (index, call, time, words) in [
        (1, "c1", TEN_MINUTES - 1, "Scout does."),
        (2, "c2", TEN_MINUTES, "So does Robin."),
        (4, "c3", TEN_MINUTES + 1, "Both work here on Fridays."),
    ] {
        chain.at(chain.env(PROGRAM).height, time);
        if index == 4 {
            says(chain, &first, 3, text("One more detail."));
        }
        let own = json!({ "at": room_at(ROOM), "reply_to": 1, "text": words });
        says(chain, &first, index, a_call(call, "post", own));
        runs(chain, call);
        let result = returned(chain, &first, call).unwrap();
        assert_eq!(result["failed"], false, "{result}");
        has(chain, &first, call);
        let id = crate::post_input::message_id(the_thread(&world), call);
        let row = super::refusals::line(chain, id).unwrap();
        assert_eq!((row.thread, row.time), (Some(1), time));
    }
    ends(chain, &first);
}

#[test]
fn a_first_word_sent_from_a_gather_opens_no_way_for_later_parts() {
    let world = brought_to(linked(), &["gather", "post"]);
    let chain = &world.chain;
    mentions(&world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    let checking = json!({ "at": room_at(ROOM), "reply_to": 1, "text": "I’ll check." });
    let calls = json!([{ "tool": "post", "input": checking }]);
    says(
        chain,
        &first,
        1,
        a_call("g", "gather", json!({ "calls": calls })),
    );
    runs(chain, "g");
    runs(chain, "g-gather-0");
    assert_eq!(returned(chain, &first, "g").unwrap()["failed"], false);
    has(chain, &first, "g");
    chain.at(chain.env(PROGRAM).height, 4 * TEN_MINUTES);
    says(chain, &first, 2, a_call("c3", "post", in_its_thread()));
    runs(chain, "c3");
    let result = returned(chain, &first, "c3").unwrap();
    assert_eq!(result["failed"], true, "{result}");
    assert!(
        result.to_string().contains(&link_to_the_thread(chain)),
        "{result}"
    );
    has(chain, &first, "c3");
    ends(chain, &first);
}

#[test]
fn work_after_the_first_word_breaks_the_sequence_even_in_one_whole_turn() {
    let world = brought_to(linked(), &[A_LIST, "post"]);
    let chain = &world.chain;
    mentions(&world, "m1", "who works here?");
    let first = turn(chain);
    begins(chain, &first);
    let checking = json!({ "at": room_at(ROOM), "reply_to": 1, "text": "I’ll check." });
    says(chain, &first, 1, a_call("c1", "post", checking));
    runs(chain, "c1");
    assert_eq!(returned(chain, &first, "c1").unwrap()["failed"], false);
    has(chain, &first, "c1");
    says(chain, &first, 2, a_call("c2", A_LIST, json!({})));
    runs(chain, "c2");
    assert_eq!(returned(chain, &first, "c2").unwrap()["failed"], false);
    has(chain, &first, "c2");
    chain.at(chain.env(PROGRAM).height, 4 * TEN_MINUTES);
    says(chain, &first, 3, a_call("c3", "post", in_its_thread()));
    runs(chain, "c3");
    let result = returned(chain, &first, "c3").unwrap();
    assert_eq!(result["failed"], true, "{result}");
    assert!(
        result.to_string().contains(&link_to_the_thread(chain)),
        "{result}"
    );
    let id = crate::post_input::message_id(the_thread(&world), "c3");
    assert!(super::refusals::line(chain, id).is_none());
    has(chain, &first, "c3");
    ends(chain, &first);
}

#[test]
fn a_turn_whose_own_post_stands_in_its_talk_says_nothing_twice() {
    let world = brought(&[A_LIST, "post"]);
    assert!(!is_posted_beside(&world, 0, in_its_thread()));
}

#[test]
fn a_turn_whose_own_post_was_refused_is_read_all_the_same() {
    let world = brought(&[A_LIST]);
    assert!(is_posted_beside(&world, 0, in_its_thread()));
}

#[test]
fn a_turns_own_post_in_the_stead_of_a_buried_thread_is_its_word_there() {
    let world = brought_to(linked(), &[A_LIST, "post"]);
    let link = link_to_the_thread(&world.chain);
    let above = json!({ "at": room_at(ROOM), "text": format!("Scout does. {link}") });
    assert!(!is_posted_beside(&world, TEN_MINUTES, above));
    let elsewhere = brought_to(linked(), &[A_LIST, "post"]);
    let unlinked = json!({ "at": room_at(ROOM), "text": "Scout does." });
    assert!(is_posted_beside(&elsewhere, TEN_MINUTES, unlinked));
}

fn now(chain: &MockChain, thread: u64) -> Option<crate::TurnNow> {
    let asked = Query::TurnsNow {
        conversations: vec![thread],
    };
    let Reply::TurnsNow(turns) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("TurnsNow answers TurnsNow")
    };
    Some(turns.first()?.read().expect("a turn reads"))
}

/// What identity calls the account a computer gets as halo lists it.
fn gets_an_account(chain: &MockChain, node: &[u8]) -> String {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: halo::PROGRAM.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    chain.kernel(identity::PROGRAM, register).unwrap();
    let gets_one = identity::Op::NodeAccount {
        key: node.to_vec(),
        active: true,
    };
    let by_halo = Origin::Program(halo::PROGRAM.into());
    let given = chain.submit(by_halo, identity::PROGRAM, &gets_one).unwrap();
    let account: Option<u64> = abi::decode(&given).unwrap();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let known = identity_role::known(&ctx, account.expect("it has an account")).unwrap();
    known.expect("identity knows it").called()
}

fn waits_for_an_account(chain: &MockChain, thread: u64) -> bool {
    let conversations = vec![thread];
    let asked = Query::WaitsOnProvider { conversations };
    let Reply::WaitsOnProvider(waits) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("WaitsOnProvider answers WaitsOnProvider")
    };
    !waits.is_empty()
}

#[test]
fn a_turn_its_computer_has_not_taken_is_on_its_way_and_waits_for_no_account() {
    let world = brought(&[]);
    let chain = &world.chain;
    let its_name = gets_an_account(chain, &NODE);
    mentions(&world, "m1", "when is lunch?");
    let first = turn(chain);
    let thread = the_thread(&world);
    let before = now(chain, thread).expect("it is told that it is on its way");
    assert!(before.is_on_its_way.0);
    assert_eq!(before.latest, "reaching its computer");
    assert_eq!(before.computer.0, Some(its_name));
    assert!(!waits_for_an_account(chain, thread));
    begins(chain, &first);
    let begun = now(chain, thread);
    assert!(begun.is_none_or(|turn| !turn.is_on_its_way.0));
}

#[test]
fn what_its_context_holds_is_what_the_agent_says_and_never_what_its_turn_used() {
    let world = brought(&[]);
    let chain = &world.chain;
    let used = Usage {
        input: 248_000,
        output: 1_566,
        ..Usage::default()
    };
    let kept_once_it_said = |context: Option<Filled>| {
        let turn = turn(chain);
        begins(chain, &turn);
        says(chain, &turn, 1, text("At noon."));
        ends_with(chain, &turn, used, context);
        let thread = the_thread(&world);
        posted(chain, thread);
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let window = crate::kept::window(&ctx, thread, acp::PROGRAM, "").unwrap();
        (thread_row(chain, thread).context, window)
    };
    mentions(&world, "m1", "when is lunch?");
    let told = kept_once_it_said(Some(Filled {
        tokens: 12_202,
        window: Some(200_000),
    }));
    assert_eq!(
        told,
        (Context::Measured(12_202), crate::Window::Tokens(200_000))
    );
    in_thread(&world, "m2", 1, "and dinner?");
    let untold = kept_once_it_said(None);
    assert_eq!(untold, (Context::Measured(0), crate::Window::Unasked));
}

#[test]
fn what_its_agent_never_took_is_told_with_the_next_turn_a_post_too() {
    let world = brought(&[A_LIST, "post"]);
    let chain = &world.chain;
    mentions(&world, "m1", "who works here?");
    let first = turn(chain);
    assert_eq!(first.tools(), ["post", A_LIST]);
    let offered = first.asked["tools"].to_string();
    assert!(!offered.contains("ends_turn"), "its own loop ends its turn");
    begins(chain, &first);
    says(chain, &first, 1, a_call("c1", A_LIST, json!({})));
    let room = json!({ "program": chat::PROGRAM, "kind": "room", "id": ROOM });
    let post = json!({ "at": { "resource": room }, "reply_to": 1, "text": "I look." });
    says(chain, &first, 2, a_call("c2", "post", post));
    for call in ["c1", "c2"] {
        runs(chain, call);
        let result = returned(chain, &first, call);
        assert!(result.is_some(), "{call} was handed to the turn");
    }
    ends(chain, &first);
    let second = turn(chain);
    assert!(second.told().contains(LISTED), "{}", second.told());
    assert!(second.told().contains("c2"), "{}", second.told());
}

#[test]
fn a_turn_that_broke_once_begun_keeps_what_it_said_and_is_not_begun_again() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, text("The beds are done."));
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    let slot = halo_queue::placed_on(&ctx, &NODE).unwrap().unwrap();
    let off = halo::Op::Unplace { id: slot.id };
    by_ada(chain, off);
    let lost = acp::Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    chain.submit(signed(ADA), acp::PROGRAM, &lost).unwrap();
    let thread = the_thread(&world);
    let said: Vec<Said> = frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Turn { said, .. } => Some(said),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(said, [Said::Text("The beds are done.".into())]);
}

const GOES_ON: &str = "your turn was broken off in the middle";

#[test]
fn a_turn_that_broke_off_is_asked_on_and_told_no_more_than_that_and_what_came_since() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, a_step("s1"));
    in_thread(&world, "m2", 1, "leave the roses");
    breaks_off(chain, &first, 2);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let calls = crate::state::CALLS.all(&ctx).unwrap();
    assert!(calls.is_empty(), "nothing is posted of it");
    let second = answers(chain, "The beds are done, and the roses stand.");
    assert_eq!(second.talk(), first.talk());
    for told in [GOES_ON, "leave the roses"] {
        assert!(second.told().contains(told), "{}", second.told());
    }
    assert!(!second.told().contains("tidy the garden"), "it heard that");
    let answer = posted(chain, the_thread(&world));
    let words = ::conversations::parse_message("The beds are done, and the roses stand.");
    assert_eq!((answer.thread, answer.blocks), (Some(1), words));
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_turn_that_broke_off_before_its_agent_did_anything_is_told_again_what_it_was_asked() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    breaks_off(chain, &first, 1);
    let second = turn(chain);
    for told in ["tidy the garden", GOES_ON] {
        assert!(second.told().contains(told), "{}", second.told());
    }
}

#[test]
fn a_turn_that_was_asked_on_and_broke_off_again_is_over_and_says_so() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    for _ in 0..2 {
        let again = turn(chain);
        begins(chain, &again);
        says(chain, &again, 1, a_step("s1"));
        breaks_off(chain, &again, 2);
    }
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.blocks, ::conversations::parse_message(CUT_OFF));
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "it is not asked on for ever");
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn a_turn_that_answers_no_message_is_asked_on_as_well() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    ends_with_a_call_under_way(&world);
    let second = turn(chain);
    begins(chain, &second);
    says(chain, &second, 1, a_step("s1"));
    breaks_off(chain, &second, 2);
    let third = answers(chain, "Scout does.");
    assert!(third.told().contains(GOES_ON), "{}", third.told());
    let told = posted(chain, the_thread(&world));
    let words = ::conversations::parse_message("Scout does.");
    assert_eq!((told.thread, told.blocks), (Some(1), words));
}

#[test]
fn a_turn_that_had_answered_before_it_broke_off_goes_on_and_answers_no_second_time() {
    let world = brought(&["post"]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    let own = json!({ "at": room_at(ROOM), "reply_to": 1, "text": "The beds are done." });
    says(chain, &first, 1, a_call("c1", "post", own));
    runs(chain, "c1");
    has(chain, &first, "c1");
    assert!(owed_lines(chain, world.agent).is_empty(), "it answered");
    breaks_off(chain, &first, 2);
    let second = answers(chain, "I told Ada.");
    for told in [GOES_ON, "You had answered by then"] {
        assert!(second.told().contains(told), "{}", second.told());
    }
    assert!(!second.told().contains(NOT_POSTED), "{}", second.told());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let calls = crate::state::CALLS.all(&ctx).unwrap().into_iter();
    let its_texts = calls.filter(|((_, call), _)| crate::light::is_answer(call));
    assert_eq!(its_texts.count(), 0, "it answered once");
    in_thread(&world, "m2", 1, "and the roses?");
    answers(chain, "They stand.");
    let answer = posted(chain, the_thread(&world));
    assert_eq!(answer.blocks, ::conversations::parse_message("They stand."));
}

#[test]
fn a_step_that_ends_behind_the_last_words_of_a_turn_takes_nothing_away_from_them() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let only = turn(chain);
    begins(chain, &only);
    says(chain, &only, 1, text("I look at the beds."));
    says(chain, &only, 2, a_step("s1"));
    says(chain, &only, 3, text("The beds are done."));
    says(chain, &only, 4, a_step_is_over("s1"));
    ends(chain, &only);
    let answer = posted(chain, the_thread(&world));
    let words = ::conversations::parse_message("The beds are done.");
    assert_eq!(answer.blocks, words);
    next_block(chain);
    assert!(turns_open(chain).is_empty(), "it is not asked again");
    assert!(owed_lines(chain, world.agent).is_empty());
}

/// What stands where an answer will, as whoever comes now reads it.
fn written(chain: &MockChain, thread: u64) -> Option<Draft> {
    let held = DraftHeld {
        conversation: thread,
        message: None,
        bytes: 0,
    };
    let asked = Query::Drafts { held: vec![held] };
    let Reply::Drafts(drafts) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Drafts answers Drafts")
    };
    Some(drafts.first()?.read().expect("a draft reads"))
}

/// What becomes of words somebody read as they were written.
fn fate(chain: &MockChain, words: &Draft) -> PostFate {
    let heard = PostHeard {
        message: words.message.clone(),
        feed: None,
    };
    let asked = Query::PostFates { posts: vec![heard] };
    let Reply::PostFates(fates) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("PostFates answers PostFates")
    };
    fates[0].read().expect("a fate reads")
}

/// Ada asked for the garden to be tidied, and read what the agent wrote before its first step.
fn says_it_looks(world: &World) -> (Turn, Draft) {
    let chain = &world.chain;
    mentions(world, "m1", "tidy the garden");
    let turn = turn(chain);
    begins(chain, &turn);
    says(chain, &turn, 1, text("I look at the beds."));
    let note = written(chain, the_thread(world)).expect("it is written");
    assert_eq!(note.text, "I look at the beds.");
    assert!(note.may_give_way.0, "what comes behind it is not known yet");
    next_block(chain);
    (turn, note)
}

fn stands(world: &World, note: &Draft) {
    let chain = &world.chain;
    assert_eq!(written(chain, the_thread(world)).as_ref(), Some(note));
    assert_eq!(fate(chain, note), PostFate::Forms);
}

#[test]
fn what_it_writes_before_a_step_stands_until_its_next_words_do() {
    let world = brought(&[]);
    let chain = &world.chain;
    let (only, note) = says_it_looks(&world);
    says(chain, &only, 2, a_step("s1"));
    stands(&world, &note);
    next_block(chain);
    says(chain, &only, 3, a_step_is_over("s1"));
    stands(&world, &note);
    next_block(chain);
    says(chain, &only, 4, text("The beds are done."));
    let thread = the_thread(&world);
    let last = written(chain, thread).expect("its next words are written");
    assert_eq!(last.text, "The beds are done.");
    assert_eq!(last.place, note.place);
    assert!(last.may_give_way.0);
    assert_ne!(last.message, note.message);
    assert_eq!(fate(chain, &note), PostFate::BrokeOff);
    ends(chain, &only);
    let is_said = written(chain, thread).expect("it is on its way to be posted");
    assert_eq!(is_said.message, last.message);
    assert!(!is_said.may_give_way.0, "its turn ended on it");
    let answer = posted(chain, thread);
    assert_eq!(answer.message_id, last.message);
    assert_eq!(fate(chain, &last), PostFate::Posted);
    assert_eq!(written(chain, thread), None);
}

#[test]
fn a_post_of_its_own_takes_the_place_of_the_words_before_it_where_it_goes_there() {
    let elsewhere = json!({ "at": room_at(ROOM), "text": "Scout does." });
    for (own, becomes) in [
        (in_its_thread(), PostFate::BrokeOff),
        (elsewhere, PostFate::Forms),
    ] {
        let world = brought(&["post"]);
        let chain = &world.chain;
        let (first, note) = says_it_looks(&world);
        says(chain, &first, 2, a_call("c1", "post", own));
        assert_eq!(fate(chain, &note), becomes);
    }
}

#[test]
fn a_persons_message_that_ends_the_turn_leaves_its_words_until_the_next_ones() {
    let world = brought(&[]);
    let chain = &world.chain;
    let (first, note) = says_it_looks(&world);
    says(chain, &first, 2, a_step("s1"));
    in_thread(&world, "m2", 1, "leave the roses");
    says(chain, &first, 3, a_step_is_over("s1"));
    stops(chain, &first, Vec::new());
    let second = turn(chain);
    assert_ne!(second.id, first.id);
    stands(&world, &note);
    begins(chain, &second);
    stands(&world, &note);
    says(chain, &second, 1, text("The roses stand."));
    assert_eq!(fate(chain, &note), PostFate::BrokeOff);
}

#[test]
fn a_turn_that_is_asked_on_leaves_its_words_and_never_shows_that_it_broke_off() {
    for in_a_step in [false, true] {
        let world = brought(&[]);
        let chain = &world.chain;
        let (first, note) = says_it_looks(&world);
        if in_a_step {
            says(chain, &first, 2, a_step("s1"));
        }
        breaks_off(chain, &first, 2 + u64::from(in_a_step));
        let thread = the_thread(&world);
        let left = written(chain, thread).expect("its words stand");
        assert_eq!((&left.text, &left.place), (&note.text, &note.place));
        assert!(left.may_give_way.0);
        let second = turn(chain);
        begins(chain, &second);
        stands(&world, &left);
        says(chain, &second, 1, text("The beds are done."));
        let last = written(chain, thread).expect("its next words are written");
        assert_eq!(last.text, "The beds are done.");
        assert_eq!(fate(chain, &left), PostFate::BrokeOff);
    }
}

#[test]
fn words_a_step_followed_go_once_the_turn_ends_on_no_others() {
    let world = brought(&[]);
    let chain = &world.chain;
    let (only, note) = says_it_looks(&world);
    says(chain, &only, 2, a_step("s1"));
    says(chain, &only, 3, a_step_is_over("s1"));
    ends(chain, &only);
    assert_eq!(fate(chain, &note), PostFate::BrokeOff);
}

#[test]
fn a_turn_a_persons_message_ends_counts_what_it_used_and_the_message_is_answered_next() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, a_step("s1"));
    says(chain, &first, 2, a_step_is_over("s1"));
    assert!(!is_to_stop(chain, &first, true), "nobody wrote");
    in_thread(&world, "m2", 1, "leave the roses");
    assert!(is_to_stop(chain, &first, true));
    says(chain, &first, 3, a_step("s2"));
    says(chain, &first, 4, a_step_is_over("s2"));
    assert_eq!(turns_open(chain), [first.id], "whoever does it ends it");
    stops(chain, &first, Vec::new());
    let thread = the_thread(&world);
    let used = used(chain, thread).expect("the turn stands");
    assert_eq!(
        (used.input, used.output, used.cache_read),
        (61_000, 940, 12_000)
    );
    let why = notices(chain, thread);
    assert!(why[0].starts_with("a person's message came"), "{why:?}");
    let second = turn(chain);
    assert_ne!(second.id, first.id);
    assert!(second.told().contains("leave the roses"));
    assert!(!second.told().contains("tidy the garden"));
}

const NOT_POSTED: &str = "what you wrote was not posted: ";

#[test]
fn it_is_told_that_what_it_wrote_in_a_turn_a_message_ended_was_not_posted() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "tidy the garden");
    let first = turn(chain);
    begins(chain, &first);
    says(chain, &first, 1, a_step("s1"));
    says(chain, &first, 2, a_step_is_over("s1"));
    in_thread(&world, "m2", 1, "leave the roses");
    let last = whole(&first, 3, text("The beds are done."));
    stops(chain, &first, last);
    let second = answers(chain, "The beds are done, and the roses stand.");
    assert_ne!(second.id, first.id);
    assert!(second.told().contains("leave the roses"));
    assert!(second.told().contains(NOT_POSTED), "{}", second.told());
    posted(chain, the_thread(&world));
    assert!(owed_lines(chain, world.agent).is_empty());
}

/// Ada asked for lunch, and for dinner before a word of the first answer was written.
fn asked_twice(world: &World) -> Turn {
    let chain = &world.chain;
    mentions(world, "m1", "when is lunch?");
    let first = turn(chain);
    begins(chain, &first);
    in_thread(world, "m2", 1, "and dinner?");
    assert_eq!(turns_open(chain), [first.id], "it still thinks");
    next_block(chain);
    first
}

fn reads_one_answer(world: &World, first: &Turn) {
    let chain = &world.chain;
    assert_eq!(owed_lines(chain, world.agent).len(), 2);
    let second = answers(chain, "At noon and at six.");
    assert_ne!(second.id, first.id);
    assert!(second.told().contains("and dinner?"));
    assert!(second.told().contains(NOT_POSTED), "{}", second.told());
    let answer = posted(chain, the_thread(world));
    assert_eq!(answer.thread, Some(1));
    let both = ::conversations::parse_message("At noon and at six.");
    assert_eq!(answer.blocks, both);
    assert!(owed_lines(chain, world.agent).is_empty());
}

#[test]
fn whoever_writes_twice_before_a_word_of_the_answer_reads_one_answer() {
    let world = brought(&[]);
    let chain = &world.chain;
    let first = asked_twice(&world);
    assert!(is_to_stop(chain, &first, false), "one text answers both");
    let last = whole(&first, 1, text("At noon."));
    stops(chain, &first, last);
    reads_one_answer(&world, &first);
}

#[test]
fn an_answer_that_comes_whole_behind_a_persons_message_is_held_back() {
    let world = brought(&[]);
    let first = asked_twice(&world);
    let last = whole(&first, 1, text("At noon."));
    ends_saying(&world.chain, &first, last, Usage::default(), None);
    reads_one_answer(&world, &first);
}

#[test]
fn an_answer_somebody_already_reads_is_finished_and_posted_whatever_they_write_behind_it() {
    for took_a_step in [false, true] {
        let world = brought(&[]);
        let chain = &world.chain;
        mentions(&world, "m1", "tidy the garden");
        let first = turn(chain);
        begins(chain, &first);
        let mut place = 1;
        if took_a_step {
            says(chain, &first, 1, a_step("s1"));
            says(chain, &first, 2, a_step_is_over("s1"));
            place = 3;
        }
        says(chain, &first, place, text("The beds are done"));
        next_block(chain);
        in_thread(&world, "m2", 1, "leave the roses");
        says(chain, &first, place + 1, text(", and the lawn."));
        ends(chain, &first);
        let answer = posted(chain, the_thread(&world));
        let finished = ::conversations::parse_message("The beds are done, and the lawn.");
        assert_eq!(answer.blocks, finished);
        next_block(chain);
        let second = answers(chain, "The roses stand.");
        assert!(second.told().contains("leave the roses"));
        assert!(!second.told().contains(NOT_POSTED), "{}", second.told());
        let answer = posted(chain, the_thread(&world));
        let after = ::conversations::parse_message("The roses stand.");
        assert_eq!(answer.blocks, after);
        assert!(owed_lines(chain, world.agent).is_empty());
    }
}

#[test]
fn what_came_of_a_call_is_told_again_after_a_message_ended_the_turn_only_where_its_agent_never_took_it()
 {
    for took_it in [false, true] {
        let world = brought(&[A_LIST]);
        let chain = &world.chain;
        mentions(&world, "m1", "who works here?");
        let first = turn(chain);
        begins(chain, &first);
        says(chain, &first, 1, a_call("c1", A_LIST, json!({})));
        in_thread(&world, "m2", 1, "only the gardeners");
        runs(chain, "c1");
        assert!(returned(chain, &first, "c1").is_some());
        if took_it {
            has(chain, &first, "c1");
        }
        stops(chain, &first, Vec::new());
        let second = turn(chain);
        assert_ne!(second.id, first.id);
        assert!(second.told().contains("only the gardeners"));
        let is_told = second.told().contains(LISTED);
        assert_eq!(is_told, !took_it, "{}", second.told());
    }
}

#[test]
fn a_tool_its_settings_do_not_name_is_refused() {
    let world = brought(&[A_LIST]);
    let chain = &world.chain;
    mentions(&world, "m1", "name what we talk about");
    let first = turn(chain);
    begins(chain, &first);
    let topic = a_call("c1", "thread_topic", json!({ "topic": "lunch" }));
    says(chain, &first, 1, topic);
    next_block(chain);
    let result = returned(chain, &first, "c1").expect("the turn is told");
    assert_eq!(result["failed"], true);
    let why = format!("you have no tool named thread_topic: yours are {A_LIST}");
    assert!(result.to_string().contains(&why), "{result}");
}

fn refused(world: &World, target: &str, op: Vec<u8>) -> Option<String> {
    let chain = &world.chain;
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let sent = crate::whole_turns::refuses(&ctx, world.agent, None, target, &op);
    sent.err().map(|error| error.message)
}

#[test]
fn what_runs_on_a_computer_or_changes_an_agent_is_never_sent_for_it() {
    let world = brought(&[]);
    let runs_builds = "ducktape-industries/compute";
    powers(&world.chain, runs_builds, vec![Capability::Process]);
    let op = |op: &Op| abi::encode(op);
    let run_as = identity::Op::SetOwnership {
        account: world.agent,
        ownership: ::program::Ownership::Anyone,
    };
    let fresh = Op::NewThread { agent: world.agent };
    let never = [
        (runs_builds, vec![0]),
        (acp::PROGRAM, vec![0]),
        (identity::PROGRAM, abi::encode(&run_as)),
        (PROGRAM, op(&fresh)),
    ];
    for (target, op) in never {
        let why = refused(&world, target, op).unwrap_or_else(|| panic!("{target} is reached"));
        assert!(why.contains(target), "{why}");
    }
    let note = Op::NoteToSelf {
        text: "look again".into(),
    };
    assert_eq!(refused(&world, PROGRAM, op(&note)), None);
    assert_eq!(refused(&world, files::PROGRAM, vec![0]), None);
}

#[test]
fn an_agent_whose_turns_are_replies_is_kept_from_nothing() {
    let world = world();
    let fresh = Op::NewThread { agent: world.agent };
    assert_eq!(refused(&world, PROGRAM, abi::encode(&fresh)), None);
}

fn changed(world: &World, to: ModelKept, compact: bool) -> Result<ModelKept, String> {
    let chain = &world.chain;
    let thread = the_thread(world);
    let expected = super::model_change::kept(chain, thread).expect("its model is kept");
    let change = Op::ChangeModel {
        thread,
        expected,
        destination: to,
        compact,
    };
    let sent = chain.submit(signed(ADA), PROGRAM, &change);
    sent.map_err(|error| error.message)?;
    Ok(super::model_change::kept(chain, thread).unwrap())
}

#[test]
fn its_model_changes_at_once_and_only_to_one_that_keeps_the_same_talk() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    answers(chain, "At noon.");
    let thread = the_thread(&world);
    posted(chain, thread);
    let its = super::model_change::kept(chain, thread).expect("its model is kept");
    let another = ModelKept {
        model: "another".into(),
        ..its
    };
    let why = changed(&world, another.clone(), true).unwrap_err();
    assert!(why.contains("nothing of it to summarize"), "{why}");
    assert_eq!(changed(&world, another.clone(), false), Ok(another));
    let elsewhere = super::model_change::settings("claude-next");
    let why = changed(&world, elsewhere, false).unwrap_err();
    assert!(why.contains("renew it"), "{why}");
    assert!(turns_open(chain).is_empty(), "nothing is asked for it");
}

#[test]
fn a_provider_named_as_a_program_that_runs_is_answered_by_that_program() {
    let world = brought(&[]);
    let chain = &world.chain;
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let whose = |provider: &str| crate::model_program::of(&ctx, provider).unwrap();
    assert_eq!(whose(acp::PROGRAM), acp::PROGRAM);
    assert_eq!(whose(PROVIDER), model::PROGRAM);
    let takes_no_turns =
        crate::model_program::answering(&ctx, files::PROGRAM, None, Some(world.agent), None);
    assert_eq!(takes_no_turns.unwrap(), Answering::Never);
}

fn notices(chain: &MockChain, thread: u64) -> Vec<String> {
    let told = frames(chain, thread).into_iter();
    told.filter_map(|body| match body {
        Body::Notice { text } => Some(text),
        _ => None,
    })
    .collect()
}

#[test]
fn an_agent_whose_settings_name_an_adapter_is_run_by_acp() {
    let mut world = world();
    world
        .chain
        .seat::<acp_adapter_claude_code::AcpAdapterClaudeCode>(CLAUDE_CODE);
    ALSO_RUNS.set(&[CLAUDE_CODE]);
    let world = named(world, CLAUDE_CODE, &[]);
    let chain = &world.chain;
    let serving = || super::routes::serving(chain, world.agent).expect("harness runs it");
    let nobodys = serving();
    let why = nobodys.held.expect("no command is approved");
    assert!(why.contains("Ada has approved no command yet"), "{why}");
    assert_eq!((nobodys.ready, nobodys.accounts_of), (0, None));
    assert!(!nobodys.lacks_an_account);
    mentions(&world, "m1", "when is lunch?");
    next_block(chain);
    let thread = the_thread(&world);
    let [why]: [String; 1] = notices(chain, thread).try_into().unwrap();
    assert!(why.contains("so the message waits there"), "{why}");
    assert!(why.contains("Ada has approved no command yet"), "{why}");
    assert!(!waits_for_an_account(chain, thread));
    approves(chain, "/home/ada/bin/claude-agent-acp");
    let its_programs = crate::Serving {
        ready: 1,
        held: None,
        accounts_of: None,
        lacks_an_account: false,
    };
    assert_eq!(serving(), its_programs);
    let turn = turn(chain);
    assert!(!waits_for_an_account(chain, thread));
    assert_eq!(turn.handed_to, CLAUDE_CODE);
    begins(chain, &turn);
    says(chain, &turn, 1, text("at noon"));
    ends(chain, &turn);
    assert_eq!(posted(chain, thread).text, "at noon");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let lane = crate::state::ASKED.get(&ctx, &thread).unwrap().unwrap();
    assert_eq!(lane.provider, CLAUDE_CODE);
}

const IMAGE_VIEW: &str = "image_view";
const RECORDING: &str = "/chat/general/m1/Screen Recording.mov";
const ANOTHER: &str = "/chat/general/m1/Screen Recording 2.mov";
const GATHER: &str = "gather";

/// Scout runs by Ada's Antigravity, whose models are shown films.
fn watching() -> World {
    let mut world = world();
    world
        .chain
        .seat::<acp_adapter_antigravity::AcpAdapterAntigravity>(ANTIGRAVITY);
    ALSO_RUNS.set(&[ANTIGRAVITY]);
    let world = named(world, ANTIGRAVITY, &[IMAGE_VIEW, GATHER]);
    approves(&world.chain, "/home/ada/bin/antigravity");
    world
}

/// A file that begins as a Mac's screen recording does.
fn recording(size: usize) -> Vec<u8> {
    let mut film = b"\0\0\0\x14ftypqt  \0\0\x02\0qt  ".to_vec();
    film.resize(size, 7);
    film
}

fn view_as_offered(turn: &Turn) -> String {
    let mut tools = turn.asked["tools"].as_array().unwrap().iter();
    let view = tools.find(|tool| tool["name"] == IMAGE_VIEW);
    view.unwrap()["description"].as_str().unwrap().to_owned()
}

/// What the turn is shown of the recording it opens.
fn opens(chain: &MockChain, turn: &Turn) -> Vec<Value> {
    begins(chain, turn);
    opens_at(chain, turn, 1, RECORDING)
}

/// What the turn is shown of a file that it opens as the block at this place.
fn opens_at(chain: &MockChain, turn: &Turn, place: u64, path: &str) -> Vec<Value> {
    let call = format!("c{place}");
    let open = a_call(&call, IMAGE_VIEW, json!({ "path": path }));
    says(chain, turn, place, open);
    runs(chain, &call);
    pictures_looked(chain);
    let result = returned(chain, turn, &call).expect("the turn has the result");
    assert_eq!(result["failed"], false, "{result}");
    result["content"].as_array().unwrap().clone()
}

fn is_a_file(shown: &&Value) -> bool {
    shown["media"].is_string()
}

#[test]
fn an_agent_whose_models_are_shown_films_opens_a_recording_whole_and_is_told_it_can() {
    let world = watching();
    let chain = &world.chain;
    let film = recording(files::CHUNK_SIZE as usize + 9);
    put(chain, RECORDING, &film);
    mentions(&world, "m1", "what happens in the recording?");
    let turn = turn(chain);
    let view = view_as_offered(&turn);
    assert!(view.contains("video/quicktime"), "{view}");
    assert!(view.contains("11.0 MB"), "{view}");
    assert!(view.contains("VideoOptions"), "{view}");
    let shown = opens(chain, &turn);
    let files: Vec<&Value> = shown.iter().filter(is_a_file).collect();
    let [film] = files[..] else {
        panic!("one film comes back: {shown:?}");
    };
    assert_eq!(film["media"], "video/quicktime");
    assert_eq!(film["blobs"].as_array().unwrap().len(), 2, "its own chunks");
    let told = shown[1]["text"].as_str().unwrap();
    assert!(told.contains("video/quicktime, 1.1 MB"), "{told}");

    // it ends before it took what came back, which the next turn is told without the film
    says(chain, &turn, 2, text("I look at it later."));
    ends(chain, &turn);
    in_thread(&world, "m2", 1, "and now?");
    let told = self::turn(chain).told();
    assert!(
        told.contains("not shown here; open it with image_view"),
        "{told}"
    );
    assert!(!told.contains("\"blobs\""), "{told}");
}

#[test]
fn a_film_too_large_for_the_agent_is_words_that_say_how_large_one_may_be() {
    let world = watching();
    let chain = &world.chain;
    put(chain, RECORDING, &recording(11 * 1024 * 1024 + 1));
    mentions(&world, "m1", "what happens in the recording?");
    let shown = opens(chain, &turn(chain));
    assert_eq!(shown.iter().filter(is_a_file).count(), 0, "{shown:?}");
    let told = shown[1]["text"].as_str().unwrap();
    assert!(told.contains("is shown one of up to 11.0 MB"), "{told}");
}

#[test]
fn films_one_gather_opens_are_shown_as_far_as_an_answer_takes_them_together() {
    let world = watching();
    let chain = &world.chain;
    for film in [RECORDING, ANOTHER] {
        put(chain, film, &recording(7 * 1024 * 1024));
    }
    mentions(&world, "m1", "what is new in the second recording?");
    let turn = turn(chain);
    begins(chain, &turn);
    let open = |film: &str| json!({ "tool": IMAGE_VIEW, "input": { "path": film } });
    let both = json!({ "calls": [open(RECORDING), open(ANOTHER)] });
    says(chain, &turn, 1, a_call("g", GATHER, both));
    runs(chain, "g");
    next_block(chain);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    pictures_looked(chain);
    let result = returned(chain, &turn, "g").expect("the turn has the result");
    let shown = result["content"].as_array().unwrap();
    assert_eq!(shown.iter().filter(is_a_file).count(), 1, "{result}");
    let told = shown.last().unwrap()["text"].as_str().unwrap();
    assert!(told.contains("may have 11.0 MB together"), "{told}");
    assert!(told.contains("open it in a call of its own"), "{told}");
}

const REPORT: &str = "/shared/qa/report.pdf";
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n";

/// The opened file is words that say what it is.
fn is_told_of(shown: &[Value], file: &str) {
    assert_eq!(shown.iter().filter(is_a_file).count(), 0, "{shown:?}");
    let told = shown[1]["text"].as_str().unwrap();
    assert!(told.contains(&format!("it is {file}, ")), "{told}");
    assert!(told.contains("can't be shown"), "{told}");
}

#[test]
fn an_agent_nobody_knows_to_read_a_file_is_told_so_and_gets_words_for_a_pdf_too() {
    let world = brought(&[IMAGE_VIEW]);
    let chain = &world.chain;
    put(chain, RECORDING, &recording(4096));
    put(chain, REPORT, PDF);
    mentions(&world, "m1", "what does the report say of the recording?");
    let turn = turn(chain);
    let view = view_as_offered(&turn);
    assert!(view.contains("shown images alone"), "{view}");
    assert!(!view.contains("So open"), "{view}");
    is_told_of(&opens(chain, &turn), "video/quicktime");
    is_told_of(&opens_at(chain, &turn, 2, REPORT), model_wire::PDF);
}

/// Scout's settings name `provider`, and Ada approved her Claude Code for it, whose models are shown PDFs and
/// no film. It is asked for one of each.
fn reading_by(provider: &str) -> World {
    let mut world = world();
    world
        .chain
        .seat::<acp_adapter_claude_code::AcpAdapterClaudeCode>(CLAUDE_CODE);
    ALSO_RUNS.set(&[CLAUDE_CODE]);
    let world = named(world, provider, &[IMAGE_VIEW]);
    approves(&world.chain, "/home/ada/bin/claude-agent-acp");
    put(&world.chain, RECORDING, &recording(4096));
    put(&world.chain, REPORT, PDF);
    mentions(&world, "m1", "what does the report say of the recording?");
    world
}

#[test]
fn an_agent_whose_models_are_shown_pdfs_opens_one_whole_and_is_told_of_no_film() {
    for provider in [CLAUDE_CODE, acp::PROGRAM] {
        let world = reading_by(provider);
        let chain = &world.chain;
        let turn = turn(chain);
        let view = view_as_offered(&turn);
        assert!(view.contains("each whole: application/pdf."), "{view}");
        assert!(view.contains("open that with `Read`"), "{view}");
        assert!(!view.contains("film"), "{view}");
        is_told_of(&opens(chain, &turn), "video/quicktime");
        let shown = opens_at(chain, &turn, 2, REPORT);
        let files: Vec<&Value> = shown.iter().filter(is_a_file).collect();
        let [report] = files[..] else {
            panic!("one PDF comes back: {shown:?}");
        };
        assert_eq!(report["media"], model_wire::PDF);
    }
}

/// What the next turn is told where this one ends before it took the files it opened.
fn leaves_untaken(world: &World, files: &[&str], meanwhile: impl FnOnce()) -> String {
    let chain = &world.chain;
    let first = turn(chain);
    begins(chain, &first);
    for (place, file) in (1..).zip(files) {
        opens_at(chain, &first, place, file);
    }
    let last = files.len() as u64 + 1;
    says(chain, &first, last, text("I read it later."));
    ends(chain, &first);
    meanwhile();
    in_thread(world, "m2", 1, "and now?");
    turn(chain).told()
}

#[test]
fn a_pdf_a_conversation_keeps_is_told_as_words_once_its_agent_is_not_known_to_read_one() {
    let world = reading_by(CLAUDE_CODE);
    let told = leaves_untaken(&world, &[REPORT], || ());
    assert!(told.contains("\"blobs\""), "{told}");

    let world = reading_by(CLAUDE_CODE);
    let another_product = || {
        approves(&world.chain, CODER);
        let its = super::model_change::kept(&world.chain, the_thread(&world)).unwrap();
        let named = ModelKept {
            provider: acp::PROGRAM.into(),
            ..its
        };
        assert_eq!(changed(&world, named.clone(), false), Ok(named));
    };
    let told = leaves_untaken(&world, &[REPORT], another_product);
    assert!(!told.contains("\"blobs\""), "{told}");
    assert!(told.contains("can't be shown such a file"), "{told}");
}

#[test]
fn files_told_with_the_next_turn_are_the_newest_that_an_answer_takes_together() {
    let world = reading_by(CLAUDE_CODE);
    let newer = "/shared/qa/newer.pdf";
    let large = [PDF, &[7; 7 * 1024 * 1024]].concat();
    for file in [REPORT, newer] {
        put(&world.chain, file, &large);
    }
    let told = leaves_untaken(&world, &[REPORT, newer], || ());
    assert_eq!(told.matches("\"blobs\"").count(), 1, "{told}");
    let (before, after) = told.split_once("may have 11.0 MB together").unwrap();
    assert!(!before.contains(newer), "the older is words: {before}");
    assert!(after.contains("\"blobs\""), "the newer is shown: {after}");
}

#[test]
fn an_agent_whose_models_hear_opens_a_voice_nobody_writes_down() {
    for (world, hears) in [(watching(), true), (brought(&[IMAGE_VIEW]), false)] {
        let chain = &world.chain;
        let path = "/chat/general/m1/Voice message.ogg";
        let length = (::conversations::SOUND_MS.to_owned(), "2780".to_owned());
        let at = put_with(chain, path, b"OggS\0\x02", [length].into());
        let mut blocks = ::conversations::parse_message(&format!("<@{}>", world.agent));
        blocks.push(attached(path, at, "audio/ogg", 6));
        let post = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(chat::room(ROOM), None),
            message_id: "m1".into(),
            blocks,
            in_timeline: false,
        };
        chain
            .submit(signed(ADA), ::conversations::PROGRAM, &post)
            .unwrap();
        let told = turn(chain).told();
        assert_eq!(
            told.contains("open it with image_view and hear it"),
            hears,
            "{told}"
        );
        assert_eq!(told.contains("you cannot hear"), !hears, "{told}");
    }
}

#[test]
fn a_message_nobody_will_take_is_answered_with_why_and_sent_to_nobody() {
    let world = brought(&[]);
    let chain = &world.chain;
    super::answering(&world, ::program::Ownership::Anyone);
    mentions(&world, "m1", "when is lunch?");
    next_block(chain);
    assert!(turns_open(chain).is_empty());
    let thread = the_thread(&world);
    let [why]: [String; 1] = notices(chain, thread).try_into().unwrap();
    assert!(why.contains("gives no answer now"), "{why}");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let given_up = (world.agent, thread);
    assert!(crate::state::FINAL_ERRORS.has(&ctx, &given_up));
    manager_only(&world);
    mentions(&world, "m2", "and now?");
    begins(chain, &turn(chain));
}

#[test]
fn whoever_waits_for_an_agent_that_comes_to_be_refused_is_told_why_once() {
    let world = named(world(), acp::PROGRAM, &[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    next_block(chain);
    let [id]: [u64; 1] = turns_open(chain).try_into().expect("one turn waits");
    let thread = the_thread(&world);
    assert_eq!(notices(chain, thread).len(), 1);
    super::answering(&world, ::program::Ownership::Anyone);
    by_the_computer(chain, acp::Op::Take { id });
    next_block(chain);
    next_block(chain);
    assert!(turns_open(chain).is_empty());
    let [_, why]: [String; 2] = notices(chain, thread).try_into().unwrap();
    assert!(why.contains("gives no answer now"), "{why}");
    assert!(why.contains("answers anyone"), "{why}");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let given_up = (world.agent, thread);
    assert!(crate::state::FINAL_ERRORS.has(&ctx, &given_up));
}

#[test]
fn a_turn_ended_in_vain_is_asked_anew_of_the_provider_named_meanwhile() {
    let mut world = world();
    world
        .chain
        .seat::<acp_adapter_claude_code::AcpAdapterClaudeCode>(CLAUDE_CODE);
    ALSO_RUNS.set(&[CLAUDE_CODE]);
    let world = brought_to(world, &[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    next_block(chain);
    let [id]: [u64; 1] = turns_open(chain).try_into().expect("one turn waits");
    approves_as(chain, "claude", "/home/ada/bin/claude-agent-acp");
    let its = super::model_change::kept(chain, the_thread(&world)).expect("its model is kept");
    let named = ModelKept {
        provider: CLAUDE_CODE.into(),
        ..its
    };
    assert_eq!(changed(&world, named.clone(), false), Ok(named));
    by_the_computer(chain, acp::Op::Take { id });
    next_block(chain);
    assert_eq!(answers(chain, "At noon.").handed_to, CLAUDE_CODE);
}

#[test]
fn a_refused_conversation_uses_the_adapter_now_named_unless_the_choice_was_by_hand() {
    let mut world = world();
    world
        .chain
        .seat::<acp_adapter_claude_code::AcpAdapterClaudeCode>(CLAUDE_CODE);
    ALSO_RUNS.set(&[CLAUDE_CODE]);
    let world = brought_to(world, &[]);
    let chain = &world.chain;
    approves_as(chain, "claude", "/home/ada/bin/claude-agent-acp");
    mentions(&world, "m1", "when is lunch?");
    next_block(chain);
    let thread = the_thread(&world);
    let held = || {
        super::routes::served(chain, ServingOf::Conversation(thread))
            .unwrap()
            .held
    };
    assert!(held().unwrap().contains("more than one coding agent"));
    commit(chain, ADA, CONFIG, &settings(CLAUDE_CODE, &[]));
    assert_eq!(held(), None);
    mentions(&world, "m2", "what about now?");
    assert_eq!(answers(chain, "At noon.").handed_to, CLAUDE_CODE);
    posted(chain, thread);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(!crate::state::FINAL_ERRORS.has(&ctx, &(world.agent, thread)));
    let explicit = super::model_change::kept(chain, thread).unwrap();
    assert_eq!(explicit.provider, CLAUDE_CODE);
    assert_eq!(changed(&world, explicit.clone(), false), Ok(explicit));
    commit(chain, ADA, CONFIG, &settings(acp::PROGRAM, &[]));
    mentions(&world, "m3", "and dinner?");
    assert_eq!(answers(chain, "At six.").handed_to, CLAUDE_CODE);
}

#[test]
fn a_thread_goes_on_where_a_second_coding_agent_keeps_new_ones_from_beginning() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let lunch = answers(chain, "At noon.");
    let first = the_thread(&world);
    posted(chain, first);
    approves_as(chain, "digger", "/home/ada/.local/bin/digger");
    let held = |of: ServingOf| super::routes::served(chain, of).map(|serving| serving.held);
    assert_eq!(held(ServingOf::Conversation(first)), Some(None));
    let anew = held(ServingOf::Agent(world.agent)).flatten();
    let anew = anew.expect("nobody takes a new one");
    assert!(anew.contains("more than one coding agent"), "{anew}");
    in_thread(&world, "m2", 1, "and dinner?");
    answers(chain, "At six.");
    assert!(notices(chain, first).is_empty());
    posted(chain, first);
    mentions(&world, "m3", "where is Bo?");
    assert_eq!(answers(chain, "In the garden.").talk(), lunch.talk());
    posted(chain, first);
    let new =
        super::conversations::renewed(chain, ADA, &Op::NewThread { agent: world.agent }).unwrap();
    mentions(&world, "m4", "and now?");
    next_block(chain);
    assert!(turns_open(chain).is_empty());
    let [why]: [String; 1] = notices(chain, new).try_into().unwrap();
    assert!(why.contains("more than one coding agent"), "{why}");
    assert_eq!(held(ServingOf::Conversation(new)), Some(Some(anew)));
    assert_eq!(held(ServingOf::Conversation(first)), None, "it is over");
}

#[test]
fn closing_a_conversation_withdraws_its_turn_where_it_was_asked() {
    let world = brought(&[]);
    let chain = &world.chain;
    mentions(&world, "m1", "when is lunch?");
    let turn = turn(chain);
    let close = Op::Close {
        thread: the_thread(&world),
    };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let ctx = chain.host(acp::PROGRAM).query(chain.env(acp::PROGRAM));
    assert!(halo_queue::call_of(&ctx, turn.id).unwrap().is_none());
}

fn at_the_ark() -> Place {
    Place::Resource {
        resource: ::conversations::Resource::new(YARD, "ship", "ark"),
        root: None,
    }
}

/// Scout is at a turn in the conversation bound to a ship of the yard, the ark.
fn builds_the_ark() -> (World, u64, Turn) {
    let its_code = vec![(acp::PROGRAM, packed::<acp::Acp>())];
    let world = discussed_yard_on(brought(&["network_call", GATHER]), its_code);
    let thread = bind(&world, ADA, at_the_ark()).unwrap();
    let ask = ::conversations::Op::Post {
        at: at_the_ark().address(),
        message_id: "m1".into(),
        blocks: ::conversations::parse_message(&world.asks("build it")),
        in_timeline: false,
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &ask)
        .unwrap();
    let turn = turn(chain);
    begins(chain, &turn);
    (world, thread, turn)
}

/// A call of that turn ends the work on the ark, which closes the conversation.
fn finishes_the_ark(world: &World, thread: u64, turn: &Turn) {
    let chain = &world.chain;
    says(chain, turn, 1, a_call("c1", "network_call", finish("ark")));
    runs(chain, "c1");
    assert!(thread_row(chain, thread).closed);
    assert!(goes_on(chain, turn));
}

fn goes_on(chain: &MockChain, turn: &Turn) -> bool {
    turns_open(chain).contains(&turn.id)
}

#[test]
fn a_turn_that_ends_its_own_work_goes_on_to_its_end_and_what_it_used_is_kept() {
    let of_a_gather = json!({ "calls": [{ "tool": "network_call", "input": finish("ark") }] });
    for (tool, input) in [("network_call", finish("ark")), (GATHER, of_a_gather)] {
        let (world, thread, turn) = builds_the_ark();
        let chain = &world.chain;
        says(chain, &turn, 1, a_call("c1", tool, input));
        assert!(!may_end(chain, &turn), "{tool}: its call runs");
        runs(chain, "c1");
        assert!(thread_row(chain, thread).closed, "{tool}");
        let came = returned(chain, &turn, "c1").expect("its agent hears what came of the call");
        assert_eq!(came["failed"], false, "{tool}: {came}");
        assert!(may_end(chain, &turn), "{tool}: nothing it brings is heard");
        says(chain, &turn, 2, text("The ark is built."));
        let used = Usage {
            input: 248_000,
            output: 1_566,
            ..Usage::default()
        };
        ends_with(chain, &turn, used, None);
        let kept = self::used(chain, thread).expect("the turn stands");
        let kept = (kept.input, kept.output);
        assert_eq!(kept, (used.input, used.output), "{tool}");
        assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    }
}

#[test]
fn work_somebody_else_ends_stops_a_turn_whatever_call_of_it_is_still_out() {
    let (world, thread, turn) = builds_the_ark();
    let chain = &world.chain;
    let long = json!({ "program": YARD, "op": { "lay_owed": { "ship": "dove" } } });
    says(chain, &turn, 1, a_call("c1", "network_call", long));
    runs(chain, "c1");
    assert!(returned(chain, &turn, "c1").is_none(), "its answer is out");
    shut(&world, "ark");
    assert!(thread_row(chain, thread).closed);
    assert!(!goes_on(chain, &turn));
}

#[test]
fn closing_a_closed_conversation_stops_the_turn_that_goes_on_in_it() {
    let (world, thread, turn) = builds_the_ark();
    let chain = &world.chain;
    finishes_the_ark(&world, thread, &turn);
    let close = Op::Close { thread };
    let strangers = chain.submit(signed(BO), PROGRAM, &close).unwrap_err();
    assert_eq!(strangers.code, ::program::code::UNAUTHORIZED);
    assert!(goes_on(chain, &turn));
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert!(!goes_on(chain, &turn));
    let changes_nothing = chain.submit(signed(BO), PROGRAM, &close);
    assert!(changes_nothing.is_ok(), "{changes_nothing:?}");
}

#[test]
fn a_talk_that_goes_on_in_another_conversation_ends_the_turn_the_closed_one_is_at() {
    let (world, thread, turn) = builds_the_ark();
    let chain = &world.chain;
    finishes_the_ark(&world, thread, &turn);
    let heir = bind(&world, ADA, at_the_ark()).unwrap();
    assert_ne!(heir, thread);
    assert!(!goes_on(chain, &turn), "one session is never open twice");
}
