//! What every program asks of whichever program fills the role `scheduler`: an op of its own booked for
//! later, taken back, and read; and the helpers a program books by.
mod booking;
pub mod examples;

use ::program::{Interface, ProgramId};
pub use abi::kernel::scheduler::{Entry, EntryId};
pub use booking::{Schedule, again_in_turn, again_next_block, next_block, run_apart, run_apart_at};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Takes back what waits.
    #[tool_op(ends = at_once, description = "Only the program that scheduled the entry sends it, before it runs: take it back. A run you booked as an agent is taken back with the tool schedule_cancel.", example = crate::examples::cancel)]
    Cancel { entry: EntryId } = 1,
    /// Runs an op of a program's later, as the program that books it.
    #[tool_op(ends = later, returns = Option<EntryId>, description = "Only a program sends it, as itself, the validators' vote too: run payload as an op of program target later, in a run and with fuel of its own. when says when: height, at the end of that block, which comes after this one; time, at the end of the first block after this one whose time (milliseconds since the epoch) is that or later, so 0 is the next block; this_block, at the end of this very block, after what it booked before (the next block, where this one has no room left); in_turn, for work in many small pieces that nobody waits for, such as moving older rows. The whole network has one line for such work and each block takes one run of it, the programs taking turns, so a run of about a hundred rows that has more to do asks for its next one; a program has one place there, and what it asks for meanwhile takes the place of what it asked before. told is the start of an op of the asker's own, which it is then sent, followed by RunRefused { entry, refusal }, where the run was refused, whatever the reason; a refusal of that message is dropped, and null has nobody told. A run that pauses on another program's answer has gone through, and what follows the pause is not told. A run in turn is an op of the asker's own and tells nobody, so one with another target or with told is refused. Returns the entry's id, null for a run in turn. It ends as the run went through, was refused or was cancelled, not with what the run went on to start; in turn, at once.", example = crate::examples::book)]
    Book {
        when: When,
        target: ProgramId,
        payload: Vec<u8>,
        told: Option<Vec<u8>>,
    } = 9,
}

/// When a booked op runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum When {
    Height(u64) = 0,
    Time(u64) = 1,
    /// As the asking block ends, or the next one where this one has no room left for it.
    ThisBlock = 2,
    /// When its turn comes in the network's one line of work nobody waits for.
    InTurn = 3,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What one booking is, and why its run was refused.
    #[ask(Reply::Entry(Option<Entry>))]
    #[tool_query(description = "One entry by its id: the program that scheduled it, its height, target and payload, and its refusal once its run was refused; null once it went through or was cancelled.", example = crate::examples::entry)]
    Entry { id: EntryId } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Entry(Option<Entry>) = 1,
}

/// Why a booked run was refused: the last field of the op its `told` begins.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunRefused {
    pub entry: EntryId,
    pub refusal: abi::Refusal,
}

impl RunRefused {
    pub fn told_as<O: BorshSerialize>(op: impl FnOnce(RunRefused) -> O) -> Vec<u8> {
        let refused = RunRefused {
            entry: 0,
            refusal: abi::Refusal::new("", ""),
        };
        let unsaid = abi::encode(&refused).len();
        let mut told = abi::encode(&op(refused));
        told.truncate(told.len() - unsaid);
        told
    }
}

/// The scheduler role as its askers speak to it.
pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(abi::role::SCHEDULER);
    const BY_ROLE: bool = true;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_ask_decodes_as_no_op_of_the_roles() {
        let ran = abi::kernel::scheduler::Ask::Ran {
            entry: 1,
            receipt: abi::Receipt {
                program: "p".into(),
                outcome: abi::Outcome::Applied { output: Vec::new() },
                events: Vec::new(),
                nested: Vec::new(),
            },
        };
        assert!(abi::decode::<Op>(&abi::encode(&ran)).is_err());
    }
}
