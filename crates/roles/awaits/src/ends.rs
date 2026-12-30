//! What a program built with the SDK says of the calls it takes and the calls it makes: that an end
//! comes later, that it has come, and that it wants the end of a call of its own.
use borsh::BorshSerialize;
use program::ends::When;
use program::{Cause, Error, ExecCtx, QueryCtx, Reply};

use crate::{Awaited, AwaitedCall, BringTo, GoesOnAs, Op, OpenCall, Ticket, WorkEnd, ask};

/// What an op whose work may end later comes back with.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use = "the caller hears nothing of it until it is given to `Ends::ending`"]
pub enum Ending {
    /// Its answer already is the end.
    Now,
    /// The end comes later, under the name the program gives the work.
    Later {
        work: Vec<u8>,
        about: Option<String>,
    },
}

impl Ending {
    pub fn later(work: &impl BorshSerialize, about: impl Into<Option<String>>) -> Ending {
        Ending::Later {
            work: abi::encode(work),
            about: about.into(),
        }
    }
}

/// What a program says of its calls. awaits' refusal of any of it undoes the op that said it.
pub trait Ends {
    const SAID: Reply = Reply::None;

    fn frame(&self) -> &ExecCtx;

    fn ending(&self, ending: Ending) -> Result<(), Error> {
        self.frame().note_ending(match ending {
            Ending::Now => When::AtOnce,
            Ending::Later { .. } => When::Later,
        });
        let (Ending::Later { work, about }, Some(ticket)) = (ending, self.called_as()) else {
            return Ok(());
        };
        let later = Op::Later {
            ticket,
            work,
            about,
        };
        self.tell(&later)
    }

    fn ending_with(&self, ticket: Ticket, work: &impl BorshSerialize) -> Result<(), Error> {
        let ending = match self.ends_later(ticket)? {
            Some(later) => Ending::later(work, later.about),
            None => Ending::Now,
        };
        self.ending(ending)
    }

    fn end(&self, work: &impl BorshSerialize, outcome: WorkEnd) -> Result<(), Error> {
        let work = abi::encode(work);
        self.tell(&Op::End { work, outcome })
    }

    fn hold(&self, call: AwaitedCall, to: BringTo) -> Result<(), Error> {
        self.tell(&Op::Hold { call, to })
    }

    fn ends_later(&self, ticket: Ticket) -> Result<Option<GoesOnAs>, Error> {
        let open = waiting(self.frame(), Awaited::Call(ticket))?;
        Ok(open.and_then(|call| call.later))
    }

    fn awaited(&self, work: &impl BorshSerialize) -> Result<bool, Error> {
        let on = Awaited::Work {
            target: self.frame().env().program.clone(),
            work: abi::encode(work),
        };
        Ok(waiting(self.frame(), on)?.is_some())
    }

    fn called_as(&self) -> Option<Ticket> {
        match self.frame().env().cause {
            Cause::Call { ticket } => Some(ticket),
            _ => None,
        }
    }

    fn tell(&self, op: &Op) -> Result<(), Error> {
        let frame = self.frame();
        let awaits = frame.env().role(abi::role::AWAITS)?.clone();
        frame.emit(awaits, op, Self::SAID);
        Ok(())
    }
}

/// The call that waits on something, none where nothing does.
pub fn waiting(ctx: &QueryCtx, on: Awaited) -> Result<Option<OpenCall>, Error> {
    let Some(open) = ctx.ask_role(ask::Waiting { on })? else {
        return Ok(None);
    };
    let read = open.read();
    let read = read.ok_or_else(|| program::unexpected_reply("awaits", "Waiting", &open))?;
    Ok(Some(read))
}

impl Ends for ExecCtx {
    fn frame(&self) -> &ExecCtx {
        self
    }
}

/// The same said by a program a network mends itself with, whose op stands whatever awaits makes of
/// it: a refusal comes back to its `reply`, which takes it.
pub struct Unhindered<'a>(pub &'a ExecCtx);

impl Ends for Unhindered<'_> {
    const SAID: Reply = Reply::Wanted;

    fn frame(&self) -> &ExecCtx {
        self.0
    }
}
