//! Whose op a target sees: what a product wrote is its account's and no program's, and what is
//! answered whole in a later run connect asks as an op it sends on, under a name of its own.
use std::future::{Future, ready};
use std::io::{Read, Write};

use ::program::{Ctx, ProgramId};
use awaits_contract::{Resolve as _, Ticket};
use borsh::BorshSerialize;
use pending_trait::{Delivery, Pending};

use super::calls::{over, sent_to, stands};
use super::*;

const KIOSK: &str = "kiosk";
const CALL: u64 = 81;
const AT_ONCE: &[u8] = b"at once";
const LATER: &[u8] = b"later";
const ANSWER: &[u8] = b"answer";

/// An op as its bytes stand: the kiosk shows what it was sent.
#[derive(Debug)]
struct Written(Vec<u8>);

impl BorshSerialize for Written {
    fn serialize<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_all(&self.0)
    }
}

impl BorshDeserialize for Written {
    fn deserialize_reader<R: Read>(reader: &mut R) -> std::io::Result<Written> {
        let mut written = Vec::new();
        reader.read_to_end(&mut written)?;
        Ok(Written(written))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Seen {
    account: AccountNumber,
    program: Option<ProgramId>,
    name: Option<Vec<u8>>,
    op: Vec<u8>,
}

const SEEN: Item<Vec<Seen>> = Item::new("seen");
const OWED: Item<Ticket> = Item::new("owed");

struct Kiosk;

impl Program for Kiosk {
    const NAME: &'static str = KIOSK;
    type Op = Written;
    type Query = ();
    type Reply = Vec<Seen>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Kiosk: pending_trait));

    fn execute(ctx: &ExecCtx, Written(op): Written) -> Result<(), Error> {
        match (op == ANSWER, OWED.get(ctx)?) {
            (true, Some(ticket)) => ctx.resolve(ticket, Ok(b"done".to_vec())).map(drop),
            _ => sees(ctx, None, op),
        }
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Seen>, Error> {
        Ok(SEEN.get(ctx)?.unwrap_or_default())
    }
}

impl Pending for Kiosk {
    fn named(_: &Ctx, _: Vec<u8>, _: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(Err(invalid("connect writes no op of a product's itself")))
    }

    fn sent_on(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(owes(ctx, name, op))
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(op != AT_ONCE)
    }

    fn rejoin(_: &Ctx, _: Delivery) -> Result<(), Error> {
        Err(invalid("connect waits on through awaits"))
    }

    fn withdraw(_: &Ctx, _: Delivery) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(Err(invalid("connect lets no call go")))
    }
}

fn owes(ctx: &ExecCtx, name: Vec<u8>, op: Vec<u8>) -> Result<(), Error> {
    sees(ctx, Some(name), op)?;
    OWED.put(ctx, &ctx.defer()?);
    Ok(())
}

fn sees(ctx: &ExecCtx, name: Option<Vec<u8>>, op: Vec<u8>) -> Result<(), Error> {
    let by = Seen {
        account: ctx.sender_account()?,
        program: ctx.env().sending_program().ok(),
        name,
        op,
    };
    let mut seen = SEEN.get(ctx)?.unwrap_or_default();
    seen.push(by);
    SEEN.put(ctx, &seen);
    Ok(())
}

fn with_a_kiosk() -> (MockChain, AccountNumber) {
    let mut chain = chain();
    chain.seat::<Kiosk>(KIOSK);
    let (_, agent) = connected(&chain);
    (chain, agent)
}

#[allow(deprecated)]
fn acts(chain: &MockChain, op: &[u8]) -> Vec<u8> {
    let act = Op::Act {
        token: hash(2),
        resource: RESOURCE.into(),
        target: KIOSK.into(),
        payload: op.to_vec(),
    };
    done(chain, &NODE, &act).unwrap()
}

fn seen(chain: &MockChain) -> Vec<Seen> {
    chain.query(KIOSK, &()).unwrap()
}

fn sent_on_by_connect(account: AccountNumber, name: Vec<u8>) -> Seen {
    Seen {
        account,
        program: Some(PROGRAM.into()),
        name: Some(name),
        op: LATER.to_vec(),
    }
}

#[test]
fn a_target_sees_no_program_behind_an_op_a_product_wrote() {
    let (chain, agent) = with_a_kiosk();
    sent_to(&chain, KIOSK, CALL, AT_ONCE.to_vec()).unwrap();
    acts(&chain, AT_ONCE);
    let its_own = Seen {
        account: agent,
        program: None,
        name: None,
        op: AT_ONCE.to_vec(),
    };
    assert_eq!(seen(&chain), [its_own.clone(), its_own]);
}

#[test]
fn an_op_answered_whole_is_sent_on_under_a_name_of_connects_and_its_answer_is_the_products() {
    let (chain, agent) = with_a_kiosk();
    let at_once = sent_to(&chain, KIOSK, CALL, LATER.to_vec()).unwrap();
    assert_eq!(
        (at_once, stands(&chain, 2, CALL)),
        (Vec::new(), Some(Stands::Open))
    );
    let orthory = Origin::Signed(ORTHORY.to_vec());
    chain
        .submit(orthory, KIOSK, &Written(ANSWER.to_vec()))
        .unwrap();
    assert_eq!(stands(&chain, 2, CALL), over(b"done"));
    assert_eq!(acts(&chain, LATER), b"");
    assert_eq!(
        seen(&chain),
        [
            sent_on_by_connect(agent, abi::encode(&(hash(2), CALL))),
            sent_on_by_connect(agent, abi::encode(&hash(2))),
        ]
    );
}
