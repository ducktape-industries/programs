//! Harness beside a program in the `approvals` role that shares nothing with approvals but the traits:
//! the refusal that says who signs an op ends with a request in that program's own words, which sent as
//! it stands puts the op before them.
use ::program::implements::{Called as Sent, Implements};
use ::program::{ExecCtx, Program, QueryCtx};
use approvals_trait::{Choice, Settled, Target, ToSign};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use deeds_trait::Deed;
use programs::Programs;

use super::blob_put::ran;
use super::*;
use crate::schema::tests::{listed, packed, tooled};

const PETITIONS: &str = "petitions";
const PUT: store::Item<Petition> = store::Item::new("put");

struct Petitions;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Petition {
    Put {
        whose: String,
        wants: Vec<u8>,
        by_any_of: Vec<u64>,
        because: String,
        seen_at: String,
    },
}

impl Program for Petitions {
    const NAME: &'static str = PETITIONS;
    const IMPLEMENTS: Option<Implements> =
        Some(::program::implements!(Petitions: approvals_trait, deeds_trait));
    type Op = Petition;
    type Query = ();
    type Reply = Option<Petition>;
    const TABLES: &'static [::program::schema::Table] = &[PUT.table()];

    fn execute(ctx: &ExecCtx, petition: Petition) -> Result<(), Error> {
        PUT.put(ctx, &petition);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Petition>, Error> {
        PUT.get(ctx)
    }
}

fn no_program_asks_here<T>() -> Result<T, Error> {
    Err(::program::invalid(
        "no program asks the petitions of this test",
    ))
}

impl approvals_trait::Approvals for Petitions {
    fn ask(_: &ExecCtx, _: Choice) -> Result<u64, Error> {
        no_program_asks_here()
    }

    fn settle(_: &ExecCtx, _: String, _: Settled) -> Result<(), Error> {
        no_program_asks_here()
    }

    fn ask_to_sign(_: &ExecCtx, _: ToSign) -> Result<u64, Error> {
        no_program_asks_here()
    }

    fn open(_: &QueryCtx, _: String, _: String) -> Result<Option<u64>, Error> {
        no_program_asks_here()
    }
}

impl deeds_trait::Deeds for Petitions {
    fn deeds(_: &QueryCtx, _: Vec<u8>) -> Result<Vec<Deed>, Error> {
        Ok(Vec::new())
    }

    fn in_its_own(_: &QueryCtx, op: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        let asked = Sent::opened::<approvals_trait::Op, approvals_trait::Op>(&op);
        let Some(approvals_trait::Op::AskToSign(to_sign)) = asked else {
            return Ok(None);
        };
        let Target::Op { program, op } = to_sign.target else {
            return Ok(None);
        };
        Ok(Some(abi::encode(&Petition::Put {
            whose: program,
            wants: op,
            by_any_of: to_sign.signers,
            because: to_sign.why,
            seen_at: to_sign.from,
        })))
    }
}

#[test]
fn a_refusal_ends_with_the_request_as_the_program_in_the_role_takes_it() {
    let roles = ::program::MockHost::roles_with(approvals_trait::NAME, PETITIONS);
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Petitions>(PETITIONS);
    world.chain.seat::<Programs>(programs::PROGRAM);
    let codes = [
        (files::PROGRAM, tooled::<files::Files>()),
        (PETITIONS, packed::<Petitions>()),
        (PROGRAM, packed::<Harness>()),
    ];
    listed(&world.chain, &codes);
    let chain = &world.chain;
    let thread = world.opened("m1", "guard scout's file", Some(WINDOW));
    let guard = json!({ "guard": { "path": CONFIG } });
    let guard = json!({ "program": files::PROGRAM, "op": guard });
    ran(chain, 3, &[("guard", "network_call", guard)]);
    let (refused, failed) = result_of(chain, thread, "guard");
    assert!(failed, "{refused}");
    let (_, ready) = (refused.split_once("is written: ")).expect("it ends with a request");
    let request: Value = serde_json::from_str(ready).unwrap();
    assert_eq!(request["program"], PETITIONS);
    ran(chain, 5, &[("asks", "network_call", request)]);
    let (sent, failed) = result_of(chain, thread, "asks");
    assert!(!failed, "{sent}");
    let kept: Option<Petition> = chain.query(PETITIONS, &()).unwrap();
    let Some(Petition::Put {
        whose,
        wants,
        by_any_of,
        ..
    }) = kept
    else {
        panic!("the request was sent as it stood")
    };
    assert_eq!(
        (whose.as_str(), by_any_of),
        (files::PROGRAM, vec![world.ada])
    );
    let wants: files::Op = abi::decode(&wants).unwrap();
    assert!(matches!(wants, files::Op::Guard { .. }), "{wants:?}");
}
