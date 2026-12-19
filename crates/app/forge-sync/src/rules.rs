//! Each op's rule: a mirror's sync walks the other network's proven refs and its own a page at a
//! time, each page pushed with one pack of what it lacks; and the refs and packs this forge answers
//! the networks that mirror it, one live pack per link and repository.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    AccountNumber, Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply as Wanted,
    already_exists, invalid, not_found, unauthorized, unexpected_reply, wrong_state,
};
use crosspond_contract::{Carried, Carrying, Delivery, LinkId};
use forge_contract::RefName;
use forge_sync_protocol::{Answer, Code, Ref, RefsPage};
use gitcore::wire::pktline::{self, Pkt, Reader};
use protocol::{Peer, Protocol};
use store::{PageRequest, PageResponse};

use crate::state::{
    COMMANDS, LIVE, MIRRORS, NEXT_ASK, NEXT_PACK, OPEN, PACKS, PENDING, PROVEN, Pending, WAITING,
};
use crate::{Ahead, BlobId, HashKind, Mirror, Op, Pack, Packing, Syncing};

pub(crate) const PAGE: u32 = crosspond_contract::MAX_PAGE;

fn port() -> String {
    <forge_sync_protocol::ForgeSync as Protocol>::ROLE.to_owned()
}

fn role(ctx: &QueryCtx, name: &str) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(name)?.clone())
}

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    use identity_contract::{Query, Reply};
    let identity = role(ctx, abi::role::IDENTITY)?;
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found("forge-sync holds no account of its own")),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}

fn from_crosspond(ctx: &QueryCtx) -> Result<(), Error> {
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    ctx.sent_by(&crosspond)
}

fn from_our_halo(ctx: &QueryCtx) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let program = ctx.env().program.clone();
    let placed = halo_queue::placed_as(ctx, &key, &program)?.is_some();
    if !placed {
        return Err(unauthorized(format!(
            "only a node {program} is placed on reports the packs it builds"
        )));
    }
    Ok(())
}

fn tell(ctx: &ExecCtx, link: LinkId, op: &forge_sync_protocol::Op) -> Result<(), Error> {
    let account = own_account(ctx)?;
    forge_sync_protocol::send(ctx, link, op, account, None).map(drop)
}

fn book(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let scheduler = role(ctx, abi::role::SCHEDULER)?;
    let booked = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: ctx.env().program.clone(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &booked, Wanted::None);
    Ok(())
}

fn cancel(ctx: &ExecCtx, request: u64) -> Result<(), Error> {
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    let cancelled = crosspond_contract::Op::Cancel { request };
    ctx.emit(crosspond, &cancelled, Wanted::None);
    Ok(())
}

fn exhausted(what: &str) -> Error {
    Error::new(
        ::program::code::EXHAUSTED,
        format!("forge-sync has numbered its last {what}"),
    )
}

fn oid_width(hash: HashKind) -> usize {
    match hash {
        HashKind::Sha1 => 40,
        HashKind::Sha256 => 64,
    }
}

fn refs_after(
    ctx: &QueryCtx,
    repo: String,
    after: Option<String>,
    limit: u32,
) -> Result<(Vec<RefName>, bool), Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let asked = Query::RefsAfter {
        repo,
        after,
        limit: u64::from(limit.clamp(1, PAGE)),
    };
    match ctx.query::<Query, Reply>(&forge, &asked)? {
        Reply::RefsAfter { refs, more, .. } => Ok((refs, more)),
        other => Err(unexpected_reply(&forge, "RefsAfter", &other)),
    }
}

pub(crate) fn refs(
    ctx: &ExecCtx,
    repo: String,
    after: Option<String>,
    limit: u32,
) -> Result<RefsPage, Error> {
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
    if wants.is_empty() {
        return Err(invalid("a pack wants at least one object"));
    }
    let most = PAGE as usize;
    let paged = wants.len() <= most && haves.len() <= most;
    if !paged {
        return Err(invalid(format!(
            "a pack names at most {most} wants and {most} haves, a page of refs each, not {} and {}",
            wants.len(),
            haves.len()
        )));
    }
    refs_after(ctx, repo.clone(), None, 1)?;
    let n = NEXT_PACK.get(ctx)?.unwrap_or(1);
    let next = n.checked_add(1).ok_or_else(|| exhausted("pack"))?;
    let live = (peer.link, repo.clone());
    if let Some(old) = LIVE.get(ctx, &live)? {
        dropped(ctx, old)?;
    }
    NEXT_PACK.put(ctx, &next);
    let row = Pack {
        n,
        link: peer.link,
        ask,
        repo,
        wants,
        haves,
        state: Packing::Open,
    };
    PACKS.put(ctx, &n, &row);
    OPEN.insert(ctx, &n);
    LIVE.put(ctx, &live, &n);
    Ok(n)
}

fn open_pack(ctx: &QueryCtx, n: u64) -> Result<Pack, Error> {
    let row = PACKS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no pack {n} is live on this forge")))?;
    if row.state != Packing::Open {
        return Err(wrong_state(format!("pack {n} is {:?} already", row.state)));
    }
    Ok(row)
}

fn hold_line(n: u64) -> Vec<u8> {
    format!("pack/{n}/").into_bytes()
}

fn dropped(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let Some(old) = PACKS.get(ctx, &n)? else {
        return Ok(());
    };
    if let Packing::Built { pack } = &old.state {
        let crosspond = role(ctx, abi::role::CROSSPOND)?;
        let withdrawn = crosspond_contract::Op::Withdraw {
            link: old.link,
            port: port(),
            blobs: vec![pack.blob],
        };
        ctx.emit(crosspond, &withdrawn, Wanted::None);
        ctx.blob_release_lines(hold_line(n));
    }
    PACKS.remove(ctx, &n);
    OPEN.remove(ctx, &n);
    Ok(())
}

pub(crate) fn built(ctx: &ExecCtx, n: u64, pack: Code) -> Result<(), Error> {
    from_our_halo(ctx)?;
    let mut row = open_pack(ctx, n)?;
    let held = ctx
        .blob_stat(pack.blob)
        .is_some_and(|header| header.len == pack.len);
    if !held {
        return Err(not_found(format!(
            "{:?} of {} bytes is not held here: a built pack is put first",
            pack.blob, pack.len
        )));
    }
    ctx.blob_hold_on(pack.blob, hold_line(n))?;
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    let offer = crosspond_contract::Op::Offer {
        link: row.link,
        port: port(),
        blobs: vec![(pack.blob, pack.len)],
    };
    ctx.emit(crosspond, &offer, Wanted::None);
    OPEN.remove(ctx, &n);
    row.state = Packing::Built { pack: pack.clone() };
    PACKS.put(ctx, &n, &row);
    tell(
        ctx,
        row.link,
        &forge_sync_protocol::Op::Packed { ask: row.ask, pack },
    )
}

pub(crate) fn unbuilt(ctx: &ExecCtx, n: u64, why: String) -> Result<(), Error> {
    from_our_halo(ctx)?;
    let row = open_pack(ctx, n)?;
    tell(
        ctx,
        row.link,
        &forge_sync_protocol::Op::Unpackable { ask: row.ask, why },
    )?;
    PACKS.remove(ctx, &n);
    OPEN.remove(ctx, &n);
    LIVE.remove(ctx, &(row.link, row.repo));
    Ok(())
}

fn mirror_of(ctx: &QueryCtx, local: &str) -> Result<Mirror, Error> {
    MIRRORS
        .get(ctx, &local.to_owned())?
        .ok_or_else(|| not_found(format!("no mirror {local}")))
}

pub(crate) fn mirror(
    ctx: &ExecCtx,
    local: String,
    link: LinkId,
    repo: String,
    hash: HashKind,
) -> Result<(), Error> {
    programs::by_the_vote_or_the_names_holder(ctx, "mirrors another network's repository")?;
    if MIRRORS.has(ctx, &local) {
        return Err(already_exists(format!("mirror {local} exists already")));
    }
    let forge = role(ctx, forge_contract::ROLE)?;
    let create = forge_contract::Op::Create {
        repo: local.clone(),
        hash,
    };
    ctx.emit(forge.clone(), &create, Wanted::None);
    let settings = forge_contract::Settings {
        allow_force: true,
        allow_delete: true,
        ..forge_contract::Settings::default()
    };
    let configure = forge_contract::Op::Configure {
        repo: local.clone(),
        settings,
    };
    ctx.emit(forge, &configure, Wanted::None);
    let row = Mirror {
        local: local.clone(),
        link,
        repo,
        hash,
        state: Syncing::Idle,
        synced: None,
    };
    MIRRORS.put(ctx, &local, &row);
    Ok(())
}

fn told_prefix(whole: &Op, tail: usize) -> Vec<u8> {
    let whole = abi::encode(whole);
    whole[..whole.len() - tail].to_vec()
}

fn answered_told(local: &str, ask: u64) -> Vec<u8> {
    let unknown = Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let tail = abi::encode(&unknown).len();
    let whole = Op::Answered {
        local: local.to_owned(),
        ask,
        delivery: unknown,
    };
    told_prefix(&whole, tail)
}

fn carried_told(local: &str) -> Vec<u8> {
    let unknown = Carried {
        request: 0,
        blob: BlobId::Sha256([0; 32]),
        state: Carrying::Open,
    };
    let tail = abi::encode(&unknown).len();
    let whole = Op::Carried {
        local: local.to_owned(),
        carried: unknown,
    };
    told_prefix(&whole, tail)
}

fn next_ask(ctx: &ExecCtx) -> Result<u64, Error> {
    let asked = NEXT_ASK.get(ctx)?.unwrap_or(1);
    let next = asked.checked_add(1).ok_or_else(|| exhausted("ask"))?;
    NEXT_ASK.put(ctx, &next);
    Ok(asked)
}

fn say(ctx: &ExecCtx, row: &Mirror, ask: u64, op: &forge_sync_protocol::Op) -> Result<(), Error> {
    let account = own_account(ctx)?;
    let told = Some(answered_told(&row.local, ask));
    forge_sync_protocol::send(ctx, row.link, op, account, told).map(drop)
}

fn ask_refs(ctx: &ExecCtx, row: Mirror, after: Option<String>) -> Result<(), Error> {
    let asked = next_ask(ctx)?;
    let op = forge_sync_protocol::Op::Refs {
        repo: row.repo.clone(),
        after: after.clone(),
        limit: PAGE,
    };
    say(ctx, &row, asked, &op)?;
    moved(ctx, row, Syncing::Reading { ask: asked, after })
}

fn cleared(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    let scan = PROVEN.prefix_of(&row.local).limit(u64::from(PAGE));
    for (key, _) in PROVEN.scan(ctx, scan)? {
        PROVEN.remove(ctx, &key);
    }
    COMMANDS.remove(ctx, &row.local);
    if let Syncing::Packing { ask, .. } = &row.state {
        WAITING.remove(ctx, &(row.link, *ask));
    }
    Ok(())
}

fn moved(ctx: &ExecCtx, mut row: Mirror, state: Syncing) -> Result<(), Error> {
    row.state = state;
    MIRRORS.put(ctx, &row.local.clone(), &row);
    Ok(())
}

fn failed(ctx: &ExecCtx, row: Mirror, why: String) -> Result<(), Error> {
    cleared(ctx, &row)?;
    moved(ctx, row, Syncing::Failed { why })
}

fn done(ctx: &ExecCtx, mut row: Mirror) -> Result<(), Error> {
    cleared(ctx, &row)?;
    row.synced = Some(ctx.env().height);
    moved(ctx, row, Syncing::Idle)
}

pub(crate) fn sync(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let row = mirror_of(ctx, &local)?;
    match &row.state {
        Syncing::Idle | Syncing::Failed { .. } => {}
        Syncing::Landing { .. } => {
            return Err(wrong_state(format!(
                "mirror {local} is pushing a page to forge: a sync starts again once forge answers"
            )));
        }
        _ => programs::by_the_vote_or_the_names_holder(ctx, "restarts a sync that has not ended")?,
    }
    if let Syncing::Fetching {
        request: Some(request),
        ..
    } = &row.state
    {
        cancel(ctx, *request)?;
    }
    cleared(ctx, &row)?;
    ask_refs(ctx, row, None)
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    local: String,
    asked: u64,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(row) = MIRRORS.get(ctx, &local)? else {
        return Ok(());
    };
    let current = match &row.state {
        Syncing::Reading { ask, .. } | Syncing::Packing { ask, .. } => *ask == asked,
        _ => false,
    };
    if !current {
        return Ok(());
    }
    let answer = match delivery.result {
        Ok(bytes) => abi::decode::<Answer>(&bytes).map_err(|refusal| refusal.sentence),
        Err(refusal) => Err(refusal.sentence),
    };
    match (row.state.clone(), answer) {
        (Syncing::Reading { after, .. }, Ok(Answer::Refs { refs, next })) => {
            read(ctx, row, after, refs, next)
        }
        (
            Syncing::Packing {
                ask,
                n: None,
                ahead,
            },
            Ok(Answer::Packing { n }),
        ) => {
            let state = Syncing::Packing {
                ask,
                n: Some(n),
                ahead,
            };
            moved(ctx, row, state)
        }
        (_, Ok(other)) => failed(
            ctx,
            row,
            format!("the other network answered {other:?} out of turn"),
        ),
        (_, Err(why)) => failed(ctx, row, why),
    }
}

fn page_fits(
    row: &Mirror,
    after: Option<&str>,
    refs: &[Ref],
    next: Option<&str>,
) -> Result<(), String> {
    if refs.len() > PAGE as usize {
        return Err(format!(
            "the other network answered {} refs, past a page of {PAGE}",
            refs.len()
        ));
    }
    let width = oid_width(row.hash);
    let mut last = after;
    for proven in refs {
        let named = proven.name.starts_with("refs/");
        let sized = proven.oid.len() == width;
        let hexed = proven
            .oid
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        let ordered = last.is_none_or(|last| proven.name.as_str() > last);
        let fits = named && sized && hexed && ordered;
        if !fits {
            return Err(format!(
                "the other network proved {:?} at {:?} after {last:?}: no ref of a repository of {width}-digit ids, in name order",
                proven.name, proven.oid
            ));
        }
        last = Some(proven.name.as_str());
    }
    let resumes = next.is_none_or(|next| Some(next) == last.filter(|_| !refs.is_empty()));
    if !resumes {
        return Err(format!(
            "the other network's next page {next:?} does not resume after its last ref {last:?}"
        ));
    }
    Ok(())
}

fn read(
    ctx: &ExecCtx,
    row: Mirror,
    after: Option<String>,
    refs: Vec<Ref>,
    next: Option<String>,
) -> Result<(), Error> {
    if let Err(why) = page_fits(&row, after.as_deref(), &refs, next.as_deref()) {
        return failed(ctx, row, why);
    }
    for proven in refs {
        PROVEN.put(ctx, &(row.local.clone(), proven.name), &proven.oid);
    }
    book(
        ctx,
        &Op::Compare {
            local: row.local.clone(),
        },
    )?;
    moved(ctx, row, Syncing::Stepping { after, bound: next })
}

fn lower(bound: Option<String>, reach: Option<String>) -> Option<String> {
    match (bound, reach) {
        (Some(bound), Some(reach)) => Some(bound.min(reach)),
        (bound, None) => bound,
        (None, reach) => reach,
    }
}

pub(crate) fn compare(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let row = mirror_of(ctx, &local)?;
    let Syncing::Stepping { after, bound } = row.state.clone() else {
        return Err(wrong_state(format!(
            "mirror {local} is {:?}, not comparing a page of its refs",
            row.state
        )));
    };
    let (held, more) = refs_after(ctx, local.clone(), after, PAGE)?;
    let reach = held.last().filter(|_| more).map(|last| last.name.clone());
    let to = lower(bound.clone(), reach);
    let within = |name: &str| to.as_deref().is_none_or(|to| name <= to);
    let mut mine: BTreeMap<String, String> = held
        .into_iter()
        .filter(|named| within(&named.name))
        .map(|named| (named.name, named.target))
        .collect();
    let zero = "0".repeat(oid_width(row.hash));
    let mut lines = Vec::new();
    let mut wants = BTreeSet::new();
    let mut haves = BTreeSet::new();
    let scan = PROVEN.prefix_of(&local).limit(u64::from(PAGE));
    for ((_, name), new) in PROVEN.scan(ctx, scan)? {
        if !within(&name) {
            break;
        }
        PROVEN.remove(ctx, &(local.clone(), name.clone()));
        let old = mine.remove(&name);
        haves.extend(old.clone());
        if old.as_ref() == Some(&new) {
            continue;
        }
        let old = old.unwrap_or_else(|| zero.clone());
        lines.push(format!("{old} {new} {name}"));
        wants.insert(new);
    }
    for (name, old) in mine {
        lines.push(format!("{old} {zero} {name}"));
        haves.insert(old);
    }
    let ahead = Ahead { to, bound };
    if lines.is_empty() {
        return walked(ctx, row, ahead);
    }
    COMMANDS.put(ctx, &local, &request_of(&lines));
    if wants.is_empty() {
        return land(ctx, row, ahead, None);
    }
    let wants = wants.into_iter().collect();
    let haves = haves.into_iter().collect();
    ask_pack(ctx, row, ahead, wants, haves)
}

fn request_of(lines: &[String]) -> Vec<u8> {
    let mut request = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let said = match at {
            0 => format!("{line}\0report-status"),
            _ => line.clone(),
        };
        pktline::push(&mut request, said.as_bytes());
    }
    request.extend_from_slice(pktline::flush());
    request
}

fn walked(ctx: &ExecCtx, row: Mirror, ahead: Ahead) -> Result<(), Error> {
    let Ahead { to, bound } = ahead;
    let Some(to) = to else {
        return done(ctx, row);
    };
    if bound.as_deref() == Some(to.as_str()) {
        return ask_refs(ctx, row, Some(to));
    }
    book(
        ctx,
        &Op::Compare {
            local: row.local.clone(),
        },
    )?;
    let state = Syncing::Stepping {
        after: Some(to),
        bound,
    };
    moved(ctx, row, state)
}

fn ask_pack(
    ctx: &ExecCtx,
    row: Mirror,
    ahead: Ahead,
    wants: Vec<String>,
    haves: Vec<String>,
) -> Result<(), Error> {
    let asked = next_ask(ctx)?;
    WAITING.put(ctx, &(row.link, asked), &row.local);
    let op = forge_sync_protocol::Op::Pack {
        repo: row.repo.clone(),
        wants,
        haves,
        ask: asked,
    };
    say(ctx, &row, asked, &op)?;
    let state = Syncing::Packing {
        ask: asked,
        n: None,
        ahead,
    };
    moved(ctx, row, state)
}

fn waited(ctx: &ExecCtx, link: LinkId, asked: u64) -> Result<Option<(Mirror, Ahead)>, Error> {
    let local = WAITING.get(ctx, &(link, asked))?.ok_or_else(|| {
        not_found(format!(
            "this network asked no pack {asked} over link {link}"
        ))
    })?;
    WAITING.remove(ctx, &(link, asked));
    let row = mirror_of(ctx, &local)?;
    let ahead = match &row.state {
        Syncing::Packing { ask, ahead, .. } if *ask == asked => Some(ahead.clone()),
        _ => None,
    };
    Ok(ahead.map(|ahead| (row, ahead)))
}

pub(crate) fn packed(ctx: &ExecCtx, peer: &Peer, asked: u64, pack: Code) -> Result<(), Error> {
    let Some((row, ahead)) = waited(ctx, peer.link, asked)? else {
        return Ok(());
    };
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    let request = crosspond_contract::Op::Request {
        link: peer.link,
        port: port(),
        blob: pack.blob,
        len: pack.len,
        told: Some(carried_told(&row.local)),
    };
    let id = ctx.emit(crosspond, &request, Wanted::Wanted);
    let pending = Pending::Request {
        local: row.local.clone(),
        blob: pack.blob,
    };
    PENDING.put(ctx, &id.seq, &pending);
    let state = Syncing::Fetching {
        pack,
        request: None,
        ahead,
    };
    moved(ctx, row, state)
}

pub(crate) fn unpackable(ctx: &ExecCtx, peer: &Peer, asked: u64, why: String) -> Result<(), Error> {
    match waited(ctx, peer.link, asked)? {
        Some((row, _)) => failed(ctx, row, format!("the other network cannot pack it: {why}")),
        None => Ok(()),
    }
}

pub(crate) fn carried(ctx: &ExecCtx, local: String, carried: Carried) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(row) = MIRRORS.get(ctx, &local)? else {
        return Ok(());
    };
    let Syncing::Fetching {
        pack,
        request,
        ahead,
    } = row.state.clone()
    else {
        return Ok(());
    };
    if request != Some(carried.request) {
        return Ok(());
    }
    match carried.state {
        Carrying::Received => land(ctx, row, ahead, Some(pack.blob)),
        Carrying::Failed { why } => failed(ctx, row, format!("fetching the pack failed: {why}")),
        Carrying::Cancelled => failed(ctx, row, "the pack's request was cancelled".to_owned()),
        Carrying::Open | Carrying::Claimed { .. } => Ok(()),
    }
}

fn land(ctx: &ExecCtx, row: Mirror, ahead: Ahead, pack: Option<BlobId>) -> Result<(), Error> {
    let request = COMMANDS.get(ctx, &row.local)?.ok_or_else(|| {
        not_found(format!(
            "mirror {} holds no page of commands to push",
            row.local
        ))
    })?;
    let forge = role(ctx, forge_contract::ROLE)?;
    let push = forge_contract::Op::Push {
        repo: row.local.clone(),
        request,
        pack,
    };
    let id = ctx.emit(forge, &push, Wanted::Wanted);
    let pending = Pending::Push {
        local: row.local.clone(),
    };
    PENDING.put(ctx, &id.seq, &pending);
    moved(ctx, row, Syncing::Landing { ahead })
}

fn pushed(ctx: &ExecCtx, row: Mirror, ahead: Ahead, report: &[u8]) -> Result<(), Error> {
    let mut refused = Vec::new();
    for pkt in Reader::new(report) {
        let Ok(Pkt::Data(line)) = pkt else {
            continue;
        };
        let line = String::from_utf8_lossy(pktline::strip_newline(line)).into_owned();
        let fine = line == "unpack ok" || line.starts_with("ok ");
        if !fine {
            refused.push(line);
        }
    }
    if !refused.is_empty() {
        return failed(ctx, row, format!("forge's report: {}", refused.join("; ")));
    }
    COMMANDS.remove(ctx, &row.local);
    match walked(ctx, row.clone(), ahead) {
        Ok(()) => Ok(()),
        Err(error) => failed(ctx, row, error.message),
    }
}

fn requested(ctx: &ExecCtx, local: &str, blob: BlobId, outcome: &Outcome) -> Result<(), Error> {
    let row = MIRRORS.get(ctx, &local.to_owned())?;
    let fetching = row.as_ref().and_then(|row| match &row.state {
        Syncing::Fetching {
            pack,
            request: None,
            ahead,
        } if pack.blob == blob => Some((pack.clone(), ahead.clone())),
        _ => None,
    });
    match (row, fetching, outcome) {
        (Some(row), Some((pack, ahead)), Outcome::Applied { output }) => {
            let request: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
            let state = Syncing::Fetching {
                pack,
                request: Some(request),
                ahead,
            };
            moved(ctx, row, state)
        }
        (Some(row), Some(_), Outcome::Rejected(refused)) => failed(
            ctx,
            row,
            format!("crosspond refused the pack's request: {}", refused.message),
        ),
        (_, None, Outcome::Applied { output }) => {
            let request: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
            cancel(ctx, request)
        }
        _ => Ok(()),
    }
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(pending) = PENDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    PENDING.remove(ctx, &id.seq);
    let local = match pending {
        Pending::Request { local, blob } => return requested(ctx, &local, blob, outcome),
        Pending::Push { local } => local,
    };
    let Some(row) = MIRRORS.get(ctx, &local)? else {
        return Ok(());
    };
    let Syncing::Landing { ahead } = row.state.clone() else {
        return Ok(());
    };
    match outcome {
        Outcome::Applied { output } => pushed(ctx, row, ahead, output),
        Outcome::Rejected(refused) => failed(
            ctx,
            row,
            format!("forge refused the push: {}", refused.message),
        ),
    }
}

pub(crate) fn mirrors(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Mirror>, Error> {
    let rows = MIRRORS.range(ctx, page)?;
    Ok(PageResponse {
        height: rows.height,
        items: rows.items.into_iter().map(|(_, row)| row).collect(),
        next: rows.next,
    })
}
