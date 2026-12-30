use ::program::{Env, Error, ExecCtx, MockHost, Origin, Program, QueryCtx, code};
use workspace::{
    Calling, Carried, CarriedAnswer, CarriedQuery, CarriedRequest, Delivery, Op as Routed, Row,
    Tool, ToolCall, Want,
};

use crate::let_go::{OWN, Waiter};
use crate::state::{CALLS, CARRIED, THREADS};
use crate::{Asking, CallRow, CallState, Context, Op, ThreadRow};

const AGENT: u64 = 21;
const THREAD: u64 = 4;
const CALL: &str = "toolu_1";
const NODE: [u8; 32] = [7; 32];

struct Open;

impl Program for Open {
    const NAME: &'static str = "workspace";
    type Op = ();
    type Query = workspace::Query;
    type Reply = workspace::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: workspace::Query) -> Result<workspace::Reply, Error> {
        let workspace::Query::Request { id } = query else {
            panic!("harness asks workspace only Request, not {query:?}");
        };
        let bash = Tool::Bash {
            command: "ducktape query files '\"head\"'".into(),
            background: false,
        };
        let row = match id {
            1 => Some(open("harness", bash)),
            2 => Some(open("harness", Tool::Stop { id: 1 })),
            3 => Some(open("another", bash)),
            _ => None,
        };
        Ok(workspace::Reply::Request(row))
    }
}

fn open(requester: &str, tool: Tool) -> Row {
    let calling = Calling {
        agent: AGENT,
        call: ToolCall { tool, every: None },
    };
    Row {
        id: 1,
        requester: requester.into(),
        ask: abi::encode(&calling),
        node: NODE.to_vec(),
        delivery: Delivery::Whole,
        assigned: 1,
        expiry: u64::MAX,
    }
}

fn routed(tool: Tool) -> Routed {
    let call = ToolCall { tool, every: None };
    let machine = super::Machine {
        node: None,
        want: Want::default(),
    };
    super::routed(machine, call, Delivery::Whole, None, Some((THREAD, CALL)))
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
fn a_bash_call_is_routed_with_the_prefixes_its_ops_and_queries_read_back_under() {
    let bash = Tool::Bash {
        command: "ducktape query files '\"head\"'".into(),
        background: false,
    };
    let Routed::RouteAsking {
        carry: Some(carry),
        reads: Some(reads),
        ..
    } = routed(bash)
    else {
        panic!("a bash call is routed with a carry and reads");
    };
    let asked = [reads, abi::encode(&query_of(1))].concat();
    let crate::Query::CommandReads { read } = abi::decode(&asked).unwrap() else {
        panic!("reads read back as CommandReads");
    };
    assert_eq!(read, query_of(1));
    let carried = carried(CarriedRequest::Query("\"head\"".into()), "00");
    let mut sent = carry;
    sent.extend(abi::encode(&carried));
    let Op::Carried {
        thread,
        call,
        carried: heard,
    } = abi::decode(&sent).unwrap()
    else {
        panic!("a carry reads back as Carried");
    };
    assert_eq!((thread, call.as_str(), heard), (THREAD, CALL, carried));
}

#[test]
fn any_other_tool_is_routed_with_neither_prefix() {
    let read = Tool::Read {
        path: "notes.md".into(),
        offset: None,
        limit: None,
        pages: None,
    };
    let Routed::RouteAsking { carry, reads, .. } = routed(read) else {
        panic!("harness routes every tool with RouteAsking");
    };
    assert_eq!((carry, reads), (None, None));
}

fn sent_for(waiter: &Waiter, op: &Routed) -> Option<Routed> {
    let sent = super::with_prefixes(&abi::encode(op), waiter)?;
    Some(abi::decode(&sent).unwrap())
}

#[test]
fn a_call_an_agent_sends_itself_goes_with_harnesss_prefixes_whatever_it_named() {
    let bash = Tool::Bash {
        command: "ducktape query files '\"head\"'".into(),
        background: false,
    };
    let list = Tool::Glob {
        pattern: "*.csv".into(),
        path: None,
    };
    let called = Waiter::call(THREAD, CALL, OWN);
    let booked = Waiter::Run { entry: 5 };
    let roads = [
        (bash.clone(), &called, true),
        (list.clone(), &called, false),
        (bash, &booked, false),
        (list, &booked, false),
    ];
    for (tool, waiter, prefixed) in roads {
        let node = Some(NODE.to_vec());
        let want = Want {
            labels: vec!["host=yard".into()],
        };
        let call = ToolCall { tool, every: None };
        let its_own = b"another's".to_vec();
        let by_hand = Routed::RouteTo {
            node: node.clone(),
            want: want.clone(),
            call: call.clone(),
            delivery: Delivery::Whole,
            wait: Some(90),
            carry: Some(its_own.clone()),
        };
        let naming_both = Routed::RouteAsking {
            node: node.clone(),
            want: want.clone(),
            call: call.clone(),
            delivery: Delivery::Whole,
            wait: Some(90),
            carry: Some(its_own.clone()),
            reads: Some(its_own),
        };
        let sent = Routed::RouteAsking {
            node,
            want,
            call,
            delivery: Delivery::Whole,
            wait: Some(90),
            carry: prefixed.then(|| crate::carried_as(THREAD, CALL)),
            reads: prefixed.then(crate::reads_as),
        };
        assert_eq!(sent_for(waiter, &by_hand).as_ref(), Some(&sent));
        assert_eq!(sent_for(waiter, &naming_both).as_ref(), Some(&sent));
    }
}

#[test]
fn an_op_to_workspace_harness_reads_as_no_tool_call_never_goes_under_its_name() {
    let called = Waiter::call(THREAD, CALL, OWN);
    assert_eq!(sent_for(&called, &Routed::Claim { id: 3 }), None);
    let call = ToolCall {
        tool: Tool::Stop { id: 1 },
        every: None,
    };
    let known = Routed::RouteTo {
        node: None,
        want: Want::default(),
        call,
        delivery: Delivery::Whole,
        wait: None,
        carry: Some(b"another's".to_vec()),
    };
    let with_a_field_of_a_later_build = [abi::encode(&known), vec![1]].concat();
    assert!(sent_for(&called, &known).is_some());
    let unread = super::with_prefixes(&with_a_field_of_a_later_build, &called);
    assert_eq!(unread, None);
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
    host.sibling::<Open>(workspace::PROGRAM, &MockHost::default());
    let from = |origin| {
        host.query(Env {
            origin,
            sender: None,
            ..MockHost::env("harness")
        })
    };
    let node = from(Origin::Signed(NODE.to_vec()));
    assert_eq!(super::commanding(&node, 1).unwrap(), AGENT);
    let refused = |ctx: &QueryCtx, call| super::commanding(ctx, call).unwrap_err().code;
    assert_eq!(
        refused(&node, 2),
        code::UNAUTHORIZED,
        "a call that runs no command"
    );
    assert_eq!(
        refused(&node, 3),
        code::UNAUTHORIZED,
        "another program's call"
    );
    assert_eq!(refused(&node, 4), code::NOT_FOUND, "a call that ended");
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
    let ctx = host.query(Env {
        origin: Origin::Signed(NODE.to_vec()),
        sender: None,
        ..MockHost::env("harness")
    });
    let asked = abi::encode(&crate::Query::CommandReads { read: query_of(1) });
    let inside = crate::reading::raw_for(&ctx, AGENT, "harness".into(), asked).unwrap_err();
    assert_eq!(inside.code, code::INVALID_INPUT);
}
