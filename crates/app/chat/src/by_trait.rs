//! What other programs of the network ask chat by a trait: of its rooms and how an account takes one
//! away, and to hear of what happened at an address it subscribed to.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, Need, Principal, Program, QueryCtx};
use resource_trait::{Access, Described, Removal, Resources, To, What};
use store::{PageRequest, PageRows};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Chat;
use crate::{Op, RoomName};

pub(crate) fn needs(ctx: &QueryCtx, called: &Called) -> Result<Vec<Need>, Error> {
    if called.of != rooms_trait::NAME {
        return Ok(Vec::new());
    }
    let asked = ::program::within::read::<rooms_trait::Op, _>(called)?;
    crate::gate::needs(ctx, &own(asked))
}

fn own(asked: rooms_trait::Op) -> Op {
    let rooms_trait::Op::Hear { room, address, on } = asked;
    Op::Hear {
        channel_id: room,
        address,
        on,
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
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error> {
        Ok(crate::finding::named(ctx, false, &starts, &page)?.into())
    }

    fn heard_in(
        ctx: &QueryCtx,
        address: String,
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error> {
        let rooms = crate::hearing::hearing(ctx, &address, &page)?;
        Ok(crate::finding::as_named(ctx, rooms)?.into())
    }

    fn hear(ctx: &ExecCtx, room: String, address: String, on: bool) -> Result<(), Error> {
        Chat::execute(ctx, own(rooms_trait::Op::Hear { room, address, on }))
    }
}

impl Subscriber for Chat {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::newcomers::announced(ctx, activity)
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

    fn removal(
        ctx: &QueryCtx,
        tail: &[String],
        by: AccountNumber,
    ) -> Result<Option<Removal>, Error> {
        crate::rules::removal(ctx, tail, by)
    }
}
