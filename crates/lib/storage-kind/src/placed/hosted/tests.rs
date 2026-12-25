//! A secret setting reaches the place as its owner typed it: the app seals it with the program it is
//! for, and the node opens it for that program alone and answers the value without that name.
use std::rc::Rc;

use abi::BlobId;
use abi::role::halo::{PLACEMENT, Placement, SECRETS, SecretAsk};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx, invalid};
use storage_words::{Setting, State};

use super::Hosted;
use crate::chain::Kept;
use crate::placed::{Kind, Seat, Settings};
use crate::tests::Room;

const KEY: &str = "secret_key";
const TYPED: &str = "zuf+tfteSlswRu7BJ86wek";

struct SaysItsKey;

impl Kind for SaysItsKey {
    const PROGRAM: &'static str = "storage-says-its-key";
    type Bodies = &'static Room;

    fn reach(_: Rc<Ctx>, settings: &Settings) -> Result<&'static Room, String> {
        Err(format!("its key is {}", settings.get(KEY)))
    }
}

struct Reaching;

impl Program for Reaching {
    const NAME: &'static str = SaysItsKey::PROGRAM;
    type Op = Vec<u8>;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Reaching {
    async fn execute(ctx: Ctx, sealed: Vec<u8>) -> Result<(), Error> {
        let seat = Hosted::<SaysItsKey>::new(ctx).await?;
        let kept = Kept {
            by: 1,
            set_at: 1,
            settings: vec![(KEY.to_owned(), Setting::Sealed(sealed))],
            label: None,
            state: State::Untried,
        };
        let Err(said) = seat.reach(&kept).await else {
            return Ok(());
        };
        Err(invalid(said))
    }
}

fn opened_by_the_node(sealed: &[u8]) -> Result<Vec<u8>, Error> {
    let (program, value): (String, Vec<u8>) = abi::decode(sealed).unwrap();
    match program == SaysItsKey::PROGRAM {
        true => Ok(abi::encode(&value)),
        false => Err(invalid(format!("the sealed value is for {program}"))),
    }
}

fn said_with_a_key_sealed_for(program: &str) -> String {
    let sealed = abi::encode(&(program.to_owned(), TYPED.to_owned()));
    let host = MockHost::placed();
    let (ran, _) = host.run_placed::<Reaching>(&sealed, |call| match call.target.as_str() {
        PLACEMENT => Ok(abi::encode(&Placement {
            id: 1,
            node: vec![1; 32],
            program: SaysItsKey::PROGRAM.into(),
            code: BlobId::Sha256([0; 32]),
            grants: Vec::new(),
            folder: None,
            by: 1,
            since: 1,
        })),
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Open { sealed } => opened_by_the_node(&sealed),
            other => panic!("the placement asked {other:?}"),
        },
        other => panic!("the placement called {other}"),
    });
    ran.unwrap_err().message
}

#[test]
fn a_sealed_setting_reaches_the_place_as_it_was_typed() {
    let said = said_with_a_key_sealed_for(SaysItsKey::PROGRAM);
    assert_eq!(said, format!("its key is {TYPED}"));
}

#[test]
fn a_setting_sealed_for_another_program_is_asked_for_again() {
    let said = said_with_a_key_sealed_for("storage-attic");
    let again = "secret_key did not open on this node: fill it in again";
    assert_eq!(said, again);
}
