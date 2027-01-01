//! The `dated` trait: the things of a program that have a date. Whoever shows days, such as a calendar,
//! asks every program that speaks it, so what another program keeps stands beside the calendar's own events
//! without either knowing the other. A program answers a date as it keeps it, and which moment that is, and
//! which days a rule comes to, is worked out by whoever asks.
pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
pub use store::standings::Stage;
pub use store::{PageRequest, PageRows};

program::within!("dated", of_an_address);

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to a program by this trait: a date is moved by an op of the program's own
/// (`Moves`), under its own rules.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// Things of a program that people turn on and off together: a column of dates, a public calendar, what
/// agents booked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct List {
    /// The rest of the link that opens it. Its program answers for it by the same path.
    pub path: Vec<String>,
    pub name: String,
    /// Each thing in it is somebody's (`Dated::whose`), so it stands wherever those are asked for, and
    /// nobody has to choose it.
    pub is_somebodys: bool,
}

/// Something that takes place, or is due, as its program keeps it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Dated {
    /// The rest of the link that opens it.
    pub path: Vec<String>,
    pub title: String,
    /// `2027-02-04 15:00`, or `2027-02-04` for whole days.
    pub starts: String,
    /// As `starts`, of whole days the last one. None for what takes no time of its own.
    pub ends: Option<String>,
    /// Whose clock that is, such as `Pacific/Auckland` or `UTC`. None for whole days, which are the same
    /// date everywhere.
    pub zone: Option<String>,
    /// The rule it takes place again by, as calendars write it (RFC 5545): `FREQ=WEEKLY;BYDAY=TH`.
    pub repeats: Option<String>,
    /// The starts that the rule names and that it doesn't take place at: called off, or moved, in which
    /// case the moved one is answered as a thing of its own.
    pub left_out: Vec<String>,
    /// The reader may move it: `Moves` answers the op.
    pub moves: bool,
    /// Whose it is, where its list is somebody's.
    pub whose: Vec<AccountNumber>,
    /// How far it is, where it has to be done by its date: `Over` with its program's word, which may be
    /// that it was dropped.
    pub due: Option<Open<Stage>>,
}

impl Dated {
    /// Something on a date or at a clock, with nothing else to say of it.
    pub fn at(path: Vec<String>, title: String, starts: String, zone: Option<String>) -> Dated {
        Dated {
            path,
            title,
            starts,
            ends: None,
            zone,
            repeats: None,
            left_out: Vec::new(),
            moves: false,
            whose: Vec::new(),
            due: None,
        }
    }
}

/// What a program makes of an address somebody pasted where they wanted a calendar.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Taken {
    /// It can't read it.
    No = 0,
    /// It brings the list that is there here once the reader sends it this op of its own.
    ByOp(Vec<u8>) = 1,
    /// The list is here, by its path. `silent` says why nothing of it was read yet, where that is so, and
    /// `lets_go` is its op by which the reader has it brought no more, where they may.
    Here {
        path: Vec<String>,
        silent: Option<String>,
        lets_go: Option<Vec<u8>>,
    } = 2,
    /// It reads such an address, and doesn't take this one, for this reason.
    Not(String) = 3,
}

/// The days that are asked for, both of them in it: `2027-02-04`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Days {
    pub from: String,
    pub to: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The lists that `reader` may see.
    #[ask(Reply::Lists(PageRows<Open<List>>))]
    Lists {
        reader: Option<AccountNumber>,
        page: PageRequest,
    } = 0,
    /// What of a list takes place on those days, by the date it is kept under whatever its zone. One that
    /// repeats is there where any of its times may be. It may answer more than those days and never less,
    /// which it refuses to say instead. Of a list that is somebody's, what is theirs whom `of` names.
    #[ask(Reply::Between(PageRows<Open<Dated>>))]
    Between {
        list: Vec<String>,
        days: Days,
        of: Vec<AccountNumber>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    } = 1,
    /// The program's own op, as its bytes, by which `reader` moves a thing there. `ends` is None where it
    /// has none. None where it can't be moved, or not by them.
    #[ask(Reply::Moves(Option<Vec<u8>>))]
    Moves {
        path: Vec<String>,
        starts: String,
        ends: Option<String>,
        reader: AccountNumber,
    } = 2,
    /// What the program makes of words that `reader` pasted, such as the address of a calendar elsewhere,
    /// whose dates a program brings here and then has a list of.
    #[ask(Reply::Takes(Taken))]
    Takes {
        words: String,
        reader: AccountNumber,
    } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Lists(PageRows<Open<List>>) = 0,
    Between(PageRows<Open<Dated>>) = 1,
    Moves(Option<Vec<u8>>) = 2,
    Takes(Taken) = 3,
}

pub trait HasDates {
    fn lists(
        ctx: &QueryCtx,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<List>>, Error>;

    fn between(
        ctx: &QueryCtx,
        list: Vec<String>,
        days: Days,
        of: Vec<AccountNumber>,
        reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Dated>>, Error>;

    /// One whose dates nobody moves here has no such op.
    fn moves(
        _: &QueryCtx,
        _path: Vec<String>,
        _starts: String,
        _ends: Option<String>,
        _reader: AccountNumber,
    ) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }

    /// One that brings nothing here from elsewhere reads no such address.
    fn takes(_: &QueryCtx, _words: String, _reader: AccountNumber) -> Result<Taken, Error> {
        Ok(Taken::No)
    }
}

pub fn take<P: HasDates>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<P: HasDates>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Lists { reader, page } => P::lists(ctx, reader, page).map(Reply::Lists),
        Query::Between {
            list,
            days,
            of,
            reader,
            page,
        } => P::between(ctx, list, days, of, reader, page).map(Reply::Between),
        Query::Moves {
            path,
            starts,
            ends,
            reader,
        } => P::moves(ctx, path, starts, ends, reader).map(Reply::Moves),
        Query::Takes { words, reader } => P::takes(ctx, words, reader).map(Reply::Takes),
    }
}

/// The lists a program has for `reader`.
pub fn lists_of(
    ctx: &QueryCtx,
    program: &ProgramId,
    reader: Option<AccountNumber>,
    page: PageRequest,
) -> Result<PageRows<Open<List>>, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Lists { reader, page })? {
        Reply::Lists(lists) => Ok(lists),
        other => Err(unexpected_reply(program, "Lists", &other)),
    }
}

/// What a program answers to `Between`.
pub fn between(
    ctx: &QueryCtx,
    program: &ProgramId,
    asked: &Query,
) -> Result<PageRows<Open<Dated>>, Error> {
    match ask_of::<Op>(ctx, program.clone(), asked)? {
        Reply::Between(dated) => Ok(dated),
        other => Err(unexpected_reply(program, "Between", &other)),
    }
}

/// What a program makes of what `reader` pasted.
pub fn takes(
    ctx: &QueryCtx,
    program: &ProgramId,
    words: &str,
    reader: AccountNumber,
) -> Result<Taken, Error> {
    let asked = Query::Takes {
        words: words.to_owned(),
        reader,
    };
    match ask_of::<Op>(ctx, program.clone(), &asked)? {
        Reply::Takes(taken) => Ok(taken),
        other => Err(unexpected_reply(program, "Takes", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
