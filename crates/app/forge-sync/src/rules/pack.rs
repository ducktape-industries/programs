//! The forge being mirrored, for whoever may copy the repository asked for (`sharing`): what it is, its
//! refs a page at a time, and one live pack per link and repository, begun by one node, held part by
//! part, told built, and let go when its asker says so, asks another, may copy it no longer, or the node
//! that began it ends without it.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, wrong_state};
use crosspond_trait::LinkId;
use forge_sync_protocol::{Code, PAGE, PackOf, Ref, RefsPage, RepoIs, asks_whole_packs};
use protocol::Peer;

use super::{
    PORT, exhausted, hears_it_close, link_is_open, notice, refs_after, refs_named, repo_of, sharing,
};
use abi::role::halo::MAX_PAGE;

use crate::state::{LIVE, NEXT_PACK, OFFERED, OPEN, PACKS};
use crate::{Pack, Packing};

pub(crate) fn repo(ctx: &ExecCtx, peer: &Peer, name: &str) -> Result<Option<RepoIs>, Error> {
    if !sharing::may_copy_or_wishes(ctx, peer, name)? {
        return Ok(None);
    }
    let held = repo_of(ctx, name)?;
    Ok(Some(RepoIs {
        hash: held.hash,
        head: String::from_utf8_lossy(&held.settings.head).into_owned(),
    }))
}

pub(crate) fn refs(
    ctx: &ExecCtx,
    peer: &Peer,
    repo: String,
    after: Option<String>,
    limit: u32,
) -> Result<RefsPage, Error> {
    sharing::may_copy(ctx, peer, &repo)?;
    let (named, more) = refs_after(ctx, repo, after, limit)?;
    let next = named.last().filter(|_| more).map(|last| last.name.clone());
    let refs = named
        .into_iter()
        .map(|named| Ref {
            name: named.name,
            oid: named.target,
        })
        .collect();
    Ok(RefsPage { refs, next })
}

pub(crate) fn pack(
    ctx: &ExecCtx,
    peer: &Peer,
    repo: String,
    wants: Vec<String>,
    haves: Vec<String>,
    ask: u64,
) -> Result<u64, Error> {
    sharing::may_copy_by_id(ctx, peer, &repo)?;
    paged(wants.len(), haves.len())?;
    repo_of(ctx, &repo)?;
    opened(ctx, peer, repo, wants, haves, ask)
}

/// A pack of what the refs named stand at now, whatever they stood at as the asker read them. One that
/// is gone since is left out.
pub(crate) fn pack_refs(
    ctx: &ExecCtx,
    peer: &Peer,
    repo: String,
    names: Vec<String>,
    haves: Vec<String>,
    ask: u64,
) -> Result<PackOf, Error> {
    sharing::may_copy(ctx, peer, &repo)?;
    paged(names.len(), haves.len())?;
    let refs: Vec<Ref> = refs_named(ctx, repo.clone(), &names)?
        .into_iter()
        .map(|named| Ref {
            name: String::from_utf8_lossy(&named.name).into_owned(),
            oid: named.target,
        })
        .collect();
    if refs.is_empty() {
        return Err(not_found(format!(
            "none of the refs asked stands in {repo} any more: start the sync again"
        )));
    }
    let wants: BTreeSet<String> = refs.iter().map(|named| named.oid.clone()).collect();
    let n = opened(ctx, peer, repo, wants.into_iter().collect(), haves, ask)?;
    Ok(PackOf { n, refs })
}

fn paged(wants: usize, haves: usize) -> Result<(), Error> {
    if wants == 0 {
        return Err(invalid("a pack wants at least one object"));
    }
    let most = PAGE as usize;
    match wants <= most && haves <= most {
        true => Ok(()),
        false => Err(invalid(format!(
            "a pack names at most {most} wants and {most} haves, not {wants} and {haves}"
        ))),
    }
}

fn opened(
    ctx: &ExecCtx,
    peer: &Peer,
    repo: String,
    wants: Vec<String>,
    haves: Vec<String>,
    ask: u64,
) -> Result<u64, Error> {
    let (placed, more) = halo_queue::slots(ctx, None, MAX_PAGE)?;
    let runs_nowhere = placed.is_empty() & more.is_none();
    if runs_nowhere {
        return Err(wrong_state(
            "no computer of the network it is copied from sends repositories yet: its people choose one in Software, under Repository mirrors, and then it can be fetched again",
        ));
    }
    let heard = protocol::common::<forge_sync_protocol::Op>(ctx, peer.link)?;
    let spoken = heard.unwrap_or(peer.version);
    let n = NEXT_PACK.get(ctx)?.unwrap_or(1);
    let next = n.checked_add(1).ok_or_else(|| exhausted("pack"))?;
    if let Some(old) = live(ctx, peer.link, &repo)? {
        let replaced = forge_sync_protocol::Op::Unpackable {
            ask: old.ask,
            why: format!("a newer ask of {repo} over this link took its place"),
        };
        notice(ctx, old.link, &replaced)?;
        dropped(ctx, &old)?;
    }
    NEXT_PACK.put(ctx, &next);
    LIVE.put(ctx, &(peer.link, repo.clone()), &n);
    OPEN.insert(ctx, &n);
    let row = Pack {
        n,
        link: peer.link,
        ask,
        repo,
        wants,
        haves,
        whole: asks_whole_packs(&spoken),
        state: Packing::Open,
    };
    PACKS.put(ctx, &n, &row);
    hears_it_close(ctx, peer.link)?;
    Ok(n)
}

pub(crate) fn let_go(ctx: &ExecCtx, peer: &Peer, repo: &str, ask: u64) -> Result<(), Error> {
    match live(ctx, peer.link, repo)? {
        Some(row) if row.ask == ask => dropped(ctx, &row),
        _ => Ok(()),
    }
}

fn live(ctx: &QueryCtx, link: LinkId, repo: &str) -> Result<Option<Pack>, Error> {
    match LIVE.get(ctx, &(link, repo.to_owned()))? {
        Some(n) => PACKS.get(ctx, &n),
        None => Ok(None),
    }
}

fn pack_of(ctx: &QueryCtx, n: u64) -> Result<Pack, Error> {
    PACKS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no pack {n} is live on this forge")))
}

fn our_node(ctx: &QueryCtx) -> Result<Vec<u8>, Error> {
    let key = ctx.env().signer()?;
    if halo_queue::placed_on(ctx, &key)?.is_none() {
        return Err(unauthorized(format!(
            "only a node {} is placed on builds its packs",
            ctx.env().program
        )));
    }
    Ok(key)
}

fn begun_here(ctx: &QueryCtx, n: u64) -> Result<(Pack, Vec<u8>, Vec<Code>), Error> {
    let key = our_node(ctx)?;
    let row = pack_of(ctx, n)?;
    match row.state.clone() {
        Packing::Begun { node, parts } if node == key => Ok((row, node, parts)),
        state => Err(wrong_state(format!(
            "pack {n} is {state:?}, not begun by this node"
        ))),
    }
}

pub(crate) fn begin(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let node = our_node(ctx)?;
    let mut row = pack_of(ctx, n)?;
    let free = match &row.state {
        Packing::Open => true,
        Packing::Begun { node: by, .. } => halo_queue::placed_on(ctx, by)?.is_none(),
        Packing::Built { .. } => false,
    };
    if !free {
        return Err(wrong_state(format!(
            "pack {n} is {:?}: a node begins an open pack, or one whose node forge-sync is placed on no more",
            row.state
        )));
    }
    ctx.blob_release_lines(lines_of(n));
    row.state = Packing::Begun {
        node,
        parts: Vec::new(),
    };
    PACKS.put(ctx, &n, &row);
    Ok(())
}

fn lines_of(n: u64) -> Vec<u8> {
    format!("pack/{n}/").into_bytes()
}

pub(crate) fn part(ctx: &ExecCtx, n: u64, part: Code) -> Result<(), Error> {
    let (mut row, node, mut parts) = begun_here(ctx, n)?;
    let second_of_a_whole = row.whole && !parts.is_empty();
    if second_of_a_whole {
        return Err(invalid(format!(
            "pack {n} was asked as one blob, in the protocol's first version"
        )));
    }
    let held = ctx
        .blob_stat(part.blob)
        .is_some_and(|header| header.len == part.len);
    if !held {
        return Err(invalid(format!(
            "{:?} of {} bytes is not held here: a part is put first",
            part.blob, part.len
        )));
    }
    let line = [lines_of(n), parts.len().to_string().into_bytes()].concat();
    ctx.blob_hold_on(part.blob, line)?;
    parts.push(part);
    row.state = Packing::Begun { node, parts };
    PACKS.put(ctx, &n, &row);
    Ok(())
}

pub(crate) fn built(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (mut row, _, parts) = begun_here(ctx, n)?;
    let Some(first) = parts.first().cloned() else {
        return Err(invalid(format!("pack {n} holds no part yet")));
    };
    let ask = row.ask;
    let told = match row.whole {
        true => forge_sync_protocol::Op::Packed { ask, pack: first },
        false => forge_sync_protocol::Op::Parts {
            ask,
            parts: parts.clone(),
        },
    };
    if !link_is_open(ctx, row.link)? {
        return dropped(ctx, &row);
    }
    let offered = parts.iter().map(|part| (part.blob, part.len)).collect();
    crosspond_trait::offer(ctx, row.link, PORT, offered)?;
    for part in &parts {
        OFFERED.insert(ctx, &(row.link, abi::encode(&part.blob), n));
    }
    OPEN.remove(ctx, &n);
    row.state = Packing::Built { parts };
    PACKS.put(ctx, &n, &row);
    notice(ctx, row.link, &told)
}

pub(crate) fn unbuilt(ctx: &ExecCtx, n: u64, why: String) -> Result<(), Error> {
    let (row, ..) = begun_here(ctx, n)?;
    let told = forge_sync_protocol::Op::Unpackable { ask: row.ask, why };
    notice(ctx, row.link, &told)?;
    dropped(ctx, &row)
}

/// Its asker may copy the repository no longer.
pub(super) fn taken_back(ctx: &ExecCtx, n: u64, why: &str) -> Result<(), Error> {
    let row = pack_of(ctx, n)?;
    let told = forge_sync_protocol::Op::Unpackable {
        ask: row.ask,
        why: why.to_owned(),
    };
    notice(ctx, row.link, &told)?;
    dropped(ctx, &row)
}

pub(super) fn unasked(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    dropped(ctx, &pack_of(ctx, n)?)
}

fn dropped(ctx: &ExecCtx, row: &Pack) -> Result<(), Error> {
    if let Packing::Built { parts } = &row.state {
        withdrawn(ctx, row, parts)?;
    }
    ctx.blob_release_lines(lines_of(row.n));
    PACKS.remove(ctx, &row.n);
    OPEN.remove(ctx, &row.n);
    LIVE.remove(ctx, &(row.link, row.repo.clone()));
    Ok(())
}

fn withdrawn(ctx: &ExecCtx, row: &Pack, parts: &[Code]) -> Result<(), Error> {
    let mut blobs = Vec::new();
    for part in parts {
        let offer = (row.link, abi::encode(&part.blob));
        OFFERED.remove(ctx, &(offer.0, offer.1.clone(), row.n));
        let still_offered = OFFERED.scan(ctx, OFFERED.prefix_of(&offer).limit(1))?;
        if still_offered.is_empty() {
            blobs.push(part.blob);
        }
    }
    if blobs.is_empty() {
        return Ok(());
    }
    crosspond_trait::withdraw_offers(ctx, row.link, PORT, blobs)
}
