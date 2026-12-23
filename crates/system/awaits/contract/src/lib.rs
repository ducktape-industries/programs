//! The awaits program's interface: the tickets parked frames wait on and how they are answered.
pub mod tools;

use abi::ProgramId;
pub use abi::kernel::awaits::{Answer, Call, FrameId, Ticket, TicketRow, cancelled};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Ticket(Option<TicketRow>))]
    Ticket { ticket: crate::Ticket },
    #[ask(Reply::Tickets(Vec<TicketRow>))]
    Owed {
        target: ProgramId,
        after: Option<crate::Ticket>,
        limit: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Ticket(Option<TicketRow>),
    Tickets(Vec<TicketRow>),
}

pub const PROGRAM: &str = "awaits";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Resolve {
        ticket: Ticket,
        answer: Answer,
    } = 1,
    Migrate {
        height: u64,
        first: Option<Ticket>,
        last: Option<Ticket>,
    } = 3,
    Stopped {
        program: ProgramId,
    } = 4,
}

/// Answering a deferred call: the ticket's answer, sent to the awaits role.
pub trait Resolve {
    fn resolve(
        &self,
        ticket: Ticket,
        answer: Result<Vec<u8>, program::Error>,
    ) -> Result<program::MessageId, program::Error>;
}

impl Resolve for program::ExecCtx {
    fn resolve(
        &self,
        ticket: Ticket,
        answer: Result<Vec<u8>, program::Error>,
    ) -> Result<program::MessageId, program::Error> {
        let answer = answer.map_err(program::kernel::refusal_from);
        let awaits = self.env().role(abi::role::AWAITS)?.clone();
        Ok(self.emit(
            awaits,
            &Op::Resolve { ticket, answer },
            program::Reply::None,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_asks_decode_as_no_op_of_awaitss() {
        let park = abi::kernel::awaits::Ask::Park {
            frame: 1,
            program: "p".into(),
            calls: Vec::new(),
        };
        let close = abi::kernel::awaits::Ask::Close { frame: 1 };
        for ask in [park, close] {
            assert!(abi::decode::<Op>(&abi::encode(&ask)).is_err(), "{ask:?}");
        }
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["-", "Resolve", "-", "Migrate", "Stopped"]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::AWAITS);
}
