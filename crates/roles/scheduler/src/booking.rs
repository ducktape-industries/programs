//! How a program books: from an awaiting one ([`Schedule`]), and with nothing to wait for.
use ::program::{Ctx, Error, ExecCtx, ProgramId, Reply};
use borsh::BorshSerialize;

use crate::{EntryId, Op, When};

/// Booking an op for later through the scheduler role, from an awaiting program.
pub trait Schedule {
    fn schedule<O: BorshSerialize>(
        &self,
        height: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, Error>>;

    fn schedule_at<O: BorshSerialize>(
        &self,
        time: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, Error>>;

    fn schedule_told<O: BorshSerialize>(
        &self,
        when: When,
        target: impl Into<ProgramId>,
        op: &O,
        told: Vec<u8>,
    ) -> impl Future<Output = Result<EntryId, Error>>;

    fn cancel(&self, entry: EntryId) -> impl Future<Output = Result<(), Error>>;
}

fn booked(when: When, target: ProgramId, op: &impl BorshSerialize, told: Option<Vec<u8>>) -> Op {
    Op::Book {
        when,
        target,
        payload: abi::encode(op),
        told,
    }
}

async fn booking(ctx: &Ctx, op: Op) -> Result<EntryId, Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let id: Option<EntryId> = ctx.call(scheduler, &op).await?;
    id.ok_or_else(|| {
        ::program::invalid("a run in turn has no entry: ask for it with again_in_turn")
    })
}

impl Schedule for Ctx {
    fn schedule<O: BorshSerialize>(
        &self,
        height: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, Error>> {
        booking(self, booked(When::Height(height), target.into(), op, None))
    }

    fn schedule_at<O: BorshSerialize>(
        &self,
        time: u64,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> impl Future<Output = Result<EntryId, Error>> {
        booking(self, booked(When::Time(time), target.into(), op, None))
    }

    fn schedule_told<O: BorshSerialize>(
        &self,
        when: When,
        target: impl Into<ProgramId>,
        op: &O,
        told: Vec<u8>,
    ) -> impl Future<Output = Result<EntryId, Error>> {
        booking(self, booked(when, target.into(), op, Some(told)))
    }

    async fn cancel(&self, entry: EntryId) -> Result<(), Error> {
        let scheduler = self.env().role(abi::role::SCHEDULER)?.clone();
        self.call(scheduler, &Op::Cancel { entry }).await
    }
}

pub fn again_next_block(ctx: &ExecCtx, op: &impl BorshSerialize) -> Result<(), Error> {
    next_block(ctx, &ctx.env().program, op)
}

pub fn next_block(
    ctx: &ExecCtx,
    target: &ProgramId,
    op: &impl BorshSerialize,
) -> Result<(), Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let next = When::Height(env.height.saturating_add(1));
    ctx.emit(
        scheduler,
        &booked(next, target.clone(), op, None),
        Reply::None,
    );
    Ok(())
}

/// Runs `op` of this program once more when its turn comes in the network's one line of work nobody
/// waits for, on a network whose scheduler role is filled.
pub fn again_in_turn(ctx: &ExecCtx, op: &impl BorshSerialize) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let in_turn = booked(When::InTurn, env.program.clone(), op, None);
    ctx.emit(scheduler.clone(), &in_turn, Reply::None);
}

pub fn run_apart(ctx: &ExecCtx, target: ProgramId, payload: Vec<u8>) {
    let next = When::Height(ctx.env().height.saturating_add(1));
    run_apart_at(ctx, next, target, payload);
}

pub fn run_apart_at(ctx: &ExecCtx, when: When, target: ProgramId, payload: Vec<u8>) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    let apart = Op::Book {
        when,
        target,
        payload,
        told: None,
    };
    ctx.emit(scheduler.clone(), &apart, Reply::Wanted);
}
