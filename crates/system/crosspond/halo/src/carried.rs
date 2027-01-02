//! Protocol roles and blobs across links, from this node: each protocol role's versions kept as its
//! program speaks them and whether it takes the role from every link, each blob asked of a link
//! claimed (letters carry the asking and the blob), and an older relay's Spoken and Carry asks
//! answered.
use abi::prove::Found;
use abi::{BLOCK_BYTES, Blob, BlobId};
use crosspond::placed;
use crosspond::walk::Sought;
use crosspond_contract::{
    Asking, EveryLink, LinkId, Op, Query, Reply, Rows, Version, is_protocol_role, older, spoken_key,
};
use program::{Ctx, Error};

use crate::hosted;
use crate::owed::{another_run_holds, bringing};
use crate::relay::prove;
use crate::wire::{Speech, Stream, Told};

pub(crate) async fn speak(ctx: &Ctx) -> Result<(), Error> {
    match hosted::named(ctx).await? {
        true => hosted::alone(ctx, "speaking", spoken_as_now(ctx)).await,
        false => Ok(()),
    }
}

async fn spoken_as_now(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let mut roles: Vec<String> = (ctx.env().roles.iter())
        .map(|(role, _)| role.to_string())
        .filter(|role| is_protocol_role(role))
        .collect();
    roles.extend(placed::spoken_roles(ctx, &crosspond)?);
    roles.sort();
    roles.dedup();
    for role in roles {
        let held = placed::spoken(ctx, &crosspond, &role)?;
        let speaking = speaking(ctx, &crosspond, &role).await?;
        let dated = placed::written_at(ctx, &crosspond, &spoken_key(&role))?.is_some();
        let undated = held.is_some() && !dated;
        let open = placed::every_link(ctx, &crosspond, &role)?;
        let reopened = open != every_link(ctx, &crosspond, &role).await?;
        let changed = undated || reopened || respoken(held.as_deref(), speaking.as_deref());
        if changed {
            hosted::submit(ctx, &Op::Spoken { role }).await?;
        }
    }
    Ok(())
}

pub fn respoken(held: Option<&[Version]>, speaking: Option<&[Version]>) -> bool {
    match (held, speaking) {
        (held, Some(now)) => held != Some(now),
        (Some(held), None) => !held.is_empty(),
        (None, None) => false,
    }
}

pub(crate) async fn record(
    ctx: &Ctx,
    crosspond: &str,
    role: &str,
    version: Version,
) -> Result<Option<String>, Error> {
    let asked = Query::Record {
        role: role.to_owned(),
        version,
    };
    match hosted::asked::<Query, Reply>(ctx, crosspond, &asked).await? {
        Reply::Record(record) => Ok(record),
        other => Err(program::unexpected_reply(crosspond, "Record", &other)),
    }
}

pub(crate) async fn speaking(
    ctx: &Ctx,
    crosspond: &str,
    role: &str,
) -> Result<Option<Vec<Version>>, Error> {
    let asked = Query::Speaking {
        role: role.to_owned(),
    };
    match hosted::asked::<Query, Reply>(ctx, crosspond, &asked).await? {
        Reply::Spoken(versions) => Ok(versions),
        other => Err(program::unexpected_reply(crosspond, "Speaking", &other)),
    }
}

async fn every_link(ctx: &Ctx, crosspond: &str, role: &str) -> Result<Option<EveryLink>, Error> {
    let asked = Query::EveryLink {
        role: role.to_owned(),
    };
    match hosted::asked::<Query, Reply>(ctx, crosspond, &asked).await? {
        Reply::EveryLink(open) => Ok(open),
        other => Err(program::unexpected_reply(crosspond, "EveryLink", &other)),
    }
}

pub(crate) async fn spoken(ctx: &Ctx, role: &str) -> Result<Told, Error> {
    let Some(versions) = placed::spoken(ctx, &hosted::crosspond(ctx)?, role)? else {
        return Ok(Told::Spoken(None));
    };
    let row = Sought::holding(spoken_key(role), abi::encode(&versions));
    let mut proof = prove(ctx, vec![row]).await?;
    let Some(Found::Written { proof: written, .. }) = proof.found.pop() else {
        return Ok(Told::Spoken(None));
    };
    Ok(Told::Spoken(Some(Box::new(Speech {
        height: proof.height,
        header: proof.header,
        versions,
        proof: written,
    }))))
}

pub(crate) async fn carry(ctx: &Ctx) -> Result<(), Error> {
    hosted::alone(ctx, "carrying", carried(ctx)).await
}

async fn carried(ctx: &Ctx) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let key = hosted::placement(ctx).await?.node;
    let ours = placed::halos(ctx, &crosspond)?
        .iter()
        .any(|halo| halo.key == key);
    if !ours {
        return Ok(());
    }
    if let Some((last, before)) = placed::open(ctx, &crosspond)?.split_last() {
        for request in before {
            hosted::submit(ctx, &Op::Claim { request: *request }).await?;
        }
        let _ = hosted::land(ctx, &Op::Claim { request: *last }).await;
    }
    let mut coming = !placed::open(ctx, &crosspond)?.is_empty();
    let mut here = Vec::new();
    for request in placed::claims(ctx, &crosspond, &key)? {
        let Some(carriage) = placed::carriage(ctx, &crosspond, request)? else {
            continue;
        };
        let is_here = hosted::holds(ctx, &carriage).await?;
        let ends_here = is_here && !another_run_holds(ctx, bringing(request)).await?;
        match ends_here {
            true => here.push((request, carriage.blob)),
            false => coming = true,
        }
    }
    received(ctx, here).await?;
    match coming {
        true => Err(hosted::not_yet("a blob asked of a link is still to come")),
        false => Ok(()),
    }
}

async fn received(ctx: &Ctx, here: Vec<(u64, BlobId)>) -> Result<(), Error> {
    let mut landings = Vec::new();
    for (request, blob) in here {
        landings.push((blob, hosted::landing(ctx, &Op::Received { request })?));
    }
    let mut taken = Vec::new();
    let mut ended = Ok(());
    for (blob, landing) in landings {
        match landing.await {
            Ok(_) => taken.push(blob),
            Err(refused) => ended = Err(refused),
        }
    }
    hosted::taken(ctx, taken).await?;
    ended
}

pub fn part_bytes() -> usize {
    BLOCK_BYTES - abi::encode(&Told::Part(Vec::new())).len()
}

pub(crate) fn offered(
    ctx: &Ctx,
    link: LinkId,
    from: &[u8],
    request: u64,
    asking: &Rows,
) -> Result<Blob, Error> {
    let blob = placed::offered(ctx, &hosted::crosspond(ctx)?, link, from, request, asking)?;
    ctx.blob_get(blob)
        .ok_or_else(|| program::not_found(format!("this node holds no {blob:?} to serve")))
}

pub(crate) async fn serve(
    ctx: &Ctx,
    stream: &Stream,
    link: LinkId,
    from: &[u8],
    asking: Asking,
) -> Result<(), Error> {
    let held = match offered(ctx, link, from, asking.request, &older::asked(&asking)) {
        Ok(held) => held,
        Err(refused) => {
            let told = Told::Carrying(Err(program::kernel::refusal_from(refused)));
            return Ok(stream.send(ctx, &told).await?);
        }
    };
    let told = Told::Carrying(Ok((held.kind.clone(), held.body.len() as u64)));
    stream.send(ctx, &told).await?;
    for part in held.body.chunks(part_bytes()) {
        stream.send(ctx, &Told::Part(part.to_vec())).await?;
    }
    Ok(())
}
