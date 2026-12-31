use std::future::{Future, ready};

use ::program::implements::Called;
use ::program::{Ctx, Env, Error, ExecCtx, MockHost, Origin, Program, QueryCtx, code, invalid};
use pending_trait::{Delivery, Pending};
use workspace_trait::{
    AsAgent, Call, Carried, CarriedAnswer, CarriedQuery, CarriedRequest, Command, Does, Tool,
    Workspace,
};

use crate::let_go::{CALL_ASKS, OWN, Waiter, named};
use crate::state::{CALLS, CARRIED, STREAMS_FROM, Streamed, THREADS, ToolAsked, WATCHES, Watching};
use crate::{Asking, CallRow, CallState, Context, Op, ThreadRow};

const AGENT: u64 = 21;
const THREAD: u64 = 4;
const CALL: &str = "toolu_1";
const NODE: [u8; 32] = [7; 32];
const SHED: &str = "acme/shed";

/// The program that runs commands here: call 1 is a command of harness's, 2 one of another program's.
struct Shed;

impl Program for Shed {
    const NAME: &'static str = SHED;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shed: workspace_trait, pending_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Workspace for Shed {
    fn call(_: &Ctx, _: Call) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(Err(invalid("nothing is dug here")))
    }

    fn tools(_: &QueryCtx) -> Result<Vec<Tool>, Error> {
        Ok(Vec::new())
    }

    fn does(_: &QueryCtx, tool: String, _: Vec<u8>) -> Result<Does, Error> {
        Err(invalid(format!("the shed has no {tool}")))
    }

    fn command(_: &QueryCtx, call: u64) -> Result<Option<Command>, Error> {
        let asked_by = match call {
            1 => "harness",
            2 => "another",
            _ => return Ok(None),
        };
        Ok(Some(Command {
            agent: AGENT,
            node: NODE.to_vec(),
            asked_by: asked_by.into(),
        }))
    }

    fn acting(_: &QueryCtx, op: Vec<u8>, by: AsAgent) -> Result<Option<Vec<u8>>, Error> {
        let digs = op.starts_with(b"dig");
        Ok(digs.then(|| [b"dig".to_vec(), by.sends, by.reads].concat()))
    }

    fn said(_: &QueryCtx, _: Vec<u8>, _: Vec<u8>) -> Result<Option<String>, Error> {
        Ok(None)
    }
}

impl Pending for Shed {
    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(op != b"at once")
    }

    fn rejoin(_: &Ctx, _: Delivery) -> Result<(), Error> {
        Err(invalid("nothing is dug here"))
    }

    fn withdraw(_: &Ctx, _: Delivery) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(Err(invalid("nothing is dug here")))
    }
}

fn beside_the_shed(origin: Origin) -> Env {
    Env {
        origin,
        sender: None,
        roles: MockHost::roles_with(workspace_trait::NAME, SHED),
        ..MockHost::env("harness")
    }
}

fn carried(request: CarriedRequest, ask: &str) -> Carried {
    Carried {
        call: 9,
        agent: AGENT,
        program: "files".into(),
        request,
        ask: ask.into(),
    }
}

fn query_of(call: u64) -> CarriedQuery {
    CarriedQuery {
        call,
        program: "files".into(),
        query: "\"head\"".into(),
    }
}

fn conversation(ctx: &ExecCtx, agent: u64) {
    let row = ThreadRow {
        id: THREAD,
        agent,
        manager: 17,
        place: String::new(),
        title: format!("conversation {THREAD}"),
        opened: 1,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 1,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: Context::Measured(0),
        compact_before: None,
        last_height: 0,
        last_time: 0,
    };
    THREADS.put(ctx, &THREAD, &row);
}

fn tool_call(ctx: &ExecCtx, state: CallState) {
    let row = CallRow {
        thread: THREAD,
        id: CALL.into(),
        tool: "bash".into(),
        input: "{}".into(),
        made: 1,
        state,
    };
    CALLS.put(ctx, &(THREAD, CALL.to_owned()), &row);
}

#[test]
fn what_a_command_sends_and_asks_reads_back_under_the_prefixes_its_call_went_with() {
    let AsAgent { sends, reads } = crate::as_agent(THREAD, CALL);
    let asked = [reads, abi::encode(&query_of(1))].concat();
    let crate::Query::CommandReads { read } = abi::decode(&asked).unwrap() else {
        panic!("reads read back as CommandReads");
    };
    assert_eq!(read, query_of(1));
    let carried = carried(CarriedRequest::Query("\"head\"".into()), "00");
    let sent = [sends, abi::encode(&carried)].concat();
    let Op::Carried {
        thread,
        call,
        carried: heard,
    } = abi::decode(&sent).unwrap()
    else {
        panic!("what a command sends reads back as Carried");
    };
    assert_eq!((thread, call.as_str(), heard), (THREAD, CALL, carried));
}

#[test]
fn an_op_an_agent_writes_is_only_sent_on_but_for_a_tool_call_to_the_program_that_runs_commands() {
    let host = MockHost::default();
    host.sibling::<Shed>(SHED, &MockHost::default());
    let beside = beside_the_shed(Origin::Program("harness".into()));
    let out_of_the_role = Env {
        roles: MockHost::roles_with(workspace_trait::NAME, "another"),
        ..beside.clone()
    };
    let sent = |env: &Env, op: &[u8], waiter: &Waiter| {
        let sent = named(&host.query(env.clone()), SHED, op, waiter).unwrap();
        sent.map(|sent| Called::opened::<pending_trait::Op, _>(&sent.bytes()).unwrap())
    };
    let sent_on = |op: &[u8], waiter: &Waiter| {
        let (name, op) = (waiter.name(), op.to_vec());
        Some(pending_trait::Op::SentOn { name, op })
    };
    let called = Waiter::call(THREAD, CALL, OWN);
    let booked = Waiter::Run { entry: 5 };
    let digs = b"dig as another";
    let AsAgent { sends, reads } = crate::as_agent(THREAD, CALL);
    let as_the_agent = pending_trait::Op::Named {
        name: called.name(),
        op: [b"dig".to_vec(), sends, reads].concat(),
    };
    assert_eq!(sent(&beside, digs, &called), Some(as_the_agent));
    assert_eq!(sent(&beside, digs, &booked), sent_on(digs, &booked));
    let elsewhere = sent(&out_of_the_role, digs, &called);
    assert_eq!(elsewhere, sent_on(digs, &called));
    assert_eq!(sent(&beside, b"rest", &called), sent_on(b"rest", &called));
    assert_eq!(sent(&beside, b"at once", &called), None);
}

#[test]
fn an_op_of_a_command_comes_from_the_program_in_the_role_that_its_call_was_asked_of() {
    let host = MockHost::default();
    let from = |program: &str| {
        let env = beside_the_shed(Origin::Program(program.into()));
        super::from_its_call(&host.query(env), THREAD, CALL)
    };
    let refused = |program: &str| from(program).unwrap_err().code;
    assert_eq!(refused(SHED), code::UNAUTHORIZED, "it was asked nothing");
    let ctx = host.exec(MockHost::env("harness"));
    let asked_of = |at: u64, program: &str| {
        CALL_ASKS.put(&ctx, &(THREAD, CALL.to_owned(), at), &program.to_owned());
    };
    asked_of(0, "another");
    assert_eq!(
        refused("another"),
        code::UNAUTHORIZED,
        "it runs no commands"
    );
    assert_eq!(refused(SHED), code::UNAUTHORIZED, "another was asked");
    asked_of(1, SHED);
    from(SHED).unwrap();
    assert_eq!(refused("another"), code::UNAUTHORIZED);
    let nobody = Env {
        origin: Origin::Program(SHED.into()),
        sender: None,
        ..MockHost::env("harness")
    };
    super::from_its_call(&host.query(nobody), THREAD, CALL).unwrap_err();
}

#[test]
fn an_op_of_a_command_whose_call_streams_comes_from_the_program_it_streams_from() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    conversation(&ctx, AGENT);
    let dig = ToolAsked {
        tool: "dig".into(),
        input: b"{}".to_vec(),
        labels: Vec::new(),
        node: None,
    };
    let row = Watching {
        thread: THREAD,
        agent: AGENT,
        call: CALL.into(),
        tool: "dig".into(),
        about: "a bed dug over".into(),
        request: Streamed::Tool(dig),
    };
    WATCHES.put(&ctx, &4, &row);
    let stream = crate::threads::Streaming {
        watch: 4,
        call: CALL.into(),
        does: None,
        made: 1,
    };
    crate::threads::listen(&ctx, THREAD, stream);
    let from_the_shed = host.query(beside_the_shed(Origin::Program(SHED.into())));
    super::from_its_call(&from_the_shed, THREAD, CALL).unwrap();
    super::from_its_call(&from_the_shed, THREAD, "toolu_2").unwrap_err();
    STREAMS_FROM.put(&ctx, &4, &"another".to_owned());
    let refused = super::from_its_call(&from_the_shed, THREAD, CALL).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "the role moved since");
}

#[test]
fn an_op_is_carried_into_its_own_agents_conversation_whatever_its_tool_call_says() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let refused = |ctx: &ExecCtx| super::agents_conversation(ctx, THREAD, AGENT).unwrap_err();
    assert_eq!(
        refused(&ctx).code,
        code::UNAUTHORIZED,
        "no such conversation"
    );
    conversation(&ctx, 66);
    assert_eq!(
        refused(&ctx).code,
        code::UNAUTHORIZED,
        "another agent's conversation"
    );
    conversation(&ctx, AGENT);
    let streamed = CallState::Done {
        height: 2,
        failed: false,
    };
    for state in [CallState::Writing, streamed] {
        tool_call(&ctx, state);
        super::agents_conversation(&ctx, THREAD, AGENT).unwrap();
    }
}

#[test]
fn an_ask_heard_again_is_answered_what_it_answered_and_never_sent_twice() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let op = r#"{"commit":{}}"#;
    let ask = carried(CarriedRequest::Op(op.into()), "aa");
    assert_eq!(
        super::answered_before(&ctx, THREAD, CALL, "aa").unwrap(),
        None
    );
    let (seq, mut row) = super::sending(&ctx, THREAD, CALL, &ask, op).unwrap();
    let still_out = super::answered_before(&ctx, THREAD, CALL, "aa").unwrap();
    assert!(
        matches!(still_out, Some(CarriedAnswer::Refused(_))),
        "an ask heard while its op is out is refused, not sent again: {still_out:?}"
    );
    let answer = CarriedAnswer::Answered("{\"ok\":true}".into());
    row.answer = Some(answer.clone());
    CARRIED.put(&ctx, &(THREAD, CALL.to_owned(), seq), &row);
    let again = super::answered_before(&ctx, THREAD, CALL, "aa").unwrap();
    assert_eq!(again, Some(answer));
    assert_eq!(
        super::answered_before(&ctx, THREAD, CALL, "bb").unwrap(),
        None
    );
    let other = carried(CarriedRequest::Op(op.into()), "bb");
    let (next, _) = super::sending(&ctx, THREAD, CALL, &other, op).unwrap();
    assert_eq!(next, seq + 1, "another ask is another op");
}

#[test]
fn a_commands_query_is_read_as_its_agent_only_for_the_node_its_open_call_is_on() {
    let host = MockHost::default();
    host.sibling::<Shed>(SHED, &MockHost::default());
    let from = |origin| host.query(beside_the_shed(origin));
    let node = from(Origin::Signed(NODE.to_vec()));
    assert_eq!(super::commanding(&node, 1).unwrap(), AGENT);
    let refused = |ctx: &QueryCtx, call| super::commanding(ctx, call).unwrap_err().code;
    assert_eq!(
        refused(&node, 2),
        code::UNAUTHORIZED,
        "another program's call"
    );
    assert_eq!(refused(&node, 3), code::NOT_FOUND, "a call that ended");
    let others = [
        Origin::Signed(vec![8; 32]),
        Origin::Signed(Vec::new()),
        Origin::Program("files".into()),
    ];
    for origin in others {
        let said = format!("{origin:?}");
        assert_eq!(refused(&from(origin), 1), code::UNAUTHORIZED, "{said}");
    }
}

#[test]
fn a_commands_query_is_never_read_from_inside_another_read() {
    let host = MockHost::default();
    let ctx = host.query(beside_the_shed(Origin::Signed(NODE.to_vec())));
    let asked = abi::encode(&crate::Query::CommandReads { read: query_of(1) });
    let own = ::program::schema::interface::<crate::Harness>();
    let own = crate::schema::Interface::read(&abi::encode(&own)).unwrap();
    let inside = crate::reading::raw_for(&ctx, AGENT, "harness".into(), &own, asked).unwrap_err();
    assert_eq!(inside.code, code::INVALID_INPUT);
}
