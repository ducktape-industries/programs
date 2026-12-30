//! What the network_activity tool answers: a page of what an account sent, with no node to ask, and
//! why an op of it did not apply, as the node behind egress says it.
use ::program::abi::role::halo::http;
use ::program::abi::{self, Refusal};
use ::program::{Awaiting, Ctx, Error, MockChain, Origin, QueryCtx};
use activity_contract::tool::{ToolOp, ToolSaid};
use serde_json::{Value, json};

use super::*;
use crate::Op;

/// Whatever fills the `egress` role, and the node that answers its service `node`.
struct Node;

impl Program for Node {
    const NAME: &'static str = "road";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Node: egress_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Node {
    async fn execute(_: Ctx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl egress_trait::Egress for Node {
    fn request(
        ctx: &Ctx,
        asked: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(asked_of_the_node(ctx, asked))
    }
}

fn asked_of_the_node(ctx: &Ctx, asked: egress_trait::Request) -> Result<(), Error> {
    assert_eq!(asked.service, "node");
    assert_eq!(asked.head.target, "/activity");
    let [part] = asked.body.as_slice() else {
        panic!("one part");
    };
    let body = ctx.blob_get(*part).unwrap().body;
    let Some((5, at)) = body.split_first() else {
        panic!("not why an op was refused: {body:?}");
    };
    let refused = |why: Option<Error>| [vec![3], abi::encode(&why)].concat();
    let (status, body) = match abi::decode::<(u64, u32)>(at).unwrap() {
        (3, 1) => (200, refused(Some(Error::new("unauthorized", "not yours")))),
        (4, 0) => (200, refused(None)),
        (9, 3) => (502, b"no such node".to_vec()),
        _ => {
            let behind = Refusal::new("not_yet", "the activity index is still opening");
            (400, abi::encode(&behind))
        }
    };
    ctx.set_return_data(abi::encode(&http::Response {
        status,
        headers: Vec::new(),
        body,
    }));
    Ok(())
}

const ADAS: u64 = 5;
const NEWCOMER: u64 = 6;

fn chain() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles_with(egress_trait::NAME, Node::NAME));
    chain.seat_awaiting::<Node>(Node::NAME);
    told_to(chain.seat_awaiting::<Activity>(PROGRAM));
    let ada: [u8; 32] = ADA.try_into().unwrap();
    chain.hold(ada, ADAS);
    chain
}

fn of(account: u64) -> ToolOp {
    ToolOp::Did {
        account,
        limit: None,
        cursor: None,
        height: None,
        position: None,
    }
}

fn why(at: Option<u64>, place: Option<u32>) -> ToolOp {
    let ToolOp::Did {
        account,
        limit,
        cursor,
        ..
    } = of(ADAS);
    ToolOp::Did {
        account,
        limit,
        cursor,
        height: at,
        position: place,
    }
}

fn said(chain: &MockChain, tool: ToolOp) -> Result<Value, Error> {
    let answer = chain.submit(Origin::Signed(ADA.to_vec()), PROGRAM, &Op::Tool(tool))?;
    let ToolSaid { json } = abi::decode(&answer).unwrap();
    Ok(serde_json::from_str(&json).unwrap())
}

#[test]
fn a_page_of_what_an_account_sent_is_its_ops_newest_first_and_says_whose_they_are() {
    let chain = chain();
    let first = ToolOp::Did {
        account: ADAS,
        limit: Some(3),
        cursor: None,
        height: None,
        position: None,
    };
    let own = said(&chain, first).unwrap();
    let refused = json!({
        "height": 3,
        "position": 1,
        "time": "1970-01-01T00:00:03Z",
        "program": "forge",
        "applied": false,
    });
    assert_eq!(own["frames"][2], refused);
    assert_eq!(own["account"], "you, account 5");
    assert!(own["note"].as_str().unwrap().contains("nobody else's"));
    let on = ToolOp::Did {
        account: ADAS,
        limit: None,
        cursor: own["next"].as_str().map(str::to_owned),
        height: None,
        position: None,
    };
    let rest = said(&chain, on).unwrap();
    assert_eq!(rest["frames"].as_array().unwrap().len(), 1);
    assert_eq!(rest["next"], Value::Null);

    let none = said(&chain, of(NEWCOMER)).unwrap();
    assert_eq!(
        (&none["account"], &none["frames"]),
        (&json!("account 6"), &json!([]))
    );
    let note = none["note"].as_str().unwrap();
    assert!(note.contains("an agent signs none"), "{note}");
}

#[test]
fn why_an_op_did_not_apply_is_what_a_node_says() {
    let chain = chain();
    let yours = said(&chain, why(Some(3), Some(1))).unwrap();
    let because = json!({ "refusal": { "code": "unauthorized", "message": "not yours" } });
    assert_eq!(yours, because);
    let ran = said(&chain, why(Some(4), Some(0))).unwrap();
    assert_eq!(ran, json!({ "refusal": null }));
    let behind = said(&chain, why(Some(2), Some(0))).unwrap_err();
    assert_eq!(behind.code, "not_yet");
    let down = said(&chain, why(Some(9), Some(3))).unwrap_err();
    assert!(down.to_string().contains("502: no such node"), "{down}");
    let half = said(&chain, why(Some(9), None)).unwrap_err();
    assert!(half.to_string().contains("its position together"), "{half}");
}
