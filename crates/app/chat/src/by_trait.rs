//! What other programs of the network ask chat by a trait: of its rooms and how an account takes one
//! away, and to hear of each write in them, of one handed to another owner, and of what happened at
//! an address it subscribed to.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, Need, Principal, Program, QueryCtx};
use identity_role::{CallsAccount as _, name_and_number};
use resource_trait::{Access, Described, Removal, Resources, To, What};
use rooms_trait::By;
use store::{PageRequest, PageRows};
use subscriber_trait::{Announcement, Subscriber};
use written_trait::{Hearer, Written};

use crate::program::Chat;
use crate::{Op, RoomName};

pub(crate) fn needs(ctx: &QueryCtx, called: &Called) -> Result<Vec<Need>, Error> {
    if called.of != rooms_trait::NAME {
        return Ok(Vec::new());
    }
    let asked = ::program::within::read::<rooms_trait::Op, _>(called)?;
    crate::gate::needs(ctx, &own(asked))
}

/// The one of this program's own ops that does what an op of the trait asks. A direct room it opens is
/// named by the account's number alone, which [`rooms_trait::Rooms::open_direct`] puts its name to.
fn own(asked: rooms_trait::Op) -> Op {
    match asked {
        rooms_trait::Op::OpenDirect { with } => Op::CreateDmChannel {
            counterpart: with,
            name: name_and_number("", with),
        },
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    let asked = Called::opened::<rooms_trait::Op, rooms_trait::Op>(op)?;
    Some(crate::describe(&own(asked)))
}

impl rooms_trait::Rooms for Chat {
    fn directs(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageRows<String>, Error> {
        let directs = crate::shown::directs(ctx, &Principal::Account(account), &page)?;
        Ok(directs.into())
    }

    fn named(
        ctx: &QueryCtx,
        starts: String,
        by: By,
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error> {
        let rooms = match by {
            By::Name => crate::finding::named(ctx, false, &starts, &page)?,
            By::Id => crate::finding::under(ctx, &starts, &page)?,
        };
        Ok(rooms.into())
    }

    fn has_people(ctx: &QueryCtx, room: String) -> Result<Option<bool>, Error> {
        crate::people::sit_in(ctx, &room)
    }

    fn shared_across(ctx: &QueryCtx, room: String) -> Result<bool, Error> {
        Ok(crate::state::PEERS.has(ctx, &room))
    }

    fn open_direct(ctx: &ExecCtx, with: AccountNumber) -> Result<(), Error> {
        let name = name_and_number(&ctx.called(with)?, with);
        let counterpart = with;
        Chat::execute(ctx, Op::CreateDmChannel { counterpart, name })
    }
}

impl Subscriber for Chat {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::hearing::heard(ctx, &activity)
    }
}

impl Hearer for Chat {
    fn hears(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error> {
        Ok(crate::discussed::is_a_room(ctx, kind, id))
    }

    fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
        crate::discussed::written(ctx, written)
    }
}

impl Resources for Chat {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        crate::discussed::access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        crate::discussed::admits(ctx, kind, id, to, who)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        crate::discussed::describe(ctx, what)
    }

    fn changed_hands(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
        crate::whose::changed_hands(ctx, key)
    }

    fn removal(
        ctx: &QueryCtx,
        tail: &[String],
        by: AccountNumber,
    ) -> Result<Option<Removal>, Error> {
        crate::rules::removal(ctx, tail, by)
    }
}
