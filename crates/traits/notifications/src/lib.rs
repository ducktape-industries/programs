//! The `notifications` trait: a program says whom one of its objects concerns now, and the program at
//! the role tells each of them. What a notice reads as is asked of its program as it is read, by the
//! `notifier` trait. A screen reads what an account was told, and only as that account.
use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use notifier_trait::{Actor, Change, Object, Panel, PanelRow, PanelsFor, Reason, Said, Words};
use program::within::{Sealed, ask, call_of, filled_by, wanted_of};
use program::{Error, ExecCtx, MessageId, ProgramId, QueryCtx};
pub use store::{PageRequest, PageRows};

program::within!("notifications");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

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

/// One notice finished, for a reader no Set of this network brings along, such as a phone's app: what it
/// does not know costs it that part alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub notice: Open<Notice>,
    pub stands: bool,
    /// For what took a notice back, the number of the notice it ends.
    pub ends: Option<u64>,
    /// None where the program that reported it has nothing left to say of it.
    pub words: Option<Open<Words>>,
    pub said: Later<Option<(ProgramId, Open<Said>)>>,
    /// As `Drawn` gives it.
    pub thread: Later<Option<u64>>,
    /// When its change was recorded, in Unix milliseconds; none of one from before the role kept that.
    pub at: Later<Option<u64>>,
}

/// A page of what an account was told, oldest first, each notice finished and the quiet ones left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToldPage {
    pub height: u64,
    pub items: Vec<Open<Told>>,
    /// The last of the account's notices this page went through, quiet ones among them: what its
    /// reader goes on after.
    pub through: u64,
    /// Whether the account has notices past `through`.
    pub more: bool,
}

/// One reason an account asks to be alerted of a program's notices for, beside what it alerts of by itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AlertOf {
    pub program: ProgramId,
    pub reason: Reason,
}

/// How far an account has read one place, under a name and in bytes only its own devices make out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedRead {
    pub place: [u8; 32],
    pub sealed: Vec<u8>,
}

/// A [`SealedRead`] the account keeps, and the number it was kept as.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptRead {
    pub at: u64,
    pub read: SealedRead,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Of the calling program's own objects, in order.
    Report { reports: Vec<crate::Report> } = 0,
    /// The sending account's device showed its notices through this number, so no other tells it of
    /// them as new.
    Received { through: u64 } = 1,
    /// The sending account is alerted of `program`'s notices for these reasons too, and for no other it
    /// asked of that program before.
    AlertMeOf {
        program: ProgramId,
        reasons: Vec<Reason>,
    } = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whom an object of the asking program's own concerns, as it was last reported.
    #[ask(Reply::Concerned(Vec<Relation>))]
    Concerned { object: Object } = 0,
    /// What an account was told after notice `after`; with none, the newest of what stands now, and
    /// the number everything told later comes after.
    #[ask(Reply::Told(ToldPage))]
    Told {
        account: AccountNumber,
        after: Option<u64>,
        limit: Option<u64>,
    } = 1,
    /// Through which notice a device of the account's showed them.
    #[ask(Reply::Received(Option<u64>))]
    Received { account: AccountNumber } = 2,
    #[ask(Reply::Alerts(PageRows<AlertOf>))]
    Alerts {
        account: AccountNumber,
        page: PageRequest,
    } = 3,
    /// What stands for an account at a glance, of each program that has something to show.
    #[ask(Reply::Panels(Vec<(ProgramId, Open<Panel>)>))]
    Panels { of: PanelsFor } = 4,
    /// What waits on an account's own answer, newest first, of each program that has some.
    #[ask(Reply::Asks(Vec<(ProgramId, Open<PanelRow>)>))]
    Asks { of: PanelsFor } = 5,
    /// How far the account has read, a row a place, those kept after number `after`.
    #[ask(Reply::Reads(PageRows<KeptRead>))]
    Reads {
        account: AccountNumber,
        after: u64,
        page: PageRequest,
    } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Concerned(Vec<Relation>) = 0,
    Told(ToldPage) = 1,
    Received(Option<u64>) = 2,
    Alerts(PageRows<AlertOf>) = 3,
    Panels(Vec<(ProgramId, Open<Panel>)>) = 4,
    Asks(Vec<(ProgramId, Open<PanelRow>)>) = 5,
    Reads(PageRows<KeptRead>) = 6,
}

pub trait Notifications {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error>;

    fn received(ctx: &ExecCtx, through: u64) -> Result<(), Error>;

    fn alert_me_of(ctx: &ExecCtx, program: ProgramId, reasons: Vec<Reason>) -> Result<(), Error>;

    fn concerned(ctx: &QueryCtx, object: Object) -> Result<Vec<Relation>, Error>;

    fn told(
        ctx: &QueryCtx,
        account: AccountNumber,
        after: Option<u64>,
        limit: Option<u64>,
    ) -> Result<ToldPage, Error>;

    fn received_by(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<u64>, Error>;

    fn alerts(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: &PageRequest,
    ) -> Result<PageRows<AlertOf>, Error>;

    fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<(ProgramId, Open<Panel>)>, Error>;

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<(ProgramId, Open<PanelRow>)>, Error>;

    fn reads(
        ctx: &QueryCtx,
        account: AccountNumber,
        after: u64,
        page: &PageRequest,
    ) -> Result<PageRows<KeptRead>, Error>;
}

pub fn take<N: Notifications>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Report { reports } => N::report(ctx, reports),
        Op::Received { through } => N::received(ctx, through),
        Op::AlertMeOf { program, reasons } => N::alert_me_of(ctx, program, reasons),
    }
}

pub fn answer<N: Notifications>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Concerned { object } => Reply::Concerned(N::concerned(ctx, object)?),
        Query::Told {
            account,
            after,
            limit,
        } => Reply::Told(N::told(ctx, account, after, limit)?),
        Query::Received { account } => Reply::Received(N::received_by(ctx, account)?),
        Query::Alerts { account, page } => Reply::Alerts(N::alerts(ctx, account, &page)?),
        Query::Panels { of } => Reply::Panels(N::panels(ctx, of)?),
        Query::Asks { of } => Reply::Asks(N::asks(ctx, of)?),
        Query::Reads {
            account,
            after,
            page,
        } => Reply::Reads(N::reads(ctx, account, after, &page)?),
    })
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
    match ask::<Op>(ctx, &Query::Concerned { object })? {
        Reply::Concerned(relations) => Ok(relations),
        other => Err(program::unexpected_reply(NAME, "Concerned", &other)),
    }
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

#[doc(hidden)]
#[cfg(not(target_arch = "wasm32"))]
pub mod answers {
    pub use abi::AccountNumber;
    pub use abi::open::Open;
    pub use notifier_trait::{Object, Panel, PanelRow, PanelsFor, Reason};
    pub use program::{Error, ExecCtx, ProgramId, QueryCtx};
}

#[cfg(not(target_arch = "wasm32"))]
impl Op {
    /// What it reports, for the tests of a program that tells: nothing where it is another op.
    pub fn reported(self) -> Vec<Report> {
        match self {
            Self::Report { reports } => reports,
            Self::Received { .. } | Self::AlertMeOf { .. } => Vec::new(),
        }
    }
}

/// Every method but `report`, for the stand-in a program's tests put at the role to see what it reports.
#[cfg(not(target_arch = "wasm32"))]
#[macro_export]
macro_rules! tells_no_one {
    () => {
        fn received(
            _: &$crate::answers::ExecCtx,
            _: u64,
        ) -> ::core::result::Result<(), $crate::answers::Error> {
            Ok(())
        }

        fn alert_me_of(
            _: &$crate::answers::ExecCtx,
            _: $crate::answers::ProgramId,
            _: Vec<$crate::answers::Reason>,
        ) -> ::core::result::Result<(), $crate::answers::Error> {
            Ok(())
        }

        fn concerned(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::Object,
        ) -> ::core::result::Result<Vec<$crate::Relation>, $crate::answers::Error> {
            Ok(Vec::new())
        }

        fn told(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::AccountNumber,
            after: Option<u64>,
            _: Option<u64>,
        ) -> ::core::result::Result<$crate::ToldPage, $crate::answers::Error> {
            Ok($crate::ToldPage {
                height: 0,
                items: Vec::new(),
                through: after.unwrap_or_default(),
                more: false,
            })
        }

        fn received_by(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::AccountNumber,
        ) -> ::core::result::Result<Option<u64>, $crate::answers::Error> {
            Ok(None)
        }

        fn alerts(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::AccountNumber,
            _: &$crate::PageRequest,
        ) -> ::core::result::Result<$crate::PageRows<$crate::AlertOf>, $crate::answers::Error> {
            Ok($crate::PageRows {
                items: Vec::new(),
                next: None,
            })
        }

        fn panels(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::PanelsFor,
        ) -> ::core::result::Result<
            Vec<(
                $crate::answers::ProgramId,
                $crate::answers::Open<$crate::answers::Panel>,
            )>,
            $crate::answers::Error,
        > {
            Ok(Vec::new())
        }

        fn asks(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::PanelsFor,
        ) -> ::core::result::Result<
            Vec<(
                $crate::answers::ProgramId,
                $crate::answers::Open<$crate::answers::PanelRow>,
            )>,
            $crate::answers::Error,
        > {
            Ok(Vec::new())
        }

        fn reads(
            _: &$crate::answers::QueryCtx,
            _: $crate::answers::AccountNumber,
            _: u64,
            _: &$crate::PageRequest,
        ) -> ::core::result::Result<$crate::PageRows<$crate::KeptRead>, $crate::answers::Error> {
            Ok($crate::PageRows {
                items: Vec::new(),
                next: None,
            })
        }
    };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
