//! The scheduler program's interface: a run booked for this block's end, a later height, a block time or
//! its turn in the one line of work nobody waits for, its entry and receipt.
pub mod tools;

use abi::ProgramId;
pub use abi::kernel::scheduler::{Entry, EntryId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Due { entries: Vec<Entry>, next: Option<EntryId> })]
    Due {
        height: u64,
        after: Option<EntryId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Entry(Option<Entry>))]
    Entry { id: EntryId },
    #[ask(Reply::Due { entries: Vec<Entry>, next: Option<EntryId> })]
    Waiting {
        after: Option<EntryId>,
        limit: Option<u32>,
    },
    #[ask(Reply::Line(Vec<ProgramId>))]
    Line,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Due {
        entries: Vec<Entry>,
        next: Option<EntryId>,
    },
    Entry(Option<Entry>),
    Line(Vec<ProgramId>),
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
    ScheduleAt {
        time: u64,
        target: ::program::ProgramId,
        payload: Vec<u8>,
    } = 5,
    ScheduleTold {
        when: When,
        target: ::program::ProgramId,
        payload: Vec<u8>,
        told: Vec<u8>,
    },
    /// The next page of the moves an upgrade starts; the scheduler books each itself. Any account.
    CarryOn,
    ScheduleInTurn {
        payload: Vec<u8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum When {
    Height(u64),
    Time(u64),
    /// As the asking block ends, or the next one where this one has no room left for it.
    ThisBlock,
}

/// Why a run booked with `ScheduleTold` was refused: the last field of the op its `told` begins.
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

/// Booking an op for later through the scheduler role, from an awaiting program.
pub trait Schedule {
    fn schedule<O: BorshSerialize>(
        &self,
        height: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, program::Error>>;

    fn schedule_at<O: BorshSerialize>(
        &self,
        time: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, program::Error>>;

    fn schedule_told<O: BorshSerialize>(
        &self,
        when: When,
        target: impl Into<ProgramId>,
        op: &O,
        told: Vec<u8>,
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

    fn schedule_at<O: BorshSerialize>(
        &self,
        time: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, program::Error>> {
        let schedule = Op::ScheduleAt {
            time,
            target: target.into(),
            payload: abi::encode(op),
        };
        async move {
            let scheduler = self.env().role(abi::role::SCHEDULER)?.clone();
            self.call(scheduler, &schedule).await
        }
    }

    fn schedule_told<O: BorshSerialize>(
        &self,
        when: When,
        target: impl Into<ProgramId>,
        op: &O,
        told: Vec<u8>,
    ) -> impl Future<Output = Result<EntryId, program::Error>> {
        let schedule = Op::ScheduleTold {
            when,
            target: target.into(),
            payload: abi::encode(op),
            told,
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

pub fn again_next_block(
    ctx: &program::ExecCtx,
    op: &impl BorshSerialize,
) -> Result<(), program::Error> {
    next_block(ctx, &ctx.env().program, op)
}

pub fn next_block(
    ctx: &program::ExecCtx,
    target: &program::ProgramId,
    op: &impl BorshSerialize,
) -> Result<(), program::Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let next = Op::Schedule {
        height: env.height.saturating_add(1),
        target: target.clone(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &next, program::Reply::None);
    Ok(())
}

/// Runs `op` of this program once more when its turn comes in the network's one line of work nobody
/// waits for, on a network whose scheduler role is filled.
pub fn again_in_turn(ctx: &program::ExecCtx, op: &impl BorshSerialize) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let in_turn = Op::ScheduleInTurn {
        payload: abi::encode(op),
    };
    ctx.emit(scheduler.clone(), &in_turn, program::Reply::None);
}

pub fn run_apart(ctx: &program::ExecCtx, target: ProgramId, payload: Vec<u8>) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let apart = Op::Schedule {
        height: env.height.saturating_add(1),
        target,
        payload,
    };
    ctx.emit(scheduler.clone(), &apart, program::Reply::Wanted);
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

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Schedule",
            "Cancel",
            "-",
            "-",
            "-",
            "ScheduleAt",
            "ScheduleTold",
            "CarryOn",
            "ScheduleInTurn"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(::program::abi::role::SCHEDULER);
    const RETURNS: &'static [::program::schema::Return] =
        <tools::Ops as ::program::tools::Described>::RETURNS;
}
