//! The recorded versions of the trait, each grown only at its end, and the newest the types here; and who
//! may tell a program what it says.
use std::path::Path;

use program::implements::Implements;
use program::within::{Within, record};
use program::{Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, code};

use crate as placed;
use crate::{Op, takes_less};

const KEEPER: &str = "keeper";
const NODE: [u8; 32] = [7; 32];

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(Op::records(), &record::<Op>(), &versions);
}

/// Keeps the computer it was told of last.
struct Keeper;

impl Program for Keeper {
    const NAME: &'static str = KEEPER;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Keeper: placed));
    type Op = ();
    type Query = ();
    type Reply = Option<Vec<u8>>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Vec<u8>>, Error> {
        ctx.record("less")
    }
}

impl Awaiting for Keeper {
    async fn execute(_: Ctx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl placed::Placed for Keeper {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        ctx.put("less", &node);
        std::future::ready(Ok(()))
    }
}

#[test]
fn whoever_fills_halo_alone_tells_a_program_that_a_computer_takes_less_of_its_work() {
    let mut chain = MockChain::default();
    chain.seat_awaiting::<Keeper>(KEEPER);
    let told = |by: Origin| chain.submit_raw(by, KEEPER, takes_less(NODE.to_vec()));
    let kept = || -> Option<Vec<u8>> { chain.query(KEEPER, &()).unwrap() };
    for by in [
        Origin::Program("chat".into()),
        Origin::Program(KEEPER.into()),
    ] {
        assert_eq!(told(by).unwrap_err().code, code::UNAUTHORIZED);
    }
    assert_eq!(kept(), None);
    let halo = MockHost::role(abi::role::HALO);
    told(Origin::Program(halo)).unwrap();
    assert_eq!(kept(), Some(NODE.to_vec()));
}
