use ::program::{ExecCtx, MockHost, code};
use workspace::{Call, Carried, CarriedAnswer, CarriedRequest, Delivery, Op as Routed, Tool, Want};

use crate::state::{CALLS, CARRIED, THREADS};
use crate::{Asking, CallRow, CallState, Context, Op, ThreadRow};

const AGENT: u64 = 21;
const THREAD: u64 = 4;
const CALL: &str = "toolu_1";

fn routed(tool: Tool) -> Routed {
    let call = Call { tool, every: None };
    super::routed(
        Want { labels: Vec::new() },
        call,
        Delivery::Whole,
        THREAD,
        CALL,
    )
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
fn a_bash_call_is_routed_with_a_carry_that_reads_back_as_its_conversations_carried_op() {
    let bash = Tool::Bash {
        command: "ducktape query files '\"head\"'".into(),
        background: false,
    };
    let Routed::RouteCarrying { carry, .. } = routed(bash) else {
        panic!("a bash call is routed with a carry");
    };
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
fn any_other_tool_is_routed_with_no_carry() {
    let read = Tool::Read {
        path: "notes.md".into(),
        offset: None,
        limit: None,
        pages: None,
    };
    assert!(matches!(routed(read), Routed::Route { .. }));
}

#[test]
fn an_op_is_carried_only_under_its_own_agents_open_call() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let refused = |ctx: &ExecCtx| super::agents_open_call(ctx, THREAD, CALL, AGENT).unwrap_err();
    assert_eq!(
        refused(&ctx).code,
        code::UNAUTHORIZED,
        "no such conversation"
    );
    conversation(&ctx, 66);
    tool_call(&ctx, CallState::Writing);
    assert_eq!(
        refused(&ctx).code,
        code::UNAUTHORIZED,
        "another agent's conversation"
    );
    conversation(&ctx, AGENT);
    super::agents_open_call(&ctx, THREAD, CALL, AGENT).unwrap();
    tool_call(
        &ctx,
        CallState::Done {
            height: 2,
            failed: false,
        },
    );
    assert_eq!(
        refused(&ctx).code,
        code::UNAUTHORIZED,
        "a call already done"
    );
    let other = super::agents_open_call(&ctx, THREAD, "toolu_2", AGENT).unwrap_err();
    assert_eq!(
        other.code,
        code::UNAUTHORIZED,
        "a call the conversation never made"
    );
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
