//! The `notifications` trait: a program says whom one of its objects concerns now, and the program at
//! the role tells each of them. What a notice reads as is asked of its program as it is read, by the
//! `notifier` trait.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use notifier_trait::{Actor, Change, Object, Reason};
use program::within::{Sealed, ask, call_of, filled_by, wanted_of};
use program::{Error, ExecCtx, MessageId, ProgramId, QueryCtx};

program::within!("notifications");

/// Below the address of the role's program, a change is announced at `account/<n>`, readable by that
/// account alone, where its script names the program that acts for it: that program subscribes at
/// [`hears_at`] and reads the [`Change`] as the activity's event.
pub const HEARD_KIND: &str = "concerned";
const ACCOUNT: &str = "account";

pub fn hears_at(seat: &ProgramId) -> Option<String> {
    ducklink::path(seat, &[ACCOUNT])
}

/// What stands below the role's program there, for one that hears it whichever program that is.
pub fn heard_below() -> Vec<String> {
    vec![ACCOUNT.to_owned()]
}

pub fn heard_at(seat: &ProgramId, account: AccountNumber) -> Option<String> {
    ducklink::path(seat, &[ACCOUNT, &account.to_string()])
}

/// How strongly a relation is told to the account it concerns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Strength {
    /// Someone is waiting for the recipient now: a reader rings, and stops when the withdrawal comes.
    Ring,
    /// A reader may raise a banner or send a push.
    Alert,
    /// A notice only for a reader following as it happens; one catching up later passes it over.
    Present,
    /// Kept among the account's notices in this record and told nowhere: no notification row,
    /// banner or push.
    Quiet,
}

impl Strength {
    pub fn of_act_by(actor: &Actor, addressed: bool) -> Strength {
        match (actor, addressed) {
            (Actor::Account(_) | Actor::Key(_), true) => Strength::Alert,
            _ => Strength::Quiet,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relation {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
}

impl Relation {
    pub fn noted(self, strength: Option<Strength>) -> Noted {
        Noted {
            recipient: self.recipient,
            reason: self.reason,
            detail: self.detail,
            strength,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Noted {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
    pub strength: Option<Strength>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Notice {
    pub change: Change,
    pub strength: Strength,
}

/// Everyone an object concerns as it stands, in place of whom it was last reported to concern: who is
/// new is told, who is no longer among them has the notice taken back, and nothing is told of a
/// report that changes neither.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Report {
    pub object: Object,
    pub actor: Actor,
    pub relations: Vec<Noted>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Of the calling program's own objects, in order.
    Report { reports: Vec<Report> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whom an object of the asking program's own concerns, as it was last reported.
    Concerned { object: Object } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Concerned(Vec<Relation>) = 0,
}

pub trait Notifications {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error>;

    fn concerned(ctx: &QueryCtx, object: Object) -> Result<Vec<Relation>, Error>;
}

pub fn take<N: Notifications>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Report { reports } => N::report(ctx, reports),
    }
}

pub fn answer<N: Notifications>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Concerned { object } => N::concerned(ctx, object).map(Reply::Concerned),
    }
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

/// Tells the program at the role, where there is one; its refusal undoes what this frame did.
pub fn report(ctx: &ExecCtx, reports: Vec<Report>) {
    if let Some(seat) = seated(ctx) {
        call_of(ctx, seat, &Op::Report { reports });
    }
}

/// Whom one of the asking program's own objects stands reported to concern: nobody where no program is
/// at the role to tell them.
pub fn concerned(ctx: &QueryCtx, object: Object) -> Result<Vec<Relation>, Error> {
    if seated(ctx).is_none() {
        return Ok(Vec::new());
    }
    let Reply::Concerned(relations) = ask::<Op>(ctx, &Query::Concerned { object })?;
    Ok(relations)
}

/// Says that this program is asked by the `notifier` trait from now on, for one that has something to
/// show at a glance before it reports anything. A refusal comes to its `reply`, as [`try_report`]'s does.
pub fn introduce(ctx: &ExecCtx) {
    let _ = try_report(ctx, Vec::new());
}

/// As [`report`], but a refusal undoes nothing of the caller's: it comes to its `reply`.
pub fn try_report(ctx: &ExecCtx, reports: Vec<Report>) -> Option<MessageId> {
    let seat = seated(ctx)?;
    Some(wanted_of(ctx, seat, &Op::Report { reports }))
}

/// The report as a call to hand to a run of its own.
pub fn reporting(ctx: &QueryCtx, reports: Vec<Report>) -> Option<(ProgramId, Vec<u8>)> {
    let sealed = Sealed::of::<Op>(&Op::Report { reports });
    seated(ctx).map(|seat| (seat, sealed.bytes()))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
