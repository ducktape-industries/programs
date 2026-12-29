//! The `subscriptions` trait: a program says what happened at its own addresses, and another asks to
//! be told of what happens at an address, whichever program that address is of. Who asks implements
//! the `subscriber` trait, by which it is told.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Within, ask, call, call_of, filled_by, wanted_of};
use program::{Error, ExecCtx, MessageId, ProgramId, QueryCtx};

program::within!("subscriptions");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Announced {
    pub addresses: Vec<String>,
    pub kind: String,
    pub by: Option<AccountNumber>,
    pub text: String,
    pub settles: bool,
    pub asks: bool,
    pub closed: bool,
    pub related: Vec<String>,
    pub event: Vec<u8>,
}

/// How something one party asked another for goes (`crates/app/subscriptions/README.md`,
/// "What was asked for").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Went {
    /// It was asked for, and whoever asked waits.
    Asked,
    /// Whoever does it took it up, again each time it changes hands.
    Started,
    /// Whoever asked has what they asked for or an answer to it, a no and a red test included.
    Ended,
    /// It is over and could not be done.
    Errored,
    /// Whoever asked took it back, or nobody needs it any more.
    Withdrawn,
}

impl Went {
    pub const ALL: [Went; 5] = [
        Went::Asked,
        Went::Started,
        Went::Ended,
        Went::Errored,
        Went::Withdrawn,
    ];

    pub fn of(kind: &str) -> Option<Went> {
        Went::ALL.into_iter().find(|went| went.word() == kind)
    }

    pub fn word(self) -> &'static str {
        match self {
            Went::Asked => "asked",
            Went::Started => "started",
            Went::Ended => "ended",
            Went::Errored => "errored",
            Went::Withdrawn => "withdrawn",
        }
    }

    pub fn is_over(self) -> bool {
        match self {
            Went::Asked | Went::Started => false,
            Went::Ended | Went::Errored | Went::Withdrawn => true,
        }
    }

    pub fn at(self, address: String, text: String) -> Announced {
        Announced {
            addresses: vec![address],
            kind: self.word().to_owned(),
            by: None,
            text,
            settles: self.is_over(),
            asks: false,
            closed: self.is_over(),
            related: Vec::new(),
            event: Vec::new(),
        }
    }
}

/// Where a subscriber hears.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Place {
    Address(String) = 0,
    /// At `tail` below the address of whichever program fills the role as something happens: the
    /// network may give the role to another program, or to a first one, after this was asked.
    Role {
        role: String,
        tail: Vec<String>,
    } = 1,
}

impl Place {
    /// With an empty tail, everything the program at the trait's role announces.
    pub fn at_role<W: Within>(tail: Vec<String>) -> Place {
        let role = W::NAME.to_owned();
        Place::Role { role, tail }
    }
}

impl From<String> for Place {
    fn from(address: String) -> Place {
        Place::Address(address)
    }
}

/// What a subscriber hears at an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Hears {
    All = 0,
    /// For a program that shows what it hears where others read it.
    WhatAnyoneMayRead = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Each program subscribed at one of the addresses, above one or to a related one hears it once.
    /// With `readers`, those accounts alone may read of it.
    Announce {
        announced: Announced,
        readers: Option<Vec<AccountNumber>>,
    } = 0,
    /// The calling program hears what is announced there or below from now on.
    Subscribe {
        at: Place,
        hears: Hears,
    } = 1,
    Unsubscribe {
        at: Place,
    } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether a program is subscribed at exactly this address, by its name or by a role that its
    /// program fills now: this program, or any where none is named.
    IsHeard {
        address: String,
        by: Option<ProgramId>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    IsHeard(bool) = 0,
}

pub trait Subscriptions {
    fn announce(
        ctx: &ExecCtx,
        announced: Announced,
        readers: Option<Vec<AccountNumber>>,
    ) -> Result<(), Error>;

    fn subscribe(ctx: &ExecCtx, at: Place, hears: Hears) -> Result<(), Error>;

    fn unsubscribe(ctx: &ExecCtx, at: Place) -> Result<(), Error>;

    fn is_heard(ctx: &QueryCtx, address: String, by: Option<ProgramId>) -> Result<bool, Error>;
}

pub fn take<S: Subscriptions>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Announce { announced, readers } => S::announce(ctx, announced, readers),
        Op::Subscribe { at, hears } => S::subscribe(ctx, at, hears),
        Op::Unsubscribe { at } => S::unsubscribe(ctx, at),
    }
}

pub fn answer<S: Subscriptions>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::IsHeard { address, by } => S::is_heard(ctx, address, by).map(Reply::IsHeard),
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

/// Says what happened, where the network has a program that passes it on. The announcer's `reply`
/// hears of a refusal, so what it announced need not be undone with it.
pub fn announce(ctx: &ExecCtx, announced: Announced, readers: Option<Vec<AccountNumber>>) {
    if let Some(seat) = seated(ctx) {
        wanted_of(ctx, seat, &Op::Announce { announced, readers });
    }
}

/// The same as a call to hand to a run of its own, for an op that must stand whatever those who hear
/// of it do.
pub fn announcement(ctx: &QueryCtx, announced: Announced) -> Option<(ProgramId, Vec<u8>)> {
    let readers = None;
    let sealed = program::within::Sealed::of::<Op>(&Op::Announce { announced, readers });
    seated(ctx).map(|seat| (seat, sealed.bytes()))
}

pub fn subscribe(ctx: &ExecCtx, at: impl Into<Place>, hears: Hears) -> Result<MessageId, Error> {
    let at = at.into();
    call(ctx, &Op::Subscribe { at, hears })
}

pub fn unsubscribe(ctx: &ExecCtx, at: impl Into<Place>) {
    if let Some(seat) = seated(ctx) {
        let at = at.into();
        call_of(ctx, seat, &Op::Unsubscribe { at });
    }
}

pub fn is_heard(ctx: &QueryCtx, address: String, by: Option<ProgramId>) -> Result<bool, Error> {
    if seated(ctx).is_none() {
        return Ok(false);
    }
    let Reply::IsHeard(is_heard) = ask::<Op>(ctx, &Query::IsHeard { address, by })?;
    Ok(is_heard)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
