//! The `calendar` trait: on which days a thing stands. The screen of a thing, such as a task or a page, shows
//! by when it is due and which meetings are about it, and opens the form that puts it on a day, whichever
//! program keeps the network's calendar. So a thing needs no date of its own.
pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};
pub use store::standings::{Stage, Tone};

program::within!("calendar");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to a program by this trait: what is on a day is changed on the screen a link of it
/// opens.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// How many days one thing is answered with.
pub const AT_MOST: usize = 10;

/// Something of the calendar that a thing stands in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Day {
    /// What opens it on the calendar's screen, such as `@ducktape-industries/calendar/7/1/12`.
    pub address: String,
    pub title: String,
    /// `2027-02-04 15:00`, or `2027-02-04` for whole days, on `zone`'s clock.
    pub starts: String,
    /// The zone it is kept in, such as `Pacific/Auckland`. None for whole days, which are the same date
    /// everywhere. A reader's clock may be another by then, so whoever knows no zones says this one.
    pub zone: Option<String>,
    /// When it begins and is over (Unix ms).
    pub from: u64,
    pub to: u64,
    /// How far it is, where the thing is due by then rather than talked about.
    pub due: Option<Open<Stage>>,
    /// It isn't about the thing itself but comes after the day the thing is due.
    pub comes_after: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Days {
    /// `AT_MOST` of them, in this order: by when it is due and nobody marked done, the earliest first;
    /// what is about it from today on, the next first; what comes after a day it is due. Where there is
    /// room, what is past or done, the latest first.
    pub days: Vec<Open<Day>>,
    /// There are more.
    pub more: bool,
    /// What opens the calendar's form with the thing in it.
    pub begin: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// On which days each thing stands, in the order asked, by the `duck://` link that opens it. What
    /// `reader` may not see of the calendar is left out.
    #[ask(Reply::On(Vec<Open<Days>>))]
    On {
        things: Vec<String>,
        reader: Option<AccountNumber>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    On(Vec<Open<Days>>) = 0,
}

pub trait Calendar {
    fn on(
        ctx: &QueryCtx,
        things: Vec<String>,
        reader: Option<AccountNumber>,
    ) -> Result<Vec<Open<Days>>, Error>;
}

pub fn take<C: Calendar>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<C: Calendar>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::On { things, reader } => C::on(ctx, things, reader).map(Reply::On),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
