//! The `subscriber` trait: hearing what happened at another program's resources. A program that asks
//! the `subscriptions` role to be told of an address implements it, and is handed each activity
//! announced there.
use std::future::Future;

use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::within::Nothing;
use program::{Ctx, Error, ExecCtx, QueryCtx, unauthorized};

program::within!("subscriber", of_an_address);

/// The role whose program alone hands a subscriber what it hears.
pub const HANDED_BY: &str = "subscriptions";

/// What happened, by `kind`. `event` is the announcer's own bytes, and may be empty: decode it only
/// for a `kind` whose bytes the announcer's contract documents.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Announcement {
    pub n: u64,
    pub addresses: Vec<String>,
    pub kind: String,
    pub by: Option<AccountNumber>,
    pub height: u64,
    pub text: String,
    pub settles: bool,
    pub asks: bool,
    pub closed: bool,
    pub related: Vec<String>,
    pub event: Vec<u8>,
}

impl Announcement {
    pub fn program(&self) -> Option<String> {
        self.addresses.first().and_then(|first| program_of(first))
    }

    pub fn reaches(&self, address: &str) -> bool {
        let above = self.addresses.iter().filter_map(|at| lineage(at));
        above.flatten().any(|named| named == address)
    }

    pub fn concerns(&self, address: &str) -> bool {
        let related = self.related.iter().filter_map(|named| lineage(named));
        let related_reaches = related.flatten().any(|named| named == address);
        self.reaches(address) || related_reaches
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Heard(Announcement) = 0,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Subscriber {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static;
}

pub fn take<S: Subscriber>(ctx: &Ctx, op: Op) -> Root {
    let Op::Heard(activity) = op;
    match handed(ctx) {
        Ok(()) => Box::pin(S::heard(ctx, activity)),
        Err(refused) => Box::pin(std::future::ready(Err(refused))),
    }
}

pub fn answer<S: Subscriber>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

/// Refuses an activity that nobody but its announcer vouches for.
pub fn handed(ctx: &ExecCtx) -> Result<(), Error> {
    let from_the_role = match ctx.env().role(HANDED_BY).ok().cloned() {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    match from_the_role {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only the {HANDED_BY} role hands {} an activity",
            ctx.env().program
        ))),
    }
}

pub fn spelled(address: &str) -> Option<String> {
    let (program, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(&program, &tail)
}

pub fn lineage(address: &str) -> Option<Vec<String>> {
    let (program, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    (0..=tail.len())
        .map(|depth| ducklink::path(&program, &tail[..depth]))
        .collect()
}

pub fn program_of(address: &str) -> Option<String> {
    ducklink::program_of(address)
}

pub fn canonical(ctx: &QueryCtx, address: &str) -> Result<Option<String>, Error> {
    match ducklink::program_of(address) {
        Some(program) => Ok(under(address, &ctx.runs_as(&program)?)),
        None => Ok(None),
    }
}

pub fn under(address: &str, program: &str) -> Option<String> {
    let (_, tail) = ducklink::parts(address)?;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
