//! The `workspace` trait as whoever runs the agents asks it: each tool by its name and arguments alone,
//! a way to act as the agent for a command alone, and an agent's own op and its answer read for them.
use ::program::within::Sealed;
use ::program::{Error, MockChain, MockHost, Origin, code};
use serde_json::{Value, json};
use workspace_trait::{AsAgent, Call, Does, Workspace as _};

use super::route::{NODE_B, World, agent, pending, world};
use super::{AccountNumber, Fake, HARNESS, OTHER_KEY};
use crate::*;

fn as_agent() -> AsAgent {
    AsAgent {
        sends: vec![super::CARRIED],
        reads: vec![7],
    }
}

fn call(tool: &str, input: Value) -> Call {
    Call {
        tool: tool.into(),
        input: input.to_string().into_bytes(),
        labels: Vec::new(),
        node: Some(NODE_B.to_vec()),
        delivery: Delivery::Whole,
        as_agent: Some(as_agent()),
        longest: Some(1568),
    }
}

fn asked(chain: &MockChain, agent: AccountNumber, call: Call) {
    let asks = Fake::Asks(agent, Box::new(workspace_trait::Op::Call(call)));
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), HARNESS, &asks)
        .unwrap();
}

fn does(tool: &str, input: &str) -> Result<Does, Error> {
    let host = MockHost::default();
    let ctx = host.query(MockHost::env(PROGRAM));
    Workspace::does(&ctx, tool.into(), input.into())
}

#[test]
fn a_tool_is_called_by_its_name_and_a_command_alone_acts_as_its_agent() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let bash = json!({ "command": "ducktape call", "background": false });
    asked(&chain, scout, call("bash", bash));
    asked(&chain, scout, call("read", json!({ "path": "notes.md" })));
    asked(&chain, scout, call("screenshot", json!({})));
    let small = json!({ "longest": 200 });
    asked(&chain, scout, call("screenshot", small));
    let rows = pending(&chain, &NODE_B);
    let tools = rows.iter().map(|row| {
        let calling: Calling = abi::decode(&row.ask).unwrap();
        calling.call.tool
    });
    let looks = |longest| Tool::Screenshot { longest };
    let wanted = [
        Tool::Bash {
            command: "ducktape call".into(),
            background: false,
        },
        Tool::Read {
            path: "notes.md".into(),
            offset: None,
            limit: None,
            pages: None,
        },
        looks(Some(1568)),
        looks(Some(200)),
    ];
    assert_eq!(tools.collect::<Vec<_>>(), wanted);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let kept = rows.iter().map(|row| {
        let carry = CARRIES.get(&ctx, &row.id).unwrap();
        (carry, READS.get(&ctx, &row.id).unwrap())
    });
    let nobody = (None, None);
    let AsAgent { sends, reads } = as_agent();
    assert_eq!(
        kept.collect::<Vec<_>>(),
        [
            (Some(sends), Some(reads)),
            nobody.clone(),
            nobody.clone(),
            nobody
        ]
    );
    let commands = rows.iter().map(|row| {
        let command = Workspace::command(&ctx, row.id).unwrap();
        command.map(|command| (command.agent, command.node, command.asked_by))
    });
    let bash = Some((scout, NODE_B.to_vec(), HARNESS.to_owned()));
    assert_eq!(commands.collect::<Vec<_>>(), [bash, None, None, None]);
}

#[test]
fn a_call_says_what_it_does_and_one_that_would_be_refused_says_why() {
    let command = "cargo test \n  --workspace";
    let bash = |background: bool| {
        let input = json!({ "command": command, "background": background });
        does("bash", &input.to_string()).unwrap()
    };
    let said = |goes_on| Does {
        about: "workspace bash: cargo test --workspace".into(),
        goes_on,
        sealed: false,
    };
    assert_eq!([bash(false), bash(true)], [said(false), said(true)]);
    let looks = Does {
        about: "workspace screenshot".into(),
        goes_on: false,
        sealed: true,
    };
    assert_eq!(does("screenshot", "{}").unwrap(), looks);
    let long = json!({ "path": "a".repeat(200) }).to_string();
    let cut = format!("workspace read: {}…", "a".repeat(80));
    assert_eq!(does("read", &long).unwrap().about, cut);
    let refused = [
        ("dig", "{}", "dig"),
        ("read", "{}", "path"),
        ("read", "path", "no JSON"),
    ];
    for (tool, input, names) in refused {
        let why = does(tool, input).unwrap_err();
        assert_eq!(why.code, code::INVALID_INPUT);
        assert!(why.message.contains(names), "{}", why.message);
    }
}

#[test]
fn every_tool_is_listed_with_what_it_is_doing() {
    let unknown = serde_json::from_str::<Tool>(r#"{"dig": {}}"#).unwrap_err();
    let unknown = unknown.to_string();
    let every: Vec<&str> = unknown.split('`').skip(3).step_by(2).collect();
    let host = MockHost::default();
    let ctx = host.query(MockHost::env(PROGRAM));
    let listed = <Workspace as workspace_trait::Workspace>::tools(&ctx).unwrap();
    let names: Vec<&str> = listed.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, every);
    assert!(listed.iter().all(|tool| !tool.doing.is_empty()));
}

fn by_hand(tool: Tool, carry: Option<Vec<u8>>, reads: Option<Vec<u8>>) -> [Op; 2] {
    let call = ToolCall { tool, every: None };
    let want = Want {
        labels: vec!["host=yard".into()],
    };
    let route_to = Op::RouteTo {
        node: None,
        want: want.clone(),
        call: call.clone(),
        delivery: Delivery::Whole,
        wait: Some(90),
        carry: carry.clone(),
    };
    let route_asking = Op::RouteAsking {
        node: None,
        want,
        call,
        delivery: Delivery::Whole,
        wait: Some(90),
        carry,
        reads,
    };
    [route_to, route_asking]
}

#[test]
fn an_op_an_agent_wrote_acts_as_it_by_the_askers_way_whatever_it_named() {
    let host = MockHost::default();
    let ctx = host.query(MockHost::env(PROGRAM));
    let acting = |op: &Op| {
        let op = Workspace::acting(&ctx, abi::encode(op), as_agent()).unwrap();
        op.map(|op| abi::decode::<Op>(&op).unwrap())
    };
    let its_own = Some(b"another's".to_vec());
    let list = Tool::Glob {
        pattern: "*.csv".into(),
        path: None,
    };
    let AsAgent { sends, reads } = as_agent();
    let cases = [
        (super::route::bash(false), (Some(sends), Some(reads))),
        (list, (None, None)),
    ];
    for (tool, (carry, reads)) in cases {
        let [_, sent] = by_hand(tool.clone(), carry, reads);
        for written in by_hand(tool, its_own.clone(), its_own.clone()) {
            assert_eq!(acting(&written).as_ref(), Some(&sent));
        }
    }
    assert_eq!(acting(&Op::Claim { id: 3 }), None);
}

#[test]
fn the_answer_to_a_tool_call_reads_as_its_words_and_no_other_ops_does() {
    let answered = |media: &str, body: &[u8]| {
        abi::encode(&Answered {
            node: vec![7; 32],
            output: abi::encode(&Response {
                status: 200,
                headers: vec![("content-type".into(), media.into())],
                body: body.to_vec(),
            }),
        })
    };
    let host = MockHost::default();
    let ctx = host.query(MockHost::env(PROGRAM));
    let said = |op: &[u8], output: &[u8]| {
        let said = Workspace::said(&ctx, op.to_vec(), output.to_vec()).unwrap();
        said.map(|said| serde_json::from_str::<Value>(&said).unwrap())
    };
    let [route_to, route_asking] = by_hand(super::route::bash(false), None, None);
    let bash = json!({ "command": "uname", "background": false });
    let by_trait =
        Sealed::of::<workspace_trait::Op>(&workspace_trait::Op::Call(call("bash", bash)));
    let written = [abi::encode(&route_to), abi::encode(&route_asking)];
    let tags = written.iter().map(|op| op[..1].to_vec());
    let ops: Vec<Vec<u8>> = tags
        .chain(written.clone())
        .chain([by_trait.bytes()])
        .collect();
    let ran = answered(
        "application/json",
        br#"{"exit_code": 0, "stdout": "Linux"}"#,
    );
    let read = json!({
        "ok": true,
        "node": abi::hex(&[7; 32]),
        "status": 200,
        "body": { "exit_code": 0, "stdout": "Linux" },
    });
    for op in &ops {
        assert_eq!(said(op, &ran), Some(read.clone()), "{op:?}");
    }
    let shown_by_a_tool_file_alone = [
        (SCREENSHOT, [0xff, 0].as_slice()),
        (PICTURE, br#"{"media": "image/png"}"#.as_slice()),
    ];
    for (media, body) in shown_by_a_tool_file_alone {
        let picture = said(&ops[0], &answered(media, body)).unwrap();
        let why = picture["unread"].as_str().unwrap();
        assert!(why.contains("tool file"), "{picture}");
        assert!(picture.get("body").is_none(), "{picture}");
    }
    assert_eq!(said(&abi::encode(&Op::CarryOn), &ran), None);
}
