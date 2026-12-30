//! The `pending` trait: an answer that takes more than a block, named by whoever waits for it, and
//! taken up again or let go by that name. It is asked of whichever program the call went to, so a
//! program that sends another's op on for an agent ends it without knowing what the op says. `SentOn`
//! says that the op is somebody else's words, so nothing in it has a say over the asker. A program
//! that takes a call up again awaits it; one that lets a call go may send the withdrawal and not wait.
pub mod stream;

use std::future::Future;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::implements::Taken as _;
use program::within::{Sealed, ask_of};
use program::{Ctx, Error, ProgramId, QueryCtx, code};

program::within!("pending", of_an_address);

/// Why a call ended without its answer: its requester withdrew it.
pub const WITHDRAWN: &str = "queue_withdrawn";
/// Why a call ended without its answer: the node that had it let it go.
pub const NODE_LOST: &str = "queue_node_lost";
/// What the run that waited before is told once a later one took the call up.
pub const REJOINED: &str = "queue_rejoined";
/// Why a stream ended before its last event.
pub const CUT: &str = "queue_stream_cut";

/// How a call is answered, which is also the name its requester has for it: no two open calls of one
/// requester are delivered alike.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Delivery {
    Whole,
    /// Each `Event` is sent as an op of the requester's own, its bytes up to that event.
    Events {
        deliver: Vec<u8>,
    },
    /// The same, with the events that came together as one list.
    Batches {
        deliver: Vec<u8>,
    },
    /// Answered whole, under a name its requester withdraws it by.
    Named {
        name: Vec<u8>,
    },
}

impl Delivery {
    pub fn whole(&self) -> bool {
        matches!(self, Delivery::Whole | Delivery::Named { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Event {
    pub id: u64,
    pub seq: u64,
    pub data: Vec<u8>,
}

impl Event {
    pub fn payload(&self, deliver: &[u8]) -> Vec<u8> {
        let mut payload = deliver.to_vec();
        payload.extend(abi::encode(self));
        payload
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Run `op`, one of the program's own that waits for its answer (`Names`), as `Delivery::Named`.
    Named { name: Vec<u8>, op: Vec<u8> } = 0,
    /// Wait on the open call so delivered, from a run after the one that asked it. That one is told
    /// `REJOINED`, and a call that is over is `NOT_FOUND`.
    Rejoin { delivery: Delivery } = 1,
    /// End the open call so delivered, whose waiter is told `WITHDRAWN`. One that is over is
    /// `NOT_FOUND`.
    Withdraw { delivery: Delivery } = 2,
    /// `Named` for an op somebody else wrote, which its asker only sends on: the answer is all its
    /// asker gets, and whatever else the op would have sent or asked of its asker is left out.
    SentOn { name: Vec<u8>, op: Vec<u8> } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether these bytes are an op that is answered whole once some work outside a block is over,
    /// so `Named` takes it.
    Names { op: Vec<u8> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Names(bool) = 0,
}

/// A call answered through `take` goes on past its block, so each of these takes the run's `Ctx`.
pub trait Pending {
    /// Left as it is by a program none of whose ops are answered whole.
    fn named(
        ctx: &Ctx,
        _name: Vec<u8>,
        _op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let program = ctx.env().program.clone();
        std::future::ready(Err(Error::new(
            code::UNSUPPORTED,
            format!("no op of {program} is answered under a name"),
        )))
    }

    /// Left as it is by a program whose ops have nothing sent or asked of their asker but the answer.
    fn sent_on(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        Self::named(ctx, name, op)
    }

    fn names(_ctx: &QueryCtx, _op: &[u8]) -> Result<bool, Error> {
        Ok(false)
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error>;

    fn withdraw(ctx: &Ctx, delivery: Delivery)
    -> impl Future<Output = Result<(), Error>> + 'static;
}

pub fn take<T: Pending>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Named { name, op } => Box::pin(T::named(ctx, name, op)),
        Op::SentOn { name, op } => Box::pin(T::sent_on(ctx, name, op)),
        Op::Rejoin { delivery } => T::rejoin(ctx, delivery).root(),
        Op::Withdraw { delivery } => Box::pin(T::withdraw(ctx, delivery)),
    }
}

pub fn answer<T: Pending>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Names { op } => T::names(ctx, &op).map(Reply::Names),
    }
}

/// The op that runs `op` under `name`, or nothing where `program` answers it in its own block, was
/// built before the trait or refuses the question: then `op` is sent as it is, and what it is
/// refused for is its own to say.
pub fn named(ctx: &QueryCtx, program: &ProgramId, name: Vec<u8>, op: &[u8]) -> Option<Sealed> {
    names(ctx, program, op).then(|| {
        let op = op.to_vec();
        Sealed::of::<Op>(&Op::Named { name, op })
    })
}

/// `named` for an op somebody other than the asker wrote. A program built before `SentOn` refuses it,
/// since it would take the op for the asker's own words.
pub fn sent_on(ctx: &QueryCtx, program: &ProgramId, name: Vec<u8>, op: &[u8]) -> Option<Sealed> {
    names(ctx, program, op).then(|| {
        let op = op.to_vec();
        Sealed::of::<Op>(&Op::SentOn { name, op })
    })
}

fn names(ctx: &QueryCtx, program: &ProgramId, op: &[u8]) -> bool {
    let asked = Query::Names { op: op.to_vec() };
    let answer = ask_of::<Op>(ctx, program.clone(), &asked);
    answer.is_ok_and(|Reply::Names(names)| names)
}

pub fn rejoining(delivery: Delivery) -> Sealed {
    Sealed::of::<Op>(&Op::Rejoin { delivery })
}

pub fn withdrawal(delivery: Delivery) -> Sealed {
    Sealed::of::<Op>(&Op::Withdraw { delivery })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
