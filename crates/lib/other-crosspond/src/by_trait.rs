//! What the program does for the others of its network through the trait `crosspond`: their packets, and
//! which networks are linked. It moves no blobs, so one that is asked for fails at once.
use std::future::{Future, ready};

use abi::BlobId;
use abi::carrier::crosspond::LinkId;
use crosspond_trait::{
    Answered, Carrying, Crosspond, Here, Holder, Linked, Links, OpenedBy, Packet, Wanted, Which,
    Withdrawn, carried,
};
use program::{Ctx, Error, ExecCtx, QueryCtx, Reply, not_found, unauthorized};

use crate::{Exchange, lines, packets};

/// Only the program in a role sends and asks as that role.
fn by_role(ctx: &ExecCtx, role: &str) -> Result<(), Error> {
    let fills = ctx.env().roles.get(role).cloned();
    let is_in_it = fills.map(|program| ctx.sent_by_program(&program));
    match is_in_it.transpose()? {
        Some(true) => Ok(()),
        _ => Err(unauthorized(format!(
            "only the program in the role {role} does this for it"
        ))),
    }
}

fn send(ctx: &ExecCtx, packet: Packet) -> Result<u64, Error> {
    by_role(ctx, &packet.role)?;
    let Packet {
        to,
        role,
        op,
        account,
        told,
        about: _,
    } = packet;
    packets::send(ctx, to, packets::Packet::new(role, op, account, None, told))
}

impl Crosspond for Exchange {
    fn send(ctx: &Ctx, packet: Packet) -> impl Future<Output = Result<u64, Error>> + 'static {
        ready(send(ctx, packet))
    }

    fn offer(
        ctx: &ExecCtx,
        link: LinkId,
        role: String,
        _: Vec<(BlobId, u64)>,
    ) -> Result<(), Error> {
        by_role(ctx, &role)?;
        lines::open(ctx, link).map(drop)
    }

    fn request(ctx: &ExecCtx, wanted: Wanted) -> Result<u64, Error> {
        by_role(ctx, &wanted.role)?;
        lines::open(ctx, wanted.link)?;
        let number = 1;
        let asker = ctx.env().roles.get(&wanted.role).cloned();
        if let (Some(told), Some(asker)) = (wanted.told, asker) {
            let why = "no blob moves between networks here".to_owned();
            let failed = carried(number, wanted.blob, Carrying::Failed { why });
            ctx.emit_raw(asker, [told, failed].concat(), Reply::Wanted);
        }
        Ok(number)
    }

    fn withdraw(ctx: &ExecCtx, withdrawn: Withdrawn) -> Result<(), Error> {
        match withdrawn {
            Withdrawn::Offered { role, .. } => by_role(ctx, &role),
            Withdrawn::Asked(_) => Ok(()),
        }
    }

    fn answer(_: &ExecCtx, message: u64, _: Answered) -> Result<(), Error> {
        Err(not_found(format!(
            "message {message} came from no other network"
        )))
    }

    fn link(ctx: &QueryCtx, id: LinkId, role: Option<String>) -> Result<Option<Linked>, Error> {
        let Some(link) = lines::link(ctx, id)? else {
            return Ok(None);
        };
        let takes = lines::line(ctx, id)?.takes;
        let named = lines::called(ctx)?.into_iter();
        let mut its = named.filter(|(_, network)| *network == link.network);
        let called = its.next().map(|(called, _)| called);
        let is_taken = role.is_some_and(|role| takes.contains(&role));
        Ok(Some(Linked {
            link,
            called,
            speaks: None,
            opened_by: is_taken.then_some(OpenedBy::Name),
            hears_changed_keys: false,
        }))
    }

    fn links(
        ctx: &QueryCtx,
        which: Which,
        after: Option<LinkId>,
        limit: Option<u32>,
    ) -> Result<Links, Error> {
        let (links, next) = match which {
            Which::Called(name) => match lines::called(ctx)?.get(&name) {
                Some(network) => lines::to(ctx, *network, after, limit)?,
                None => (Vec::new(), None),
            },
            Which::Heard { role } => lines::taken_from(ctx, &role, after, limit)?,
            Which::To(network) => lines::to(ctx, network, after, limit)?,
        };
        Ok(Links { links, next })
    }

    fn here(ctx: &QueryCtx) -> Result<Here, Error> {
        Ok(Here {
            network: lines::HOME.get(ctx)?.unwrap_or_default(),
            name: None,
            holder: Holder::Vote,
        })
    }

    fn sender(_: &QueryCtx, _: u64, _: &str) -> Result<Option<LinkId>, Error> {
        Ok(None)
    }
}
