//! Protocol roles and blobs across links, from this node: each protocol role's versions kept as its
//! program speaks them and landed on each link once per change, a newly ported role heard once, and
//! each blob asked of a link claimed, served once by that network's relay and put here.
use abi::prove::{Asked, Found};
use abi::role::halo::Lock;
use abi::{BLOCK_BYTES, BlobId};
use crosspond::placed;
use crosspond_contract::{
    Asking, Carriage, Link, LinkId, Op, Query, Reply, Version, carriage_key, is_protocol_role,
    spoken_key,
};
use program::{Ctx, Error};

use crate::hosted;
use crate::relay::{carried, prove, reach, relays_of};
use crate::wire::{Ask, Meta, Speech, Stream, Told};

pub(crate) async fn speak(ctx: &Ctx) -> Result<(), Error> {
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
        if respoken(held.as_deref(), speaking.as_deref()) {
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

pub(crate) fn due(ctx: &Ctx, link: LinkId) -> Result<bool, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    for role in placed::spoken_roles(ctx, &crosspond)? {
        let spoken = placed::spoken(ctx, &crosspond, &role)?.unwrap_or_default();
        if spoken != placed::said(ctx, &crosspond, link, &role)? {
            return Ok(true);
        }
    }
    Ok(!placed::hearing(ctx, &crosspond, link)?.is_empty())
}

pub(crate) async fn tell(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    peer: LinkId,
    theirs: &Link,
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    for role in placed::spoken_roles(ctx, &crosspond)? {
        let spoken = placed::spoken(ctx, &crosspond, &role)?.unwrap_or_default();
        if spoken == placed::said(ctx, &crosspond, link, &role)? {
            continue;
        }
        let Told::Spoken(Some(speech)) = self::spoken(ctx, &role).await? else {
            return Err(program::wrong_state(format!(
                "this node proves no spoken/{role} row to tell link {link}"
            )));
        };
        let Speech {
            height,
            header,
            versions,
            proof,
        } = *speech;
        let op = Op::Heard {
            link: peer,
            role: role.clone(),
            versions: versions.clone(),
            height,
            header: carried(theirs, height, header),
            proof,
        };
        let Told::Landed(landed) = there.ask(ctx, &Ask::Land(Box::new(op))).await? else {
            return Err(program::wrong_state("the relay answered Land with another"));
        };
        if let Err(refusal) = landed {
            let refused = program::kernel::error_from(refusal);
            if !told(&refused.code) {
                return Err(refused);
            }
        }
        hosted::submit(
            ctx,
            &Op::Said {
                link,
                role,
                versions,
            },
        )
        .await?;
    }
    Ok(())
}

pub fn told(refused: &str) -> bool {
    matches!(refused, program::code::WRONG_STATE | program::code::STALE)
}

pub(crate) async fn hear(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    ours: &Link,
) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    for role in placed::hearing(ctx, &crosspond, link)? {
        let asked = Ask::Spoken { role: role.clone() };
        let Told::Spoken(spoken) = there.ask(ctx, &asked).await? else {
            return Err(program::wrong_state(
                "the relay answered Spoken with another",
            ));
        };
        let op = match spoken {
            None => Op::Unspoken { link, role },
            Some(speech) => {
                let Speech {
                    height,
                    header,
                    versions,
                    proof,
                } = *speech;
                Op::Heard {
                    link,
                    role,
                    versions,
                    height,
                    header: carried(ours, height, header),
                    proof,
                }
            }
        };
        hosted::submit(ctx, &op).await?;
    }
    Ok(())
}

pub(crate) async fn spoken(ctx: &Ctx, role: &str) -> Result<Told, Error> {
    let Some(versions) = placed::spoken(ctx, &hosted::crosspond(ctx)?, role)? else {
        return Ok(Told::Spoken(None));
    };
    let asked = Asked {
        key: spoken_key(role),
        value: Some(abi::encode(&versions)),
        before: None,
    };
    let mut proof = prove(ctx, vec![asked]).await?;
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
    let crosspond = hosted::crosspond(ctx)?;
    let key = hosted::placement(ctx).await?.node;
    let ours = placed::halos(ctx, &crosspond)?
        .iter()
        .any(|halo| halo.key == key);
    if !ours {
        return Ok(());
    }
    for request in placed::open(ctx, &crosspond)? {
        let _ = hosted::land(ctx, &Op::Claim { request }).await;
    }
    let mut ran = Vec::new();
    for request in placed::claims(ctx, &crosspond, &key)? {
        ran.push(locked(ctx, &crosspond, request).await);
    }
    ran.into_iter().collect()
}

async fn locked(ctx: &Ctx, crosspond: &str, request: u64) -> Result<(), Error> {
    let name = format!("carriage/{request}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return Ok(());
    }
    let fetched = fetch(ctx, crosspond, request).await;
    hosted::unlock(ctx, name).await?;
    fetched
}

async fn fetch(ctx: &Ctx, crosspond: &str, request: u64) -> Result<(), Error> {
    let Some(carriage) = placed::carriage(ctx, crosspond, request)? else {
        return Ok(());
    };
    let held = (ctx.blob_stat(carriage.blob)).is_some_and(|header| header.len == carriage.len);
    if held {
        return hosted::land(ctx, &Op::Received { request }).await;
    }
    let Some((there, asking)) = asking(ctx, crosspond, request, &carriage).await? else {
        return Ok(());
    };
    let ended = match brought(ctx, there, asking, &carriage).await {
        Ok(()) => Op::Received { request },
        Err(error) => Op::Failed {
            request,
            why: error.message,
        },
    };
    hosted::land(ctx, &ended).await
}

async fn asking(
    ctx: &Ctx,
    crosspond: &str,
    request: u64,
    carriage: &Carriage,
) -> Result<Option<(Stream, Asking)>, Error> {
    let Some(ours) = placed::link(ctx, crosspond, carriage.link)? else {
        return Ok(None);
    };
    let Some(peer) = ours.peer else {
        return Ok(None);
    };
    let relays = relays_of(ctx, carriage.link)?;
    let Ok(Some(mut there)) = reach(ctx, &Meta::Link(peer), &relays).await else {
        return Ok(None);
    };
    let Told::Link(Some(theirs)) = there.ask(ctx, &Ask::Link).await? else {
        hosted::finish(ctx, there.id).await?;
        return Ok(None);
    };
    let asked = Asked {
        key: carriage_key(request),
        value: Some(abi::encode(carriage)),
        before: None,
    };
    let mut proof = prove(ctx, vec![asked]).await?;
    let Some(Found::Written { proof: written, .. }) = proof.found.pop() else {
        hosted::finish(ctx, there.id).await?;
        return Ok(None);
    };
    let asking = Asking {
        request,
        carriage: carriage.clone(),
        height: proof.height,
        header: carried(&theirs, proof.height, proof.header),
        proof: written,
    };
    Ok(Some((there, asking)))
}

async fn brought(
    ctx: &Ctx,
    mut there: Stream,
    asking: Asking,
    carriage: &Carriage,
) -> Result<(), Error> {
    let asked = Ask::Carry {
        asking: Box::new(asking),
    };
    let body = match there.ask(ctx, &asked).await {
        Ok(Told::Carrying(Ok((kind, len)))) => {
            (gathered(ctx, &mut there, len, carriage).await).map(|body| (kind, body))
        }
        Ok(Told::Carrying(Err(refused))) => Err(program::kernel::error_from(refused)),
        Ok(_) => Err(program::wrong_state(
            "the relay answered Carry with another",
        )),
        Err(error) => Err(error),
    };
    let _ = hosted::finish(ctx, there.id).await;
    let (kind, body) = body?;
    let put = hosted::put(ctx, kind, body).await?;
    if put.first() != Some(&carriage.blob) {
        return Err(program::invalid(format!(
            "the bytes the relay served are not {:?}",
            carriage.blob
        )));
    }
    Ok(())
}

async fn gathered(
    ctx: &Ctx,
    there: &mut Stream,
    len: u64,
    carriage: &Carriage,
) -> Result<Vec<u8>, Error> {
    if len != carriage.len {
        return Err(program::invalid(format!(
            "the relay serves {len} bytes for the {} asked",
            carriage.len
        )));
    }
    let mut body = Vec::new();
    while (body.len() as u64) < len {
        match there.next::<Told>(ctx).await? {
            Some(Told::Part(part)) if !part.is_empty() => body.extend_from_slice(&part),
            _ => {
                return Err(program::wrong_state(format!(
                    "the relay's stream ended at {} of {len} bytes",
                    body.len()
                )));
            }
        }
    }
    if body.len() as u64 != len {
        return Err(program::invalid(format!(
            "the relay served {} bytes past the {len} it named",
            body.len() as u64 - len
        )));
    }
    Ok(body)
}

pub fn part_bytes() -> usize {
    BLOCK_BYTES - abi::encode(&Told::Part(Vec::new())).len()
}

pub(crate) async fn serve(
    ctx: &Ctx,
    stream: &Stream,
    link: LinkId,
    from: &[u8],
    asking: Asking,
) -> Result<(), Error> {
    let blob: BlobId = asking.carriage.blob;
    let Some(held) = ctx.blob_get(blob) else {
        let unheld = program::not_found(format!("this node holds no {blob:?} to serve"));
        let told = Told::Carrying(Err(program::kernel::refusal_from(unheld)));
        return stream.send(ctx, &told).await;
    };
    let op = Op::Serve {
        link,
        fetcher: from.to_vec(),
        asking,
    };
    if let Err(refused) = hosted::land(ctx, &op).await {
        let told = Told::Carrying(Err(program::kernel::refusal_from(refused)));
        return stream.send(ctx, &told).await;
    }
    let told = Told::Carrying(Ok((held.kind.clone(), held.body.len() as u64)));
    stream.send(ctx, &told).await?;
    for part in held.body.chunks(part_bytes()) {
        stream.send(ctx, &Told::Part(part.to_vec())).await?;
    }
    Ok(())
}
