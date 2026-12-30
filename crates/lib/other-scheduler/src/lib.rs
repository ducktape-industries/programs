//! A second program in the role `scheduler`, for tests: it keeps each booking as one row, numbers them
//! downwards, and gives a run in turn a block of its own as it is asked for, with no line kept. It shares
//! nothing with the scheduler program but the role, and has no op or query beside it.
use abi::{Receipt, kernel};
use awaits_role::{Ending, Ends as _, Unhindered, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Table;
use program::tools::Tools;
use program::{
    Error, ExecCtx, MessageId, Outcome, Program, ProgramId, QueryCtx, invalid, not_found,
    unauthorized, wrong_state,
};
use scheduler_role::{Entry, EntryId, Op, Query, Reply, RunRefused, When};
use std::cmp::Reverse;
use store::{Item, Map};

const BOOKED: Map<EntryId, Booking> = Map::new("booked/");
const LAST: Item<EntryId> = Item::new("last");

const FIRST: EntryId = 1 << 40;
const PAGE: usize = 64;

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Booking {
    entry: Entry,
    time: u64,
    in_turn: bool,
    told: Option<Vec<u8>>,
    called: bool,
}

impl Booking {
    fn waits(&self) -> bool {
        self.entry.receipt.is_none()
    }
}

pub struct Diary;

impl Program for Diary {
    const NAME: &'static str = "diary";
    const FILLS: &'static [&'static str] = &[abi::role::SCHEDULER];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[BOOKED.table(), LAST.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Book {
                when: When::InTurn,
                target,
                payload,
                told,
            } => in_turn(ctx, target, payload, told),
            Op::Book {
                when,
                target,
                payload,
                told,
            } => book(ctx, when, target, payload, told),
            Op::Cancel { entry } => cancel(ctx, entry),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        for mut one in all(ctx)? {
            let entry = &mut one.entry;
            for named in [&mut entry.scheduler, &mut entry.target] {
                if named == from {
                    *named = to.to_owned();
                }
            }
            BOOKED.put(ctx, &one.entry.id, &one);
        }
        Ok(())
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Scheduler(kernel::scheduler::Ask::Ran { entry, receipt }) => {
                ran(ctx, entry, receipt)
            }
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let reply = match read {
            kernel::Read::Scheduler(kernel::scheduler::Read::Due {
                height,
                after,
                limit,
            }) => due(ctx, height, after, limit)?,
            kernel::Read::Scheduler(kernel::scheduler::Read::Entry { id }) => {
                kernel::scheduler::Reply::Entry(entry(ctx, id)?)
            }
            other => return Err(program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Entry { id } => Ok(Reply::Entry(entry(ctx, id)?)),
        }
    }
}

fn all(ctx: &QueryCtx) -> Result<Vec<Booking>, Error> {
    let rows = BOOKED.scan(ctx, BOOKED.prefix_of(&()))?;
    Ok(rows.into_iter().map(|(_, one)| one).collect())
}

fn entry(ctx: &QueryCtx, id: EntryId) -> Result<Option<Entry>, Error> {
    Ok(BOOKED.get(ctx, &id)?.map(|one| one.entry))
}

fn kept(ctx: &QueryCtx, id: EntryId) -> Result<Booking, Error> {
    let one = BOOKED.get(ctx, &id)?;
    one.ok_or_else(|| not_found(format!("nothing is booked as {id}")))
}

fn write(
    ctx: &ExecCtx,
    height: u64,
    scheduler: ProgramId,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<Booking, Error> {
    let id = LAST.get(ctx)?.unwrap_or(FIRST) - 1;
    LAST.put(ctx, &id);
    let one = Booking {
        entry: Entry {
            id,
            scheduler,
            height,
            target,
            payload,
            receipt: None,
        },
        time: 0,
        in_turn: false,
        told: None,
        called: false,
    };
    BOOKED.put(ctx, &id, &one);
    Ok(one)
}

fn book(
    ctx: &ExecCtx,
    when: When,
    target: ProgramId,
    payload: Vec<u8>,
    told: Option<Vec<u8>>,
) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let now = ctx.env().height;
    let (height, time) = match when {
        When::Height(height) if height <= now => {
            return Err(invalid(format!("block {height} is over or running")));
        }
        When::Height(height) => (height, 0),
        When::Time(time) => (now + 1, time),
        When::ThisBlock | When::InTurn => (now, 0),
    };
    let one = Booking {
        time,
        told,
        called: Unhindered(ctx).called_as().is_some(),
        ..write(ctx, height, by, target, payload)?
    };
    let id = one.entry.id;
    BOOKED.put(ctx, &id, &one);
    ctx.set_return_data(abi::encode(&Some(id)));
    Unhindered(ctx).ending(Ending::later(&id, None))
}

/// A block of its own for each run: the one after the last that is given away.
fn in_turn(
    ctx: &ExecCtx,
    target: ProgramId,
    payload: Vec<u8>,
    told: Option<Vec<u8>>,
) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let its_own = target == by && told.is_none();
    if !its_own {
        return Err(invalid("a run in turn is the asker's own and tells nobody"));
    }
    let now = ctx.env().height;
    let mut given = all(ctx)?;
    given.retain(|one| one.in_turn && one.waits());
    let stands = given
        .iter()
        .find(|one| one.entry.scheduler == by && one.entry.height > now);
    let one = match stands {
        Some(stands) => {
            let mut stands = stands.clone();
            stands.entry.payload = payload;
            stands
        }
        None => {
            let last = given.iter().map(|one| one.entry.height).max();
            let height = last.unwrap_or(now).max(now) + 1;
            let in_turn = true;
            Booking {
                in_turn,
                ..write(ctx, height, by.clone(), by, payload)?
            }
        }
    };
    BOOKED.put(ctx, &one.entry.id, &one);
    ctx.set_return_data(abi::encode(&None::<EntryId>));
    Unhindered(ctx).ending(Ending::Now)
}

fn cancel(ctx: &ExecCtx, id: EntryId) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let one = kept(ctx, id)?;
    let theirs = one.entry.scheduler == by;
    if !theirs {
        return Err(unauthorized(format!("{by} booked nothing as {id}")));
    }
    if !one.waits() {
        return Err(wrong_state(format!("{id} ran and was refused")));
    }
    BOOKED.remove(ctx, &id);
    over(ctx, &one, WorkEnd::withdrawn("the booking was taken back"))
}

fn over(ctx: &ExecCtx, one: &Booking, outcome: WorkEnd) -> Result<(), Error> {
    match one.called {
        true => Unhindered(ctx).end(&one.entry.id, outcome),
        false => Ok(()),
    }
}

fn ran(ctx: &ExecCtx, id: EntryId, receipt: Receipt) -> Result<(), Error> {
    ctx.env().kernel()?;
    let mut one = kept(ctx, id)?;
    if !one.waits() {
        return Err(wrong_state(format!("{id} ran already")));
    }
    let abi::Outcome::Rejected(refusal) = receipt.outcome.clone() else {
        BOOKED.remove(ctx, &id);
        return over(ctx, &one, WorkEnd::done("the booked run went through"));
    };
    let said = refusal.sentence.clone();
    if let Some(told) = one.told.take() {
        let refused = RunRefused { entry: id, refusal };
        let heard = [told, abi::encode(&refused)].concat();
        let env = ctx.env();
        let hears = one.entry.scheduler.clone();
        write(ctx, env.height, env.program.clone(), hears, heard)?;
    }
    one.entry.receipt = Some(receipt);
    BOOKED.put(ctx, &id, &one);
    over(ctx, &one, WorkEnd::failed(said))
}

/// A page after a booking that ran, or was taken back, starts over: what stood before it has run too.
fn due(
    ctx: &QueryCtx,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> Result<kernel::scheduler::Reply, Error> {
    let now = ctx.env().time;
    let mut due = all(ctx)?;
    due.retain(|one| one.waits() && one.entry.height <= height && one.time <= now);
    due.sort_by_key(|one| (one.entry.height, Reverse(one.entry.id)));
    let after = after.and_then(|after| due.iter().position(|one| one.entry.id == after));
    let from = after.map_or(0, |at| at + 1);
    let limit = limit.map_or(PAGE, |limit| limit as usize);
    let page = due.into_iter().skip(from).take(limit);
    let entries: Vec<Entry> = page.map(|one| one.entry).collect();
    let full = entries.len() == limit;
    let next = entries.last().filter(|_| full).map(|entry| entry.id);
    Ok(kernel::scheduler::Reply::Due { entries, next })
}

#[cfg(test)]
mod tests;
