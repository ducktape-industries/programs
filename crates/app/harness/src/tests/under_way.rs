//! Work an op starts that goes on after its answer: a yard lays down ships, and how each ends comes
//! to the conversation that sent the op, whatever became of it meanwhile, as one message.
use ::program::schema::{SECTION, interface};
use ::program::{ExecCtx, Program, QueryCtx, Ticket, invalid};
use awaits_role::{Ending, Ends as _, Resolve as _, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::sizes::Size;
use store::standings::{On, Stage, Standing, Tone};

use super::places::{channel, opened_at, renewed};
use super::schedule::{answered, turn};
use super::*;
use crate::UnderWay;
use crate::schema::tests::{module, tooled};

pub(super) const YARD: &str = "acme/yard";
const OWED: store::Map<String, Ticket> = store::Map::new("owed/");
const SHUT: store::Set<String> = store::Set::new("shut/");
const MEASURED: store::Map<String, Size> = store::Map::new("measured/");

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum YardOp {
    Lay { ship: String },
    LayOwed { ship: String },
    Answer { ship: String },
    Launch { ship: String },
    Scrap { ship: String },
    Refuse,
    Discuss,
    Shut { ship: String },
    Send { port: String, op: Vec<u8> },
    Bring { ship: String, answer: Vec<u8> },
    SendOwed { port: String, op: Vec<u8> },
    TurnDown { ship: String },
    Finish { ship: String },
    Measure { ship: String, size: Size },
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum YardQuery {
    LinkStandings(store::standings::LinkStandings),
    Discussable { kind: String, id: String },
    LinkSizes(store::sizes::LinkSizes),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum YardReply {
    LinkStandings(store::standings::Standings),
    Discussable(Option<::conversations::Access>),
    LinkSizes(store::sizes::Sizes),
}

pub(super) struct Yard;

impl Program for Yard {
    const NAME: &'static str = YARD;
    const ENDS: &'static str =
        "Lay later\nLayOwed later\nLaunch at_once\nSend later\nSendOwed later\n";
    type Op = YardOp;
    type Query = YardQuery;
    type Reply = YardReply;
    const TABLES: &'static [::program::schema::Table] =
        &[OWED.table(), SHUT.table(), MEASURED.table()];
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Yard: resource_trait));

    fn execute(ctx: &ExecCtx, op: YardOp) -> Result<(), Error> {
        let building = |ship: &String| Ending::later(ship, ducklink::path(YARD, &["ship", ship]));
        match op {
            YardOp::Lay { ship } | YardOp::Send { port: ship, .. } => ctx.ending(building(&ship)),
            YardOp::Bring { ship, answer } => ctx.end(
                &ship,
                WorkEnd::done("the yard over there did it").with(answer),
            ),
            YardOp::LayOwed { ship } | YardOp::SendOwed { port: ship, .. } => {
                let ticket = ctx.defer()?;
                OWED.put(ctx, &ship, &ticket);
                ctx.ending(building(&ship))
            }
            YardOp::Answer { ship } => {
                let ticket = OWED.get(ctx, &ship)?.unwrap();
                ctx.resolve(ticket, Ok(Vec::new())).map(drop)
            }
            YardOp::TurnDown { ship } => {
                let ticket = OWED.get(ctx, &ship)?.unwrap();
                let refused = invalid("the yard over there is shut");
                ctx.resolve(ticket, Err(refused)).map(drop)
            }
            YardOp::Launch { ship } => {
                let launched = WorkEnd::done(format!("{ship} is launched"));
                ctx.end(
                    &ship,
                    launched.at(format!("duck://example-0a1b2c3d/{YARD}/{ship}")),
                )
            }
            YardOp::Scrap { ship } => ctx.end(&ship, WorkEnd::failed(format!("{ship} sank"))),
            YardOp::Refuse => Err(invalid("the yard is shut")),
            YardOp::Discuss => {
                let hooks = ::conversations::Hooks {
                    discussable: ::conversations::Tags { query: 1, reply: 1 },
                    may_post: None,
                    told: None,
                    link: None,
                    hand: None,
                    label: None,
                };
                let register = ::conversations::Op::Register { hooks };
                ctx.emit(::conversations::PROGRAM, &register, ::program::Reply::None);
                Ok(())
            }
            YardOp::Shut { ship } => {
                SHUT.insert(ctx, &ship);
                Ok(())
            }
            YardOp::Finish { ship } => {
                SHUT.insert(ctx, &ship);
                let seat = ::conversations::PROGRAM;
                ctx.emit(seat, &access_changed(&ship), ::program::Reply::None);
                Ok(())
            }
            YardOp::Measure { ship, size } => {
                MEASURED.put(ctx, &ship, &size);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, query: YardQuery) -> Result<YardReply, Error> {
        let ask = match query {
            YardQuery::LinkStandings(ask) => ask,
            YardQuery::Discussable { .. } => {
                let open = ::conversations::Access::OPEN;
                return Ok(YardReply::Discussable(Some(open)));
            }
            YardQuery::LinkSizes(ask) => {
                let sizes = store::sizes::answer(ctx, ask, |path| match path.first() {
                    Some(ship) => MEASURED.get(ctx, ship),
                    None => Ok(None),
                });
                return sizes.map(YardReply::LinkSizes);
            }
        };
        let page = store::standings::answer(ctx, ask, |path| {
            if path.first().is_some_and(|ship| SHUT.has(ctx, ship)) {
                let (word, tone) = ("launched".to_owned(), Tone::Good);
                let stage = Stage::Over { word, tone };
                return Ok(Some(Standing { stage, since: 1 }));
            }
            let on = match path.first().map(String::as_str) {
                Some("waits-on-a-link") => On::Link("duck://example-0a1b2c3d/dock".into()),
                Some("waits-on-one") => On::Account(7),
                _ => return Ok(None),
            };
            let stage = Stage::Waiting { on };
            Ok(Some(Standing { stage, since: 1 }))
        })?;
        Ok(YardReply::LinkStandings(page))
    }
}

impl resource_trait::Resources for Yard {
    fn access(
        ctx: &QueryCtx,
        _kind: &str,
        id: &str,
    ) -> Result<Option<resource_trait::Access>, Error> {
        let posting = match SHUT.has(ctx, &id.to_owned()) {
            true => resource_trait::Posting::Closed,
            false => resource_trait::Posting::Anyone,
        };
        Ok(Some(resource_trait::Access {
            posting,
            ..resource_trait::Access::OPEN
        }))
    }

    fn describe(
        _: &QueryCtx,
        what: resource_trait::What,
    ) -> Result<Option<resource_trait::Described>, Error> {
        let resource_trait::What::Object { kind, id, .. } = what else {
            return Ok(None);
        };
        let at = messaging_trait::Resource::new(YARD, &kind, &id);
        Ok(Some(resource_trait::Described {
            at: messaging_trait::Address::of(at),
            seq: None,
            label: Some(resource_trait::Label {
                title: id.clone(),
                path: vec![id],
            }),
        }))
    }
}

fn access_changed(ship: &str) -> ::program::within::Sealed {
    let changed = messaging_trait::Op::Changed {
        resource: messaging_trait::Resource::new(YARD, "ship", ship),
        news: messaging_trait::News::Access,
    };
    ::program::within::Sealed::of::<messaging_trait::Op>(&changed)
}

/// A ship is over, as its yard says and as whoever keeps the conversations hears of its place.
pub(super) fn shut(world: &World, ship: &str) {
    let chain = &world.chain;
    let op = YardOp::Shut { ship: ship.into() };
    chain.submit(signed(ADA), YARD, &op).unwrap();
    let its_own = ::program::Origin::Program(YARD.into());
    let seat = ::conversations::PROGRAM;
    chain.submit(its_own, seat, &access_changed(ship)).unwrap();
}

pub(super) fn measured(world: &World, ship: &str, size: Size) {
    let ship = ship.to_owned();
    let op = YardOp::Measure { ship, size };
    world.chain.submit(signed(ADA), YARD, &op).unwrap();
}

/// What an agent sends to end the work on a ship itself: all `shut` does, within that one op.
pub(super) fn finish(ship: &str) -> Value {
    json!({ "program": YARD, "op": { "finish": { "ship": ship } } })
}

pub(super) fn yard_code() -> Vec<u8> {
    let schema = borsh::to_vec(&interface::<Yard>()).unwrap();
    let ends = <Yard as Program>::ENDS.as_bytes();
    module(&[(SECTION, &schema), (::program::ends::SECTION, ends)])
}

pub(super) fn yard() -> World {
    let mut world = super::schedule::schemed_beside(vec![(YARD, yard_code())]);
    world.chain.seat::<Yard>(YARD);
    world
}

pub(super) fn discussed_yard() -> World {
    discussed(yard())
}

/// A yard on a network that runs already, with the code of what else its test asks there.
pub(super) fn discussed_yard_on(
    mut world: World,
    mut others: Vec<(&'static str, Vec<u8>)>,
) -> World {
    others.push((YARD, yard_code()));
    super::schedule::codes_listed(&mut world, PROGRAM, tooled::<files::Files>(), others);
    world.chain.seat::<Yard>(YARD);
    discussed(world)
}

fn discussed(world: World) -> World {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: YARD.into(),
    };
    let chain = &world.chain;
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    chain.submit(signed(ADA), YARD, &YardOp::Discuss).unwrap();
    world
}

pub(super) fn lay(ship: &str) -> Value {
    json!({ "program": YARD, "op": { "lay": { "ship": ship } } })
}

pub(super) fn launch(world: &World, ship: &str) {
    let op = YardOp::Launch { ship: ship.into() };
    world.chain.submit(signed(ADA), YARD, &op).unwrap();
}

pub(super) fn rests(world: &World, at: u64) {
    world.chain.at(at, 0);
    let words = json!([{ "type": "text", "text": "Seen." }]);
    model_says(&world.chain, words, "end_turn");
    assert!(called(&world.chain).is_empty(), "nothing asks the model");
}

fn ends(chain: &MockChain, thread: u64) -> Vec<String> {
    frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .map(|body| body.text())
        .filter(|text| text.starts_with("harness work-ended "))
        .collect()
}

fn under_way(chain: &MockChain, thread: u64) -> Vec<UnderWay> {
    let page = PageRequest::every();
    let asked = Query::UnderWay { thread, page };
    let Reply::UnderWay(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers the work under way")
    };
    page.items
}

pub(super) fn stands(chain: &MockChain, thread: u64) -> crate::BoundConversation {
    let asked = Query::StandingOf {
        conversations: vec![thread],
        page: PageRequest::every(),
    };
    let Reply::BoundHere(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers how a conversation stands")
    };
    let [row] = page.items.try_into().unwrap();
    row
}

fn of_the_agent(world: &World) -> (u64, Option<Ticket>) {
    let agent = world.agent;
    let Reply::UnderWayOf(of) = world
        .chain
        .query(PROGRAM, &Query::UnderWayOf { agent })
        .unwrap()
    else {
        panic!("harness answers what an agent's calls started")
    };
    (of.count, of.newest.map(|row| row.ticket))
}

#[test]
fn an_end_comes_once_to_the_conversation_that_sent_the_op_and_wakes_it() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build the Ark", Some(WINDOW));
    turn(&world, 3, &[("y1", "network_call", lay("Ark"))]);
    let said = answered(chain, thread, "y1");
    assert_eq!(said["ok"], json!(true));
    let goes_on = said["under_way"].as_str().unwrap();
    assert!(goes_on.contains("@acme/yard/ship/Ark"), "{goes_on}");
    let [row] = under_way(chain, thread).try_into().unwrap();
    assert_eq!(row.program, YARD);
    let about = row.about.as_deref().unwrap();
    assert!(about.ends_with("@acme/yard/ship/Ark"), "{about}");
    let waits = harness_contract::WaitFor::Work {
        program: YARD.into(),
        about: row.about.clone(),
    };
    assert_eq!(stands(chain, thread).waiting, Some(waits));
    assert_eq!(of_the_agent(&world), (1, Some(row.ticket)));
    let wakes = super::wakes::wakes_of(chain, thread);
    let by_the_yard =
        |wake: &Wake| matches!(wake, Wake::UnderWay { ticket, .. } if *ticket == row.ticket);
    assert!(wakes.iter().any(by_the_yard), "{wakes:?}");

    rests(&world, 5);
    launch(&world, "Ark");
    chain.at(6, 0);
    chain.at(7, 0);
    let [end] = ends(chain, thread).try_into().unwrap();
    let head = end.lines().next().unwrap();
    for said in [
        "program=acme/yard",
        "tool=network_call",
        "call=y1",
        "@acme/yard/ship/Ark",
        "done",
    ] {
        assert!(head.contains(said), "{said}: {head}");
    }
    assert!(end.contains("Ark is launched"), "{end}");
    assert!(
        end.contains("duck://example-0a1b2c3d/acme/yard/Ark"),
        "{end}"
    );
    assert_eq!(called(chain).len(), 1, "the end wakes it");
    assert!(under_way(chain, thread).is_empty());
    assert_eq!(stands(chain, thread).waiting, None);
    assert_eq!(of_the_agent(&world), (0, None));

    rests(&world, 8);
    launch(&world, "Ark");
    chain.at(9, 0);
    chain.at(10, 0);
    assert_eq!(ends(chain, thread).len(), 1, "an end is told once");
}

#[test]
fn a_turn_that_ends_with_an_op_rests_until_the_work_the_op_started_ends() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build the Ark", Some(WINDOW));
    let mut last = lay("Ark");
    last["ends_turn"] = json!(true);
    turn(&world, 3, &[("y1", "network_call", last)]);
    chain.at(5, 0);
    assert!(answered(chain, thread, "y1")["under_way"].is_string());
    assert!(called(chain).is_empty(), "nothing asks the model");
    launch(&world, "Ark");
    chain.at(6, 0);
    chain.at(7, 0);
    assert_eq!(ends(chain, thread).len(), 1);
    assert_eq!(called(chain).len(), 1, "the end wakes it");
}

#[test]
fn an_op_carried_to_another_program_ends_with_that_programs_own_answer() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "open a room over there", Some(WINDOW));
    turn(&world, 3, &[("y1", "network_call", carrying("send"))]);
    assert!(answered(chain, thread, "y1")["under_way"].is_string());
    rests(&world, 5);
    brings_the_room(&world, thread, 6);
}

#[test]
fn an_op_answered_after_harness_changed_its_code_ends_with_what_it_carried_answered() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "open a room over there", Some(WINDOW));
    turn(&world, 3, &[("y1", "network_call", carrying("send_owed"))]);
    chain.at(5, 0);
    chain.cancel_parked(PROGRAM);
    let resume = Op::Resume { thread };
    chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    let ship = chat::PROGRAM.to_owned();
    chain
        .submit(signed(ADA), YARD, &YardOp::Answer { ship })
        .unwrap();
    chain.at(7, 0);
    chain.at(8, 0);
    assert!(answered(chain, thread, "y1")["under_way"].is_string());
    brings_the_room(&world, thread, 9);
}

#[test]
fn an_op_that_carries_another_and_is_refused_leaves_nothing_waiting() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "open a room over there", Some(WINDOW));
    turn(&world, 3, &[("y1", "network_call", carrying("send_owed"))]);
    assert_eq!(carried_out(chain), 1);
    let ship = chat::PROGRAM.to_owned();
    chain
        .submit(signed(ADA), YARD, &YardOp::TurnDown { ship })
        .unwrap();
    chain.at(5, 0);
    chain.at(6, 0);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    assert_eq!(carried_out(chain), 0);
}

fn carried_out(chain: &MockChain) -> usize {
    let state = chain.host(PROGRAM).borrow();
    let runs = |key: &&Vec<u8>| key.starts_with(b"under-way-runs/");
    state.state.keys().filter(runs).count()
}

fn carrying(op: &str) -> Value {
    let room = json!({ "create_dm_channel": { "counterpart": 7, "name": "" } });
    let carries = json!({ op: { "port": chat::PROGRAM, "op": room } });
    json!({ "program": YARD, "op": carries })
}

fn brings_the_room(world: &World, thread: u64, at: u64) {
    let chain = &world.chain;
    let opened = chat::OpenedRoom {
        channel_id: "dm-2-7".into(),
        seated: Vec::new(),
    };
    let brings = YardOp::Bring {
        ship: chat::PROGRAM.into(),
        answer: abi::encode(&opened),
    };
    chain.submit(signed(ADA), YARD, &brings).unwrap();
    chain.at(at, 0);
    chain.at(at + 1, 0);
    let [end] = ends(chain, thread).try_into().unwrap();
    let (said, answer) = end.rsplit_once('\n').unwrap();
    assert!(said.contains("the yard over there did it"), "{end}");
    let answer: Value = serde_json::from_str(answer).unwrap();
    assert_eq!(answer["returned"]["channel_id"], "dm-2-7", "{end}");
}

#[test]
fn a_refused_op_starts_nothing_and_a_failed_end_says_why() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build", Some(WINDOW));
    let refuse = json!({ "program": YARD, "op": "refuse" });
    turn(&world, 3, &[("y1", "network_call", refuse)]);
    assert!(result_of(chain, thread, "y1").1);
    assert!(under_way(chain, thread).is_empty());
    turn(&world, 5, &[("y2", "network_call", lay("Raft"))]);
    assert_eq!(under_way(chain, thread).len(), 1);
    rests(&world, 7);
    let sinks = YardOp::Scrap {
        ship: "Raft".into(),
    };
    chain.submit(signed(ADA), YARD, &sinks).unwrap();
    chain.at(8, 0);
    chain.at(9, 0);
    let [end] = ends(chain, thread).try_into().unwrap();
    assert!(end.lines().next().unwrap().contains("failed"), "{end}");
    assert!(end.contains("Raft sank"), "{end}");
}

fn commanded(world: &World, thread: u64, ship: &str) -> String {
    let carried = workspace_trait::Carried {
        call: 9,
        agent: world.agent,
        program: YARD.into(),
        request: workspace_trait::CarriedRequest::Op(lay(ship)["op"].to_string()),
        ask: ship.into(),
    };
    let said = sent_by_a_command(&world.chain, thread, "b1", carried);
    let workspace_trait::CarriedAnswer::Answered(said) = said else {
        panic!("the op of the command is refused")
    };
    said
}

#[test]
fn an_end_that_comes_while_its_command_runs_asks_the_model_nothing_until_the_command_is_over() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build", Some(WINDOW));
    rests(&world, 3);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let command = crate::state::Watching {
        thread,
        agent: world.agent,
        call: "b1".into(),
        tool: "bash".into(),
        about: "a command".into(),
        request: crate::state::Streamed::Tool(crate::state::ToolAsked {
            tool: "bash".into(),
            input: br#"{"command": "ducktape call"}"#.to_vec(),
            labels: Vec::new(),
            node: None,
        }),
    };
    crate::state::WATCHES.put(&ctx, &4, &command);
    let stream = crate::threads::Streaming {
        watch: 4,
        call: "b1".into(),
        does: None,
        made: 3,
    };
    crate::threads::listen(&ctx, thread, stream);
    commanded(&world, thread, "Ark");
    commanded(&world, thread, "Elk");

    launch(&world, "Ark");
    chain.at(4, 0);
    chain.at(5, 0);
    assert_eq!(ends(chain, thread).len(), 1);
    assert!(called(chain).is_empty(), "its command still runs");

    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    crate::state::WATCHES.remove(&ctx, &4);
    crate::resume::unlistened(&ctx, thread, 4).unwrap();
    launch(&world, "Elk");
    chain.at(6, 0);
    chain.at(7, 0);
    assert_eq!(ends(chain, thread).len(), 2);
    assert_eq!(called(chain).len(), 1, "one ask reads both ends");
}

#[test]
fn the_op_of_a_command_answers_the_command_and_its_end_comes_to_the_conversation() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build", Some(WINDOW));
    rests(&world, 3);
    let said = commanded(&world, thread, "Ark");
    assert!(!said.contains("goes on"), "a script reads it: {said}");
    assert_eq!(under_way(chain, thread).len(), 1);
    assert!(called(chain).is_empty(), "the command hears the answer");

    launch(&world, "Ark");
    chain.at(4, 0);
    chain.at(5, 0);
    let [end] = ends(chain, thread).try_into().unwrap();
    assert!(end.contains("Ark is launched"), "{end}");
    assert_eq!(called(chain).len(), 1, "the end wakes it");
}

#[test]
fn an_end_follows_its_conversation_to_the_one_that_took_its_place() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build", Some(WINDOW));
    turn(&world, 3, &[("y1", "network_call", lay("Ark"))]);
    rests(&world, 5);
    let heir = renewed(&world);
    assert_eq!(under_way(chain, heir).len(), 1);
    assert!(under_way(chain, thread).is_empty());
    launch(&world, "Ark");
    chain.at(6, 0);
    chain.at(7, 0);
    assert_eq!(ends(chain, heir).len(), 1);
    assert!(ends(chain, thread).is_empty());
}

#[test]
fn an_end_whose_conversation_closed_with_none_in_its_place_reaches_the_main_one() {
    let world = yard();
    let chain = &world.chain;
    let main = world.opened("m1", "hello", Some(WINDOW));
    rests(&world, 3);
    channel(&world, "ops");
    let ops = opened_at(&world, "ops");
    let ask = format!("<@{}> build", world.agent);
    world.post(ADA, "ops", "o1", &ask);
    turn(&world, 4, &[("y1", "network_call", lay("Ark"))]);
    rests(&world, 6);
    assert_eq!(under_way(chain, ops).len(), 1);
    let close = Op::Close { thread: ops };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    launch(&world, "Ark");
    chain.at(7, 0);
    chain.at(8, 0);
    assert_eq!(ends(chain, main).len(), 1);
    assert!(ends(chain, ops).is_empty());
}

#[test]
fn an_answer_that_comes_after_harness_changed_its_code_is_the_calls_and_its_end_follows() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build", Some(WINDOW));
    let owed = json!({ "program": YARD, "op": { "lay_owed": { "ship": "Ark" } } });
    turn(&world, 3, &[("y1", "network_call", owed)]);
    assert_eq!(thread_row(chain, thread).open_calls, 1);
    chain.at(5, 0);
    chain.cancel_parked(PROGRAM);
    let resume = Op::Resume { thread };
    chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    chain.at(6, 0);
    assert_eq!(
        thread_row(chain, thread).open_calls,
        1,
        "its answer still comes"
    );
    let answer = YardOp::Answer { ship: "Ark".into() };
    chain.submit(signed(ADA), YARD, &answer).unwrap();
    chain.at(7, 0);
    chain.at(8, 0);
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    let said = answered(chain, thread, "y1");
    assert!(
        said["under_way"]
            .as_str()
            .unwrap()
            .contains("@acme/yard/ship/Ark")
    );
    assert_eq!(under_way(chain, thread).len(), 1);
    launch(&world, "Ark");
    chain.at(9, 0);
    chain.at(10, 0);
    assert_eq!(ends(chain, thread).len(), 1);
}

#[test]
fn a_booked_op_tells_its_end_after_it_ran() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "build later", Some(WINDOW));
    let mut book = lay("Ark");
    book["height"] = json!(10);
    turn(&world, 3, &[("b1", "schedule_run", book)]);
    let entry = answered(chain, thread, "b1")["entry"].as_u64().unwrap();
    rests(&world, 5);
    chain.at(10, 0);
    chain.at(11, 0);
    assert_eq!(under_way(chain, thread).len(), 1);
    rests(&world, 12);
    launch(&world, "Ark");
    chain.at(13, 0);
    chain.at(14, 0);
    let [end] = ends(chain, thread).try_into().unwrap();
    let run = format!("run={entry}");
    assert!(end.lines().next().unwrap().contains(&run), "{end}");
}

#[test]
fn network_schema_says_when_an_ops_work_is_over() {
    let world = yard();
    let chain = &world.chain;
    let thread = world.opened("m1", "how does the yard work", Some(WINDOW));
    let of_op = |op: &str| json!({ "program": YARD, "op": op });
    let calls = [
        ("s1", "network_schema", json!({ "program": YARD })),
        ("s2", "network_schema", of_op("lay")),
        ("s3", "network_schema", of_op("launch")),
        ("s4", "network_schema", of_op("refuse")),
    ];
    turn(&world, 3, &calls);
    let index = answered(chain, thread, "s1");
    assert_eq!(
        index["end_later"],
        json!(["lay", "lay_owed", "send", "send_owed"])
    );
    assert_eq!(answered(chain, thread, "s2")["ends"], json!("later"));
    assert_eq!(answered(chain, thread, "s3")["ends"], json!("at_once"));
    assert_eq!(answered(chain, thread, "s4").get("ends"), None);
}

#[test]
fn work_its_program_says_another_holds_calls_for_no_word_that_it_rests() {
    let world = yard();
    let chain = &world.chain;
    let host = chain.host(&harness());
    let ctx = host.query(chain.env(harness()));
    let held = |id: &str, agent: AccountNumber| {
        let resource = resource_trait::Resource::new(YARD, "ship", id);
        let place = Place::Resource {
            resource,
            root: None,
        };
        crate::given::held_by_another(&ctx, agent, &place.key())
    };
    assert!(held("waits-on-a-link", 7));
    assert!(held("waits-on-one", 8));
    assert!(!held("waits-on-one", 7), "its own move");
    assert!(!held("adrift", 7));
}
