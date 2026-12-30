//! Whom a query about relations is answered: the chain reads all; any other reader reads what
//! concerns the account identity says the query is read for, and a program asking for itself also
//! reads what its own objects tell, and at the push role each notice it carries to a phone.
use ::program::{Error, Origin, ProgramId, QueryCtx, unauthorized};
use identity_role::{Reading, ReadingAccount as _};

use crate::{AccountNumber, CARRIER, Change};

/// Whether the program at the push role asks, for itself: it wakes the phones of whom a notice is to and
/// puts what it says in the letter.
pub(crate) fn is_the_carrier(ctx: &QueryCtx) -> bool {
    let env = ctx.env();
    match (&env.origin, ctx.reads_for(), env.role(CARRIER)) {
        (Origin::Program(asking), None, Ok(carrier)) => asking == carrier,
        _ => false,
    }
}

pub(crate) struct Reader {
    reading: Reading,
    program: Option<ProgramId>,
}

impl Reader {
    pub(crate) fn asking(ctx: &QueryCtx) -> Result<Reader, Error> {
        let program = match (&ctx.env().origin, ctx.reads_for()) {
            (Origin::Program(program), None) => Some(program.clone()),
            _ => None,
        };
        Ok(Reader {
            reading: ctx.reading()?,
            program,
        })
    }

    pub(crate) fn is(&self, recipient: AccountNumber) -> bool {
        self.reading.sees(Some(recipient))
    }

    pub(crate) fn reads(&self, recipient: AccountNumber) -> Result<(), Error> {
        match self.is(recipient) {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "what account {recipient} is told is read by its own keys and its own program: you are neither. What others may know of it, the program it is about answers: of a message, conversations' Reached (whom it reaches) and Hears (what an account hears of a room)"
            ))),
        }
    }

    pub(crate) fn reads_told(&self, ctx: &QueryCtx, to: AccountNumber) -> Result<(), Error> {
        match is_the_carrier(ctx) {
            true => Ok(()),
            false => self.reads(to),
        }
    }

    pub(crate) fn holds(&self, ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
        match (&self.program, &self.reading) {
            (_, Reading::Chain) => Ok(true),
            (Some(asking), _) => ctx.same_program(asking, program),
            (None, _) => Ok(false),
        }
    }

    pub(crate) fn sees(&self, ctx: &QueryCtx, change: &Change) -> Result<bool, Error> {
        match self.is(change.recipient) {
            true => Ok(true),
            false => self.holds(ctx, &change.source.program),
        }
    }

    pub(crate) fn reads_notice(&self, ctx: &QueryCtx, change: &Change) -> Result<(), Error> {
        match is_the_carrier(ctx) {
            true => Ok(()),
            false => self.reads_change(ctx, change),
        }
    }

    pub(crate) fn reads_change(&self, ctx: &QueryCtx, change: &Change) -> Result<(), Error> {
        match self.sees(ctx, change)? {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "change {} is read by its recipient and by the program whose object it is about: you are neither, so ask that program about the object itself",
                change.seq
            ))),
        }
    }
}
