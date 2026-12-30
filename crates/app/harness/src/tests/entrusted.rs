//! An op a person alone may send, asked of an agent they entrusted with it: its refusal ends with the
//! call that sends it as them, which answers what the op itself does, and without the right it ends
//! with a request to them.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use programs::Programs;

use super::blob_put::{json_of, ran};
use super::*;
use crate::schema::tests::{listed, packed};

const SHELF: &str = "shelf";
const KEPT_BY: store::Item<AccountNumber> = store::Item::new("kept-by");
const OWNER: store::Item<AccountNumber> = store::Item::new("owner");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Put {
    OwnedBy(AccountNumber),
    Keep { what: String },
}

/// Takes what its owner alone puts on it.
struct Shelf;

impl ::program::Program for Shelf {
    const NAME: &'static str = SHELF;
    type Op = Put;
    type Query = ();
    type Reply = Option<AccountNumber>;
    const TABLES: &'static [::program::schema::Table] = &[KEPT_BY.table(), OWNER.table()];

    fn execute(ctx: &::program::ExecCtx, op: Put) -> Result<(), ::program::Error> {
        if let Put::OwnedBy(owner) = op {
            OWNER.put(ctx, &owner);
            return Ok(());
        }
        let owner = OWNER.get(ctx)?.unwrap_or_default();
        let sender = ctx.sender_account()?;
        if sender != owner {
            let ask = (ctx.env()).ask_to_sign(&format!("account {owner}"), "this op");
            return Err(::program::unauthorized(format!(
                "its owner alone puts a thing here. {ask}"
            )));
        }
        KEPT_BY.put(ctx, &sender);
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, (): ()) -> Result<Self::Reply, ::program::Error> {
        KEPT_BY.get(ctx)
    }
}

fn beside_a_shelf() -> World {
    let roles = ::program::MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM);
    let mut world = world_founded(PROGRAM, roles);
    let chain = &mut world.chain;
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<Programs>(programs::PROGRAM);
    chain.seat::<Shelf>(SHELF);
    let codes = [
        (approvals::PROGRAM, packed::<approvals::Approvals>()),
        (identity::PROGRAM, packed::<identity::Identity>()),
        (PROGRAM, packed::<Harness>()),
        (SHELF, packed::<Shelf>()),
    ];
    listed(&world.chain, &codes);
    let owned = Put::OwnedBy(world.ada);
    world.chain.submit(signed(ADA), SHELF, &owned).unwrap();
    world
}

fn entrusts_the_agent(world: &World) {
    let entrust = identity::Op::Entrust {
        to: identity::Holder::Account(world.agent),
        managed_by: Some(world.ada),
        ops: vec![identity::NamedOp {
            program: SHELF.into(),
            op: "keep".into(),
        }],
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), identity::PROGRAM, &entrust)
        .unwrap();
}

fn keep() -> Value {
    json!({ "program": SHELF, "op": { "keep": { "what": "a vase" } } })
}

fn refused(world: &World, thread: u64, call: &str) -> String {
    let (refused, failed) = result_of(&world.chain, thread, call);
    assert!(failed, "{refused}");
    refused
}

#[test]
fn an_agent_refused_what_it_was_entrusted_with_is_handed_the_call_that_sends_it_as_the_person() {
    let world = beside_a_shelf();
    entrusts_the_agent(&world);
    let chain = &world.chain;
    let thread = world.opened("m1", "put the vase on my shelf", Some(WINDOW));
    ran(chain, 3, &[("own", "network_call", keep())]);
    let refused = refused(&world, thread, "own");
    let (_, ready) = refused
        .split_once("with network_call: ")
        .unwrap_or_else(|| panic!("it ends with no call: {refused}"));
    let call: Value = serde_json::from_str(ready).unwrap();
    let what = json!({ "ops": [{ "program": SHELF, "op": keep()["op"] }] });
    let sent = json!({ "account": world.ada, "by": null, "what": what });
    assert_eq!(
        call,
        json!({ "program": identity::PROGRAM, "op": { "act_as": sent } })
    );
    ran(chain, 5, &[("as_ada", "network_call", call)]);
    let answered = json_of(chain, thread, "as_ada");
    assert_eq!(answered["ok"], true, "{answered}");
    assert_eq!(answered["holds"][0]["op"], "keep", "{answered}");
    let kept_by: Option<AccountNumber> = chain.query(SHELF, &()).unwrap();
    assert_eq!(kept_by, Some(world.ada));
}

#[test]
fn an_agent_nobody_entrusted_ends_with_a_request_for_the_op_itself_however_it_sent_it() {
    let world = beside_a_shelf();
    let chain = &world.chain;
    let thread = world.opened("m1", "put the vase on my shelf", Some(WINDOW));
    let what = json!({ "ops": [{ "program": SHELF, "op": keep()["op"] }] });
    let as_ada = json!({ "account": world.ada, "what": what });
    let as_ada = json!({ "program": identity::PROGRAM, "op": { "act_as": as_ada } });
    let calls = [
        ("own", "network_call", keep()),
        ("as_ada", "network_call", as_ada),
    ];
    ran(chain, 3, &calls);
    for call in ["own", "as_ada"] {
        let refused = refused(&world, thread, call);
        let (_, ready) = refused
            .split_once("is written: ")
            .unwrap_or_else(|| panic!("{call} ends with no request: {refused}"));
        let request: Value = serde_json::from_str(ready).unwrap();
        let ask = &request["op"]["ask_from"];
        let target = json!({ "op": { "program": SHELF, "payload": keep()["op"] } });
        assert_eq!(ask["target"], target, "{call}");
        assert_eq!(ask["signers"], json!([world.ada]), "{call}");
    }
}
