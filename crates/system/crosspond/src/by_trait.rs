//! What crosspond does for the other programs of its network through the `crosspond` trait: their
//! packets and blobs over a link, and which networks are linked.
use std::future::Future;

use ::program::{Ctx, Error, ExecCtx, QueryCtx};
use abi::BlobId;
use crosspond_trait::{Answered, Here, Linked, Links, Packet, Wanted, Which, Withdrawn};

use crate::program::Crosspond;
use crate::rules::carriage::{self, Requesting};
use crate::rules::{Sending, later, send_for};
use crate::{LinkId, READS_CHANGES, queries};

impl crosspond_trait::Crosspond for Crosspond {
    fn send(ctx: &Ctx, packet: Packet) -> impl Future<Output = Result<u64, Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Packet {
                to,
                role,
                op,
                account,
                told,
                about,
            } = packet;
            let sending = Sending {
                to,
                port: role,
                op,
                deadline: None,
                told,
                about,
            };
            send_for(&ctx, sending, account).await
        }
    }

    fn offer(
        ctx: &ExecCtx,
        link: LinkId,
        role: String,
        blobs: Vec<(BlobId, u64)>,
    ) -> Result<(), Error> {
        carriage::offer(ctx, link, role, blobs)
    }

    fn request(ctx: &ExecCtx, wanted: Wanted) -> Result<u64, Error> {
        let Wanted {
            link,
            role,
            blob,
            len,
            told,
        } = wanted;
        let requesting = Requesting {
            link,
            port: role,
            blob,
            len,
            told,
        };
        carriage::request(ctx, requesting)
    }

    fn withdraw(ctx: &ExecCtx, withdrawn: Withdrawn) -> Result<(), Error> {
        match withdrawn {
            Withdrawn::Offered { link, role, blobs } => carriage::withdraw(ctx, link, role, blobs),
            Withdrawn::Asked(request) => carriage::cancel(ctx, request.number()),
        }
    }

    fn answer(ctx: &ExecCtx, message: u64, answered: Answered) -> Result<(), Error> {
        match answered {
            Answered::Later => later::later(ctx, message),
            Answered::Now(result) => later::answer(ctx, message, result),
        }
    }

    fn link(ctx: &QueryCtx, id: LinkId, role: Option<String>) -> Result<Option<Linked>, Error> {
        let Some(link) = queries::link_kept(ctx, id)? else {
            return Ok(None);
        };
        let (opened_by, speaks) = match role {
            Some(role) => (
                queries::opened_by(ctx, id, &role)?,
                queries::heard(ctx, id, role)?,
            ),
            None => (None, None),
        };
        let reads = queries::peer_reads(ctx, id)?;
        Ok(Some(Linked {
            link,
            called: crate::called::called(ctx, id)?,
            speaks,
            opened_by,
            hears_changed_keys: reads.is_some_and(|level| level >= READS_CHANGES),
        }))
    }

    fn links(
        ctx: &QueryCtx,
        which: Which,
        after: Option<LinkId>,
        limit: Option<u32>,
    ) -> Result<Links, Error> {
        let (links, next) = match which {
            Which::Called(name) => crate::called::linked_as(ctx, &name, after, limit)?,
            Which::Heard { role } => queries::takes(ctx, &role, after, limit)?,
            Which::To(network) => queries::to(ctx, network, after, limit)?,
        };
        Ok(Links { links, next })
    }

    fn here(ctx: &QueryCtx) -> Result<Here, Error> {
        Ok(Here {
            network: queries::home(ctx)?,
            name: queries::genesis(ctx)?.map(|genesis| genesis.name),
            holder: queries::holder(ctx)?,
        })
    }

    fn sender(ctx: &QueryCtx, message: u64, role: &str) -> Result<Option<LinkId>, Error> {
        queries::delegated(ctx, message, role)
    }
}
