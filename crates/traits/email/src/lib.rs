//! The `email` trait: a program has people outside the network mailed, from an address the network keeps
//! and only in words that a person of the network approved. It names the words and gives none of its own.
//! What differs from one letter to the next fills their blanks, and is sealed, with whom the letter goes
//! to, on the device where somebody typed it.
mod words;

use std::future::Future;

use awaits_role::{AwaitedCall, BringTo, Ends as _};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::within::{Sealed, ask, filler, wait};
use program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx};

pub use words::{
    BLANKS, Blank, Filled, MOST, NAME_LETTERS, NotFilled, Piece, SENDER_LETTERS, SUBJECT_LETTERS,
    TEXT_LETTERS, Unfit, WHOM_LETTERS, Wording, fits, pieces,
};

program::within!("email");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// What a letter is refused with whose words nobody approved, or somebody no longer lets go out.
pub const NOT_APPROVED: &str = "not_approved";
/// The same of one that would be more than go out in a day: the next day takes it.
pub const DAY_IS_FULL: &str = "day_is_full";

/// One letter to one person.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Letter {
    /// The address it goes from.
    pub from: String,
    /// The name its words were approved under for the program that asks.
    pub words: String,
    /// Whom it goes to and what fills the blanks, as a device sealed them in the form of a [`Sealing`].
    /// It is one letter: asked again, it goes once.
    pub sealed: Vec<u8>,
}

/// What whoever decides about an address is asked to let a program send.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub from: String,
    pub words: Wording,
    /// How many letters the program may send from that address in a day, whatever their words.
    pub a_day: u32,
    /// For whoever decides, in their language: first what the program will do, then on a line each what
    /// it is for and what is missing without it.
    pub why: String,
}

/// What a device seals a letter with, in a form that the program that sends it knows and its guide says
/// how to use.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealing {
    pub form: String,
    pub with: Vec<u8>,
}

/// Words that go out now, and how many letters more their program may send today.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Allowed {
    pub words: Wording,
    pub a_day: u32,
    pub left_today: u32,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Sends a letter for the program whose op it is, as its words stand approved. Its work ends once the
    /// letter went out, or with why it did not.
    Send(Letter) = 0,
    /// Puts words before whoever decides about the address, in a request they sign themselves. Answers the
    /// request's number; none where the same stands approved. The same words are put to them once: declined,
    /// they are asked about again only as others.
    AskToAllow(Asking) = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What a letter from this address is sealed with now; none while it sends none.
    #[ask(Reply::Sealing(Option<Sealing>))]
    Sealing { from: String } = 0,
    /// The words a program may send from an address under this name; none where nobody approved any.
    #[ask(Reply::Allowed(Option<Allowed>))]
    Allowed {
        program: ProgramId,
        from: String,
        words: String,
    } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Sealing(Option<Sealing>) = 0,
    Allowed(Option<Allowed>) = 1,
}

pub trait Email {
    fn send(ctx: &ExecCtx, letter: Letter) -> Result<(), Error>;

    fn ask_to_allow(
        ctx: &Ctx,
        asking: Asking,
    ) -> impl Future<Output = Result<Option<u64>, Error>> + 'static;

    fn sealing(ctx: &QueryCtx, from: &str) -> Result<Option<Sealing>, Error>;

    fn allowed(
        ctx: &QueryCtx,
        program: &ProgramId,
        from: &str,
        words: &str,
    ) -> Result<Option<Allowed>, Error>;
}

pub fn take<E: Email>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Send(letter) => Box::pin(std::future::ready(E::send(ctx, letter))),
        Op::AskToAllow(asking) => {
            let (asked, ctx) = (E::ask_to_allow(ctx, asking), ctx.clone());
            Box::pin(async move {
                let number = asked.await?;
                ctx.set_return_data(abi::encode(&number));
                Ok(())
            })
        }
    }
}

pub fn answer<E: Email>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Sealing { from } => E::sealing(ctx, &from).map(Reply::Sealing),
        Query::Allowed {
            program,
            from,
            words,
        } => E::allowed(ctx, &program, &from, &words).map(Reply::Allowed),
    }
}

/// Sends a letter, and has whether it went out brought to an op of the caller's own
/// (`CallBrought::to_op`), however long after. Refused, nothing was sent and nothing is brought.
pub async fn send(ctx: &Ctx, letter: Letter, tell: BringTo) -> Result<(), Error> {
    let program = filler::<Op>(ctx)?;
    let mut call = ctx.call_raw(program.clone(), Sealed::of::<Op>(&Op::Send(letter)).bytes());
    let ticket = call.ticket()?;
    ctx.hold(AwaitedCall { program, ticket }, tell)?;
    call.await.map(drop)
}

/// Asks for a yes, and waits for the number of the request; none where the words stand approved.
pub async fn ask_to_allow(ctx: &Ctx, asking: Asking) -> Result<Option<u64>, Error> {
    let answer = wait(ctx, &Op::AskToAllow(asking)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

/// Whether this program's words go out from an address now, and how many letters more today.
pub fn allowed(ctx: &QueryCtx, from: &str, words: &str) -> Result<Option<Allowed>, Error> {
    let asked = Query::Allowed {
        program: ctx.env().program.clone(),
        from: from.to_owned(),
        words: words.to_owned(),
    };
    match ask::<Op>(ctx, &asked)? {
        Reply::Allowed(allowed) => Ok(allowed),
        other => Err(program::unexpected_reply(NAME, "Allowed", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
