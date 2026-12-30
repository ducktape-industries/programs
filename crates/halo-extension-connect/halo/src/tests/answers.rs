//! A product's calls at the door, over a chain whose blocks come as the door waits for them: what it
//! is told of a command a computer answers at once, later or after the request's time, and of work
//! that goes on past its answer.
use abi::open::Open;
use abi::role::halo::{QUERY_AT, QueryAt};
use awaits_role::WorkEnd;
use connect::{CallGlance, CallRow, PageRows, Query, Reply, Stands, TokenView};
use program::implements::Called;
use program::kernel::refusal_from;
use program::{Error, Program, QueryCtx, code, invalid, schema};
use programs_role::Section;
use workspace::{Answered, Response};

use super::*;
use crate::oauth::hashed;

// A program the door never met, whose tools work on computers.
const COMPUTERS: &str = "acme/shed";
const CALL: u64 = 81;
const BLOCK: u64 = 1_000;
const TOKEN: &str = "secret";
const GIVEN_UP: u64 = 60_000;

struct Machines;

impl Program for Machines {
    const NAME: &'static str = COMPUTERS;
    const TABLES: &'static [schema::Table] = &[];
    type Op = workspace::Op;
    type Query = workspace::Query;
    type Reply = workspace::Reply;

    fn query(_: &QueryCtx, _: workspace::Query) -> Result<workspace::Reply, Error> {
        Err(invalid("only its shapes are read here"))
    }
}

struct Chain<'a> {
    sent: Vec<u8>,
    stands: &'a dyn Fn(u64) -> Option<Stands>,
    hangs_up: bool,
    keeps_on: bool,
}

struct Heard {
    said: Result<Value, String>,
    signed: Vec<Op>,
    waited: u64,
}

fn row(stands: Stands) -> CallRow {
    CallRow {
        program: COMPUTERS.into(),
        op: vec![19],
        since: 1,
        stands,
    }
}

fn told_by_the_computers(query: workspace_trait::Query) -> Vec<u8> {
    let workspace_trait::Query::Said { op, output } = query else {
        panic!("the door asks the computers nothing else");
    };
    assert_eq!(op.first(), Some(&19));
    let said = (output == ran()).then(|| what_it_printed().to_string());
    abi::encode(&workspace_trait::Reply::Said(said))
}

fn answered_by(ask: &QueryAsk, resource: &str) -> Vec<u8> {
    if let Some(query) = Called::opened::<workspace_trait::Op, _>(&ask.query) {
        assert_eq!(ask.program, COMPUTERS);
        return told_by_the_computers(query);
    }
    if ask.program != connect::PROGRAM {
        let shapes = abi::encode(&schema::interface::<Machines>());
        let sections = vec![Section::Read(shapes), Section::Absent, Section::Absent];
        let carried = programs_role::CarriedSections {
            program: ask.program.clone(),
            sections,
        };
        return abi::encode(&programs_role::Reply::Carries(PageRows {
            items: vec![carried],
            next: None,
        }));
    }
    let reply = match abi::decode(&ask.query).unwrap() {
        Query::Token { hash } => Reply::Token((hash == hashed(TOKEN)).then(|| TokenView {
            account: 240,
            client: "dcr-1".into(),
            resource: resource.to_owned(),
        })),
        Query::Calls { .. } => {
            let glance = CallGlance {
                call: CALL,
                program: COMPUTERS.into(),
                since: 7,
                about: None,
                over: true,
            };
            Reply::Calls(PageRows {
                items: vec![Open::from(glance)],
                next: None,
            })
        }
        other => panic!("the door asks connect no {other:?} here"),
    };
    abi::encode(&reply)
}

fn read_by_the_product(written: &[u8]) -> Result<Value, String> {
    let (length, rest) = written.split_first_chunk().unwrap();
    let body = &rest[u32::from_le_bytes(*length) as usize..];
    let answer: Value = serde_json::from_slice(body).unwrap();
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap();
    match result["isError"].as_bool() {
        Some(true) => Err(text.to_owned()),
        _ => Ok(serde_json::from_str(text).unwrap()),
    }
}

impl Chain<'_> {
    fn asked(&self, tool: &str, arguments: Value) -> Heard {
        let host = "127.0.0.1:53211";
        let resource = connect::resource(&connect::issuer(&format!("http://{host}")));
        let params = json!({ "name": tool, "arguments": arguments });
        let message =
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
        let bearer = format!("Bearer {TOKEN}");
        let posted = Event::Lane {
            lane: LANE.into(),
            arrived: Arrived::Http {
                stream: 1,
                asked: HttpAsked {
                    method: "POST".into(),
                    path: "/mcp".into(),
                    query: String::new(),
                    headers: vec![
                        ("host".into(), host.as_bytes().to_vec()),
                        ("authorization".into(), bearer.into_bytes()),
                    ],
                },
            },
        };
        let mut body = vec![Vec::new(), message.to_string().into_bytes()];
        let mut written = Vec::new();
        let mut signed = Vec::new();
        let mut waited = 0;
        let mut finished = false;
        let run = |call: &program::Called, env: &mut program::Env| {
            assert!(!finished, "halo dropped the run before {}", call.target);
            env.roles = MockHost::roles_with(workspace_trait::NAME, COMPUTERS);
            Ok(match call.target.as_str() {
                STREAM => match abi::decode(&call.payload).unwrap() {
                    LaneAsk::Read { .. } => body.pop().unwrap(),
                    LaneAsk::Write { bytes, .. } => {
                        written = bytes;
                        match self.hangs_up {
                            true => return Err(Error::new(code::NOT_FOUND, "the stream is gone")),
                            false => Vec::new(),
                        }
                    }
                    LaneAsk::Finish { .. } => {
                        finished = true;
                        Vec::new()
                    }
                    other => panic!("the door asks its lane no {other:?} here"),
                },
                QUERY => answered_by(&abi::decode(&call.payload).unwrap(), &resource),
                QUERY_AT => {
                    let ask: QueryAt = abi::decode(&call.payload).unwrap();
                    let blocks = ask.height.saturating_sub(env.height);
                    env.height += blocks;
                    env.time += blocks * BLOCK;
                    waited = env.time;
                    let stands = (self.stands)(env.time);
                    abi::encode(&Reply::Called(stands.map(|stands| Open::from(row(stands)))))
                }
                SECRETS => abi::encode(&vec![0, 0, 0, CALL as u8]),
                LAND => {
                    let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                    let op: Op = abi::decode(&op).unwrap();
                    let output = match &op {
                        Op::Send { .. } => self.sent.clone(),
                        _ => Vec::new(),
                    };
                    signed.push(op);
                    output
                }
                SUBMIT => {
                    let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                    signed.push(abi::decode(&op).unwrap());
                    match self.keeps_on {
                        true => return Err(Error::new(code::WRONG_STATE, "the call is open")),
                        false => Vec::new(),
                    }
                }
                other => panic!("the door calls nothing of {other} here"),
            })
        };
        let (ran, _) = MockHost::default().run_placed_as_time_goes::<crate::Door>(&posted, run);
        assert_eq!(ran.is_err(), self.hangs_up || self.keeps_on, "{ran:?}");
        assert_eq!(finished, !self.hangs_up);
        Heard {
            said: read_by_the_product(&written),
            signed,
            waited,
        }
    }

    fn runs_a_command(&self) -> Heard {
        let bash = json!({ "bash": { "command": "uname", "background": false } });
        let route = json!({
            "node": null,
            "want": { "labels": [] },
            "call": { "tool": bash, "every": null },
            "delivery": "whole",
            "wait": null,
            "carry": null,
        });
        let op = json!({ "route_to": route });
        self.asked("network_call", json!({ "program": COMPUTERS, "op": op }))
    }

    fn asks_for_the_answer(&self) -> Heard {
        self.asked("network_answer", json!({ "call": CALL }))
    }
}

fn answering(stands: &dyn Fn(u64) -> Option<Stands>) -> Chain<'_> {
    Chain {
        sent: Vec::new(),
        stands,
        hangs_up: false,
        keeps_on: false,
    }
}

fn ran() -> Vec<u8> {
    let response = Response {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: br#"{"exit_code":0,"stdout":"Linux"}"#.to_vec(),
    };
    abi::encode(&Answered {
        node: NODE.to_vec(),
        output: abi::encode(&response),
    })
}

fn over(answer: Vec<u8>) -> Stands {
    Stands::Over {
        answer: Ok(answer),
        end: None,
    }
}

fn what_it_printed() -> Value {
    json!({
        "ok": true,
        "node": abi::hex(&NODE),
        "status": 200,
        "body": { "exit_code": 0, "stdout": "Linux" },
    })
}

fn signed(ops: &[Op]) -> Vec<(&str, u64)> {
    ops.iter()
        .map(|op| match op {
            Op::Send { call, .. } => ("send", *call),
            Op::Handed { token, call } if *token == hashed(TOKEN) => ("handed", *call),
            other => panic!("the door signs no {other:?} here"),
        })
        .collect()
}

#[test]
fn a_command_is_answered_in_the_request_that_sent_it() {
    let after_three_blocks = |waited: u64| match waited < 3 * BLOCK {
        true => Some(Stands::Open),
        false => Some(over(ran())),
    };
    let heard = answering(&after_three_blocks).runs_a_command();
    assert_eq!(heard.said.unwrap(), what_it_printed());
    assert_eq!(signed(&heard.signed), [("send", CALL), ("handed", CALL)]);
    assert_eq!(heard.waited, 3 * BLOCK);
}

#[test]
fn an_op_answered_at_once_is_waited_for_no_block() {
    let chain = Chain {
        sent: ran(),
        ..answering(&|_| None)
    };
    let heard = chain.runs_a_command();
    assert_eq!(heard.said.unwrap(), what_it_printed());
    assert_eq!(
        (signed(&heard.signed), heard.waited),
        (vec![("send", CALL)], 0)
    );
}

#[test]
fn a_call_that_outlasts_the_request_names_itself_before_the_client_gives_up() {
    let chain = answering(&|_| Some(Stands::Open));
    let heard = chain.runs_a_command();
    let said = heard.said.unwrap();
    assert_eq!(said["under_way"]["call"], CALL);
    let says = said["under_way"]["says"].as_str().unwrap();
    assert!(says.contains("network_answer"), "{says}");
    assert_eq!(signed(&heard.signed), [("send", CALL)]);
    assert!(heard.waited > 0 && heard.waited < GIVEN_UP);
    let again = chain.asks_for_the_answer();
    assert_eq!(again.said.unwrap()["under_way"]["call"], CALL);
    assert_eq!(signed(&again.signed), []);
    let heard = answering(&|_| Some(over(ran()))).asks_for_the_answer();
    assert_eq!(heard.said.unwrap(), what_it_printed());
    assert_eq!(signed(&heard.signed), [("handed", CALL)]);
}

#[test]
fn work_that_goes_on_is_said_to_and_its_end_is_waited_for() {
    let two_blocks = |waited: u64| {
        Some(match waited < 2 * BLOCK {
            true => Stands::GoesOn {
                output: Vec::new(),
                about: Some("@desk/7".into()),
            },
            false => Stands::Over {
                answer: Ok(Vec::new()),
                end: Some(WorkEnd::failed("the change left the line")),
            },
        })
    };
    let chain = answering(&two_blocks);
    let heard = chain.runs_a_command();
    let said = heard.said.unwrap();
    assert_eq!((&said["ok"], heard.waited), (&json!(true), 0));
    assert_eq!(said["under_way"]["about"], "@desk/7");
    assert_eq!(signed(&heard.signed), [("send", CALL)]);
    let heard = chain.asks_for_the_answer();
    let ended = json!({ "went": "failed", "said": "the change left the line", "link": null });
    assert_eq!(heard.said.unwrap(), json!({ "ok": true, "ended": ended }));
    assert_eq!(signed(&heard.signed), [("handed", CALL)]);
}

#[test]
fn a_refusal_that_comes_later_is_an_error_to_the_product() {
    let refused = |_: u64| {
        Some(Stands::Over {
            answer: Err(refusal_from(Error::new(code::NOT_FOUND, "no such page"))),
            end: None,
        })
    };
    let heard = answering(&refused).runs_a_command();
    let why = format!("rejected {}: no such page", code::NOT_FOUND);
    assert_eq!(heard.said.unwrap_err(), why);
    assert_eq!(signed(&heard.signed), [("send", CALL), ("handed", CALL)]);
}

#[test]
fn a_product_is_answered_whole_though_connect_keeps_the_call() {
    let chain = Chain {
        keeps_on: true,
        ..answering(&|_| Some(over(ran())))
    };
    let heard = chain.asks_for_the_answer();
    assert_eq!(heard.said.unwrap(), what_it_printed());
    assert_eq!(signed(&heard.signed), [("handed", CALL)]);
}

#[test]
fn an_answer_whose_client_hung_up_is_kept_to_be_asked_for() {
    let chain = Chain {
        hangs_up: true,
        ..answering(&|_| Some(over(ran())))
    };
    assert_eq!(signed(&chain.runs_a_command().signed), [("send", CALL)]);
    let heard = answering(&|_| None).asked("network_answer", json!({}));
    let glance = json!({
        "call": CALL,
        "program": COMPUTERS,
        "sent_at_height": 7,
        "about": null,
        "answered_in_full": true,
    });
    assert_eq!(heard.said.unwrap(), json!({ "calls": [glance] }));
    let gone = answering(&|_| None).asks_for_the_answer();
    let why = gone.said.unwrap_err();
    assert!(why.contains("no call 81"), "{why}");
    assert_eq!(signed(&gone.signed), []);
}
