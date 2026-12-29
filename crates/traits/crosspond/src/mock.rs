//! A stand-in keeper of links for the tests of a program that goes over one: it answers what its
//! test says and keeps nothing.
use std::future::{Future, ready};

use program::implements::Called;
use program::{Ctx, Error, ExecCtx, QueryCtx, code};

use crate::*;

/// What a test's stand-in answers. Unsaid, there is no link, and it takes no op.
pub trait StandIn {
    fn takes(_: &ExecCtx, op: Op) -> Result<u64, Error> {
        Err(Error::new(code::UNSUPPORTED, format!("{op:?}")))
    }

    fn linked(_: &QueryCtx, _: LinkId, _: Option<String>) -> Result<Option<Linked>, Error> {
        Ok(None)
    }

    fn found(_: &QueryCtx, _: Which) -> Vec<LinkId> {
        Vec::new()
    }

    fn here(_: &QueryCtx) -> Result<Here, Error> {
        Ok(home([0x11; 32]))
    }

    fn sent_over(_: &QueryCtx, _: u64, _: &str) -> Result<Option<LinkId>, Error> {
        Ok(None)
    }
}

impl<S: StandIn> Crosspond for S {
    fn send(ctx: &Ctx, packet: Packet) -> impl Future<Output = Result<u64, Error>> + 'static {
        ready(S::takes(ctx, Op::Send(packet)))
    }

    fn offer(
        ctx: &ExecCtx,
        link: LinkId,
        role: String,
        blobs: Vec<(BlobId, u64)>,
    ) -> Result<(), Error> {
        S::takes(ctx, Op::Offer { link, role, blobs }).map(drop)
    }

    fn request(ctx: &ExecCtx, wanted: Wanted) -> Result<u64, Error> {
        S::takes(ctx, Op::Request(wanted))
    }

    fn withdraw(ctx: &ExecCtx, withdrawn: Withdrawn) -> Result<(), Error> {
        S::takes(ctx, Op::Withdraw(withdrawn)).map(drop)
    }

    fn answer(ctx: &ExecCtx, message: u64, answered: Answered) -> Result<(), Error> {
        S::takes(ctx, Op::Answer { message, answered }).map(drop)
    }

    fn link(ctx: &QueryCtx, link: LinkId, role: Option<String>) -> Result<Option<Linked>, Error> {
        S::linked(ctx, link, role)
    }

    fn links(
        ctx: &QueryCtx,
        which: Which,
        _: Option<LinkId>,
        _: Option<u32>,
    ) -> Result<Links, Error> {
        Ok(Links {
            links: S::found(ctx, which),
            next: None,
        })
    }

    fn here(ctx: &QueryCtx) -> Result<Here, Error> {
        <S as StandIn>::here(ctx)
    }

    fn sender(ctx: &QueryCtx, message: u64, role: &str) -> Result<Option<LinkId>, Error> {
        S::sent_over(ctx, message, role)
    }
}

pub fn numbered(number: u64) -> crate::Request {
    crate::Request(number)
}

/// What a program sent the keeper of links, from the bytes it emitted.
pub fn told(payload: &[u8]) -> Option<Op> {
    Called::opened::<Op, Op>(payload)
}

/// What a program asked the keeper of links, from the bytes of its query.
pub fn asked(request: &[u8]) -> Option<Query> {
    Called::opened::<Op, Query>(request)
}

pub fn home(network: NetworkId) -> Here {
    Here {
        network,
        name: None,
        holder: Holder::Vote,
    }
}

/// An open link its other end has confirmed as its own `peer`.
pub fn confirmed(network: NetworkId, name: &str, peer: LinkId) -> Link {
    Link {
        network,
        peer: Some(peer),
        name: name.to_owned(),
        epoch_length: 4,
        trusted: 0,
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }
}

/// A link whose network is called here by the name it gave itself, where its other end speaks these
/// versions of the asked role.
pub fn linked(link: Link, speaks: Option<Vec<Version>>) -> Linked {
    Linked {
        called: Some(link.name.clone()),
        link,
        speaks,
        opened_by: Some(OpenedBy::Name),
        hears_changed_keys: false,
    }
}
