//! What an agent tells of its person's plan, as Claude Code and Codex write the protocol's `quota` and as
//! others may, and the talk of a look at one that has to be asked.
use acp_adapter_trait::{Lasts, Limit};
use serde_json::{Value, json};

use crate::plan::{Asking, Next, Tells};

const FOLDER: &str = "/home/ada/garden";

/// What it said last, after these lines.
fn said(lines: &[Value]) -> Option<Vec<Limit>> {
    let mut tells = Tells::Quota {
        asked: 2,
        said: None,
    };
    for line in lines {
        assert!(tells.hears(line), "{line}");
    }
    let Tells::Quota { said, .. } = tells else {
        panic!("it tells by quota");
    };
    said
}

fn update(pools: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": "quota/status_update", "params": { "pools": pools } })
}

fn limits(meters: Value) -> Vec<Limit> {
    said(&[update(json!([{ "poolId": "plan", "meters": meters }]))]).unwrap()
}

#[test]
fn a_snapshot_is_read_in_its_order_and_a_pool_nobody_can_use_is_passed_over() {
    let plan = json!([
        { "meterId": "five_hour", "label": "5-hour limit", "usedPercent": 34.2, "window": "PT5H",
          "resetsAt": "2026-12-30T14:10:00Z", "status": "ok" },
        { "meterId": "seven_day", "label": "Weekly limit", "usedPercent": 104, "window": "P7D" },
    ]);
    let cap = json!([{ "meterId": "monthly_cap", "label": "Monthly spend limit", "used": 12.4,
                       "limit": 50, "unit": "USD" }]);
    let of_a_team = json!([{ "meterId": "credits", "label": "Credits", "usedPercent": 1 }]);
    let pools = json!([
        { "poolId": "plan", "label": "Plan usage", "state": "exhausted", "meters": plan },
        { "poolId": "extra_usage", "label": "Extra usage", "state": "available", "meters": cap },
        { "poolId": "team", "label": "Team", "state": "unavailable", "meters": of_a_team },
        { "poolId": "guild", "label": "Guild", "state": "_paused", "meters": of_a_team },
    ]);
    let limit = |name: &str, part: &str, lasts, used, resets| Limit {
        name: Some(name.into()),
        part: Some(part.into()),
        lasts,
        used,
        resets,
    };
    let (hours, week) = (Some(Lasts::Minutes(300)), Some(Lasts::Minutes(10_080)));
    let at_two = Some(1_798_639_800_000);
    let read = vec![
        limit("5-hour limit", "Plan usage", hours, 342_000, at_two),
        limit("Weekly limit", "Plan usage", week, 1_040_000, None),
        limit("Monthly spend limit", "Extra usage", None, 248_000, None),
    ];
    assert_eq!(said(&[update(pools)]), Some(read));
}

#[test]
fn a_share_is_what_the_agent_says_or_what_its_amounts_make_and_no_other() {
    let shares = |meter: Value| -> Vec<u32> {
        let limits = limits(json!([meter]));
        limits.into_iter().map(|limit| limit.used).collect()
    };
    assert_eq!(shares(json!({ "remaining": 30, "limit": 120 })), [750_000]);
    assert_eq!(shares(json!({ "used": 30, "limit": 120 })), [250_000]);
    assert_eq!(shares(json!({ "usedPercent": -3 })), [0]);
    let unknown = [
        json!({ "remaining": 12.5, "unit": "USD" }),
        json!({ "used": 3, "limit": 0 }),
        json!({ "label": "Weekly" }),
    ];
    for meter in unknown {
        assert!(shares(meter.clone()).is_empty(), "{meter}");
    }
}

#[test]
fn a_length_is_whole_minutes_or_whole_months() {
    let lasts = |window: &str| {
        let limits = limits(json!([{ "usedPercent": 1, "window": window }]));
        limits[0].lasts
    };
    let minutes = |minutes| Some(Lasts::Minutes(minutes));
    assert_eq!(lasts("PT5H"), minutes(300));
    assert_eq!(lasts("PT1M"), minutes(1));
    assert_eq!(lasts("P1DT12H30M"), minutes(2_190));
    assert_eq!(lasts("P2W"), minutes(20_160));
    assert_eq!(lasts("P1M"), Some(Lasts::Months(1)));
    assert_eq!(lasts("P1Y6M"), Some(Lasts::Months(18)));
    for window in ["P1M2D", "PT90S", "P1.5D", "P", "PT", "P0D", "PH", "5h", ""] {
        assert_eq!(lasts(window), None, "{window}");
    }
}

#[test]
fn each_snapshot_takes_the_place_of_the_last_and_a_refusal_of_none() {
    let of = |percent: u32| json!([{ "meters": [{ "usedPercent": percent }] }]);
    let answer = json!({ "jsonrpc": "2.0", "id": 2, "result": { "pools": of(1) } });
    let refused = json!({ "jsonrpc": "2.0", "id": 2, "error": { "code": -32603 } });
    let used = |lines: &[Value]| said(lines).map(|limits| limits[0].used);
    assert_eq!(used(&[answer.clone(), update(of(3))]), Some(30_000));
    assert_eq!(used(&[answer, refused.clone()]), Some(10_000));
    assert_eq!(used(&[refused]), None);
    let mut tells = Tells::Quota {
        asked: 2,
        said: None,
    };
    let of_the_turn = json!({ "jsonrpc": "2.0", "id": 3, "result": {} });
    assert!(!tells.hears(&of_the_turn));
    assert!(!Tells::Nothing.hears(&update(of(3))));
}

fn agent(can: Value) -> Value {
    json!({ "protocolVersion": 1, "agentCapabilities": can })
}

fn resumes() -> Value {
    agent(json!({ "sessionCapabilities": { "resume": {} } }))
}

fn writes(next: Next) -> Value {
    match next {
        Next::Writes(line) => line,
        other => panic!("it writes a line: {other:?}"),
    }
}

/// What a look asks next, once what it asked last was answered so.
fn answered(look: &mut Asking, line: &Value, result: Value) -> Next {
    look.heard(&json!({ "jsonrpc": "2.0", "id": line["id"], "result": result }))
}

fn refused(look: &mut Asking, line: &Value, code: i64) -> Next {
    let error = json!({ "code": code, "message": "no" });
    look.heard(&json!({ "jsonrpc": "2.0", "id": line["id"], "error": error }))
}

fn a_look(session: Option<&str>) -> (Asking, Value) {
    let mut look = Asking::of(FOLDER.into(), session.map(str::to_owned), "/usage");
    let first = look.begins();
    assert_eq!(first["method"], "initialize");
    (look, first)
}

#[test]
fn a_look_goes_on_in_its_session_and_opens_another_only_where_that_is_gone() {
    let (mut look, first) = a_look(Some("s-1"));
    let resume = writes(answered(&mut look, &first, resumes()));
    assert_eq!(resume["method"], "session/resume");
    assert_eq!(resume["params"]["sessionId"], "s-1");
    let new = writes(refused(&mut look, &resume, -32002));
    assert_eq!(new["method"], "session/new");
    assert_eq!(
        new["params"],
        json!({ "cwd": FOLDER, "mcpServers": [] }),
        "it is given no tool of this network"
    );
    let prompt = writes(answered(&mut look, &new, json!({ "sessionId": "s-2" })));
    let words = json!([{ "type": "text", "text": "/usage" }]);
    assert_eq!(
        prompt["params"],
        json!({ "sessionId": "s-2", "prompt": words })
    );
    assert_eq!(look.session.as_deref(), Some("s-2"));
    let (mut look, first) = a_look(Some("s-1"));
    let resume = writes(answered(&mut look, &first, resumes()));
    assert_eq!(refused(&mut look, &resume, -32000), Next::Over(None));
    assert_eq!(look.session.as_deref(), Some("s-1"), "it is signed out");
    let (mut look, first) = a_look(Some("s-1"));
    let new = writes(answered(&mut look, &first, agent(json!({}))));
    assert_eq!(new["method"], "session/new");
}

#[test]
fn a_look_hears_the_answer_alone_and_lets_the_agent_do_nothing() {
    let says = |kind: &str, text: &str| {
        let content = json!({ "type": "text", "text": text });
        let update = json!({ "sessionUpdate": kind, "content": content });
        json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } })
    };
    let (mut look, first) = a_look(Some("s-1"));
    let load = writes(answered(
        &mut look,
        &first,
        agent(json!({ "loadSession": true })),
    ));
    assert_eq!(load["method"], "session/load");
    look.heard(&says("agent_message_chunk", "of the last look"));
    let prompt = writes(answered(&mut look, &load, json!({})));
    look.heard(&says("agent_thought_chunk", "I think."));
    look.heard(&says("agent_message_chunk", "41% "));
    let asks = json!({ "jsonrpc": "2.0", "id": "a", "method": "session/request_permission" });
    let no = writes(look.heard(&asks));
    assert_eq!(
        (&no["id"], &no["error"]["code"]),
        (&json!("a"), &json!(-32601))
    );
    look.heard(&says("agent_message_chunk", "used"));
    let answer = answered(&mut look, &prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(answer, Next::Over(Some("41% used".into())));
}
