//! The `tasks` trait: work a program needs somebody to do, opened wherever its network keeps work.
//! The program that asks says what it is for and whose it is, keeps it open until something of its
//! own is over, hands it on, and hears how it ended.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Sealed, ask_of, filled_by, filler};
use program::{AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx};

program::within!("tasks");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The number a task has at the program that keeps it: `<program>/<number>` is its link, and the
/// address where that program announces what happens to it.
pub type TaskId = u32;

/// A task to open. The brief says all that whoever does it has to know, and each of the links is a
/// whole duck:// link of what it is about. The owner does it, told of it as the program that keeps
/// it tells anyone; nobody does where it is none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub title: String,
    pub brief: String,
    pub links: Vec<String>,
    pub owner: Option<AccountNumber>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Answers the `TaskId`.
    Open(Work) = 0,
    /// It is about this too. With `until_over` the link keeps it open instead: nobody finishes it before
    /// what the link names is over, which the link's own program is asked (`store::ends`) as somebody
    /// tries, and the link that kept it open before no longer does.
    Link {
        task: TaskId,
        link: String,
        until_over: bool,
    } = 1,
    /// It is this account's to do from now on, or nobody's.
    Assign {
        task: TaskId,
        owner: Option<AccountNumber>,
    } = 2,
    /// It is done.
    Finish { task: TaskId } = 3,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How a task stands; none where there is none of that number.
    #[ask(Reply::Stands(Option<crate::Stands>))]
    Stands { task: TaskId } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Stands(Option<Stands>) = 0,
}

/// How a task ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Over {
    Done = 0,
    /// It will not be done.
    Dropped = 1,
}

/// How a task stands: over is none while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stands {
    pub owner: Option<AccountNumber>,
    pub over: Option<Over>,
}

/// Each method acts as the account of the program that calls it.
pub trait Tasks {
    fn open(ctx: &ExecCtx, work: Work) -> Result<TaskId, Error>;

    fn link(ctx: &ExecCtx, task: TaskId, link: String, until_over: bool) -> Result<(), Error>;

    fn assign(ctx: &ExecCtx, task: TaskId, owner: Option<AccountNumber>) -> Result<(), Error>;

    fn finish(ctx: &ExecCtx, task: TaskId) -> Result<(), Error>;

    fn stands(ctx: &QueryCtx, task: TaskId) -> Result<Option<Stands>, Error>;
}

pub fn take<T: Tasks>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Open(work) => {
            let task = T::open(ctx, work)?;
            ctx.set_return_data(abi::encode(&task));
            Ok(())
        }
        Op::Link {
            task,
            link,
            until_over,
        } => T::link(ctx, task, link, until_over),
        Op::Assign { task, owner } => T::assign(ctx, task, owner),
        Op::Finish { task } => T::finish(ctx, task),
    }
}

pub fn answer<T: Tasks>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Stands { task } => T::stands(ctx, task).map(Reply::Stands),
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

/// A task at the program that keeps it, which goes on keeping it once another fills the role: a
/// number alone would name some other task there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub kept_by: ProgramId,
    pub id: TaskId,
}

impl Task {
    pub async fn open(ctx: &Ctx, work: Work) -> Result<Task, Error> {
        let kept_by = filler::<Op>(ctx)?;
        let open = Sealed::of::<Op>(&Op::Open(work));
        let id = ctx.call(kept_by.clone(), &open).await?;
        Ok(Task { kept_by, id })
    }

    pub fn stands(&self, ctx: &QueryCtx) -> Result<Option<Stands>, Error> {
        let asked = Query::Stands { task: self.id };
        let Reply::Stands(stands) = ask_of::<Op>(ctx, self.kept_by.clone(), &asked)?;
        Ok(stands)
    }

    pub async fn link(&self, ctx: &Ctx, link: String) -> Result<(), Error> {
        self.act(ctx, self.linked(link, false)).await
    }

    pub async fn keep_open(&self, ctx: &Ctx, until: String) -> Result<(), Error> {
        self.act(ctx, self.linked(until, true)).await
    }

    fn linked(&self, link: String, until_over: bool) -> Op {
        Op::Link {
            task: self.id,
            link,
            until_over,
        }
    }

    pub async fn assign(&self, ctx: &Ctx, owner: Option<AccountNumber>) -> Result<(), Error> {
        let task = self.id;
        self.act(ctx, Op::Assign { task, owner }).await
    }

    pub async fn finish(&self, ctx: &Ctx) -> Result<(), Error> {
        self.act(ctx, Op::Finish { task: self.id }).await
    }

    async fn act(&self, ctx: &Ctx, op: Op) -> Result<(), Error> {
        let asked = Sealed::of::<Op>(&op);
        ctx.call(self.kept_by.clone(), &asked).await
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
