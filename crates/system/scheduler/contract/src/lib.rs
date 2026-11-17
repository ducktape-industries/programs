//! The scheduler program's interface: a run booked for a later height, its entry and receipt.
pub mod tools;
pub use abi::kernel::scheduler::{Entry, EntryId};

use abi::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Query {
    Due {
        height: u64,
        after: Option<EntryId>,
        limit: Option<u32>,
    },
    Entry {
        id: EntryId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Due {
        entries: Vec<Entry>,
        next: Option<EntryId>,
    },
    Entry(Option<Entry>),
}

pub const PROGRAM: &str = "scheduler";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Schedule {
        height: u64,
        target: ::program::ProgramId,
        payload: Vec<u8>,
    },
    Cancel {
        entry: EntryId,
    },
    Migrate {
        height: u64,
        first: Option<(u64, EntryId)>,
        last: Option<(u64, EntryId)>,
    } = 3,
    Index {
        limit: u64,
    },
}

/// Booking an op for a later height through the scheduler role, from an awaiting program.
pub trait Schedule {
    fn schedule<O: BorshSerialize>(
        &self,
        height: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, program::Error>>;

    fn cancel(&self, entry: EntryId) -> impl Future<Output = Result<(), program::Error>>;
}

impl Schedule for program::Ctx {
    fn schedule<O: BorshSerialize>(
        &self,
        height: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, program::Error>> {
        let schedule = Op::Schedule {
            height,
            target: target.into(),
            payload: abi::encode(op),
        };
        async move {
            let scheduler = self.env().role(abi::role::SCHEDULER)?.clone();
            self.call(scheduler, &schedule).await
        }
    }

    async fn cancel(&self, entry: EntryId) -> Result<(), program::Error> {
        let scheduler = self.env().role(abi::role::SCHEDULER)?.clone();
        self.call(scheduler, &Op::Cancel { entry }).await
    }
}

#[cfg(test)]
mod tests {
    use super::Op;

    #[test]
    fn the_kernels_own_ask_decodes_as_no_op_of_the_schedulers() {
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
