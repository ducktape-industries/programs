//! The mirroring network: each mirror's sync asks what the other repository is, makes or sets the
//! local one to match, walks both sides' refs a page at a time, and lands each page with one pack of
//! what it lacks, fetched and staged part by part.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, already_exists, code, not_found,
    unexpected_reply, wrong_state,
};
use crosspond_contract::{Carried, Carrying, Delivery, LinkId};
use forge_contract::Repo;
use forge_sync_protocol::{Answer, Code, PAGE, Ref, asks_whole_packs};
use gitcore::server::valid_ref_name;
use gitcore::wire::pktline::{self, Pkt, Reader};
use protocol::Peer;
use store::{PageRequest, PageResponse};

use super::{
    book, exhausted, notice, own_account, port, refs_after, repo_of, role, tried_at_crosspond,
    untold, watched,
};
use crate::state::{COMMANDS, MIRRORS, NEXT_ASK, PENDING, PROVEN, Pending, WAITING};
use crate::{Ahead, BlobId, HashKind, Mirror, Op, Syncing};

fn from_crosspond(ctx: &QueryCtx) -> Result<(), Error> {
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    ctx.sent_by(&crosspond)
}

fn to_forge(ctx: &ExecCtx, op: &forge_contract::Op, pending: Option<Pending>) -> Result<(), Error> {
    let forge = role(ctx, forge_contract::ROLE)?;
    let Some(pending) = pending else {
        ctx.emit(forge, op, Wanted::None);
        return Ok(());
    };
    let id = ctx.emit(forge, op, Wanted::Wanted);
    PENDING.put(ctx, &id.seq, &pending);
    Ok(())
}

fn hash_name(hash: HashKind) -> &'static str {
    match hash {
        HashKind::Sha1 => "sha1",
        HashKind::Sha256 => "sha256",
    }
}

fn oid_width(hash: HashKind) -> usize {
    match hash {
        HashKind::Sha1 => 40,
        HashKind::Sha256 => 64,
    }
}

fn mirror_of(ctx: &QueryCtx, local: &str) -> Result<Mirror, Error> {
    MIRRORS
        .get(ctx, &local.to_owned())?
        .ok_or_else(|| not_found(format!("no mirror {local}")))
}

fn local_repo(ctx: &QueryCtx, local: &str) -> Result<Option<Repo>, Error> {
    let repo = match repo_of(ctx, local) {
        Ok(repo) => repo,
        Err(error) if error.code == code::NOT_FOUND => return Ok(None),
        Err(error) => return Err(error),
    };
    if repo.owner.account() != Some(own_account(ctx)?) {
        return Err(already_exists(format!(
            "this forge holds {local} already, another account's repository: a mirror takes a name of its own"
        )));
    }
    Ok(Some(repo))
}

fn mirrored(ctx: &QueryCtx, local: &str) -> Result<Repo, Error> {
    local_repo(ctx, local)?
        .ok_or_else(|| not_found(format!("this forge holds no repository of mirror {local}")))
}

pub(crate) fn mirror(
    ctx: &ExecCtx,
    local: String,
    link: LinkId,
    repo: String,
) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(
        ctx,
        "mirrors another network's repository",
    )?;
    if MIRRORS.has(ctx, &local) {
        return Err(already_exists(format!("mirror {local} exists already")));
    }
    local_repo(ctx, &local)?;
    let row = Mirror {
        local,
        link,
        repo,
        state: Syncing::Idle,
        synced: None,
    };
    start(ctx, row)
}

pub(crate) fn repoint(
    ctx: &ExecCtx,
    local: String,
    link: LinkId,
    repo: String,
) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(
        ctx,
        "points a mirror at another repository",
    )?;
    let mut row = mirror_of(ctx, &local)?;
    stopped(ctx, &row)?;
    row.link = link;
    row.repo = repo;
    start(ctx, row)
}

pub(crate) fn end(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(ctx, "ends a mirror")?;
    let row = mirror_of(ctx, &local)?;
    stopped(ctx, &row)?;
    MIRRORS.remove(ctx, &local);
    let held = match local_repo(ctx, &local) {
        Ok(held) => held,
        Err(error) if error.code == code::ALREADY_EXISTS => None,
        Err(error) => return Err(error),
    };
    let to_archive = held.is_some() && !archived(ctx, &local)?;
    if !to_archive {
        return Ok(());
    }
    let archive = forge_contract::Op::Archive {
        repo: local,
        archived: true,
    };
    to_forge(ctx, &archive, None)
}

pub(crate) fn sync(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let row = mirror_of(ctx, &local)?;
    let ended = matches!(row.state, Syncing::Idle | Syncing::Failed { .. });
    if !ended {
        programs_contract::by_the_vote_or_the_names_holder(
            ctx,
            "restarts a sync that has not ended",
        )?;
    }
    stopped(ctx, &row)?;
    start(ctx, row)
}

fn stopped(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    match &row.state {
        Syncing::Making { .. } | Syncing::Staging { .. } | Syncing::Landing { .. } => {
            Err(wrong_state(format!(
                "mirror {} waits on forge, which answers in this block or the next: send this again then",
                row.local
            )))
        }
        _ => {
            fetch_cancelled(ctx, row)?;
            stages_given_up(ctx, row)?;
            cleared(ctx, row)
        }
    }
}

fn fetch_cancelled(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    match row.state {
        Syncing::Fetching {
            request: Some(request),
            ..
        } => tried_at_crosspond(ctx, &crosspond_contract::Op::Cancel { request }),
        _ => Ok(()),
    }
}

fn holds_stages(row: &Mirror) -> bool {
    match row.state {
        Syncing::Fetching { at, .. } | Syncing::Staging { at, .. } => at > 0,
        Syncing::Landing { .. } => true,
        _ => false,
    }
}

fn stages_given_up(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    match holds_stages(row) {
        true => unstage(ctx, row.local.clone()),
        false => Ok(()),
    }
}

fn unstage(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let op = forge_contract::Op::Unstage {
        repo: local.clone(),
    };
    to_forge(ctx, &op, Some(Pending::Unstage { local }))
}

fn unstaged(ctx: &ExecCtx, local: String, outcome: &Outcome) -> Result<(), Error> {
    let Outcome::Applied { output } = outcome else {
        return Ok(());
    };
    let more: bool = abi::decode(output).map_err(::program::kernel::error_from)?;
    let another_sync_stages = MIRRORS.get(ctx, &local)?.as_ref().is_some_and(holds_stages);
    match (more, another_sync_stages) {
        (true, false) => unstage(ctx, local),
        _ => Ok(()),
    }
}

fn start(ctx: &ExecCtx, row: Mirror) -> Result<(), Error> {
    let heard = protocol::heard::<forge_sync_protocol::ForgeSync>(ctx, row.link)?;
    let spoken = protocol::chosen::<forge_sync_protocol::ForgeSync>(&heard);
    if spoken.as_ref().is_some_and(asks_whole_packs) {
        return Err(Error::new(
            code::NOT_YET,
            format!(
                "the network over link {} speaks the first version of forge-sync's protocol, which tells no repository's hash and head: it is mirrored once it runs a newer forge-sync",
                row.link
            ),
        ));
    }
    let asked = next_ask(ctx)?;
    let op = forge_sync_protocol::Op::Repo {
        repo: row.repo.clone(),
    };
    say(ctx, &row, asked, &op)?;
    moved(ctx, row, Syncing::Asking { ask: asked })
}

fn archived(ctx: &QueryCtx, local: &str) -> Result<bool, Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let asked = Query::Archived {
        repo: local.to_owned(),
    };
    match ctx.query::<Query, Reply>(&forge, &asked)? {
        Reply::Archived { archived, .. } => Ok(archived),
        other => Err(unexpected_reply(&forge, "Archived", &other)),
    }
}

fn known(ctx: &ExecCtx, row: Mirror, hash: HashKind, head: String) -> Result<(), Error> {
    if !valid_ref_name(head.as_bytes()) {
        let why = format!("the other network answered the head {head:?}, no ref's name");
        return failed(ctx, row, why);
    }
    let held = match local_repo(ctx, &row.local) {
        Ok(held) => held,
        Err(error) => return failed(ctx, row, error.message),
    };
    let Some(held) = held else {
        let create = forge_contract::Op::Create {
            repo: row.local.clone(),
            hash,
        };
        let pending = Pending::Create {
            local: row.local.clone(),
        };
        to_forge(ctx, &create, Some(pending))?;
        return moved(ctx, row, Syncing::Making { head });
    };
    if held.hash != hash {
        let why = format!(
            "{} holds {} objects and the other repository {}: end this mirror and make one under another name",
            row.local,
            hash_name(held.hash),
            hash_name(hash)
        );
        return failed(ctx, row, why);
    }
    if archived(ctx, &row.local)? {
        let restore = forge_contract::Op::Archive {
            repo: row.local.clone(),
            archived: false,
        };
        to_forge(ctx, &restore, None)?;
    }
    let settings = settings_of(&head);
    if held.settings != settings {
        configure(ctx, &row.local, settings)?;
    }
    ask_refs(ctx, row, None)
}

fn settings_of(head: &str) -> forge_contract::Settings {
    forge_contract::Settings {
        head: head.as_bytes().to_vec(),
        allow_force: true,
        allow_delete: true,
    }
}

fn configure(ctx: &ExecCtx, local: &str, settings: forge_contract::Settings) -> Result<(), Error> {
    let configure = forge_contract::Op::Configure {
        repo: local.to_owned(),
        settings,
    };
    to_forge(ctx, &configure, None)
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
    if let Some(why) = untold(ctx, row.link, &op)? {
        return failed(ctx, row, why);
    }
    say(ctx, &row, asked, &op)?;
    moved(ctx, row, Syncing::Reading { ask: asked, after })
}

fn cleared(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    let scan = PROVEN.prefix_of(&row.local).limit(u64::from(PAGE));
    for (key, _) in PROVEN.scan(ctx, scan)? {
        PROVEN.remove(ctx, &key);
    }
    COMMANDS.remove(ctx, &row.local);
    match &row.state {
        Syncing::Packing { ask, .. }
        | Syncing::Fetching { ask, .. }
        | Syncing::Staging { ask, .. } => pack_let_go(ctx, row, *ask),
        _ => Ok(()),
    }
}

fn pack_let_go(ctx: &ExecCtx, row: &Mirror, ask: u64) -> Result<(), Error> {
    WAITING.remove(ctx, &(row.link, ask));
    let op = forge_sync_protocol::Op::LetGo {
        repo: row.repo.clone(),
        ask,
    };
    notice(ctx, row.link, &op)
}

fn moved(ctx: &ExecCtx, mut row: Mirror, state: Syncing) -> Result<(), Error> {
    row.state = state;
    MIRRORS.put(ctx, &row.local.clone(), &row);
    Ok(())
}

fn failed(ctx: &ExecCtx, row: Mirror, why: String) -> Result<(), Error> {
    stages_given_up(ctx, &row)?;
    cleared(ctx, &row)?;
    moved(ctx, row, Syncing::Failed { why })
}

fn done(ctx: &ExecCtx, mut row: Mirror) -> Result<(), Error> {
    cleared(ctx, &row)?;
    row.synced = Some(ctx.env().height);
    moved(ctx, row, Syncing::Idle)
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
        Syncing::Asking { ask } | Syncing::Reading { ask, .. } | Syncing::Packing { ask, .. } => {
            *ask == asked
        }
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
        (Syncing::Asking { .. }, Ok(Answer::Repo { hash, head })) => known(ctx, row, hash, head),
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
    hash: HashKind,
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
    let width = oid_width(hash);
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
    let repo = match mirrored(ctx, &row.local) {
        Ok(repo) => repo,
        Err(error) => return failed(ctx, row, error.message),
    };
    if let Err(why) = page_fits(repo.hash, after.as_deref(), &refs, next.as_deref()) {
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
    let repo = match mirrored(ctx, &local) {
        Ok(repo) => repo,
        Err(error) => return failed(ctx, row, error.message),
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
    let zero = "0".repeat(oid_width(repo.hash));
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
    let haves = with_more_held(ctx, &local, &repo, haves)?;
    let lacked: Vec<String> = wants.difference(&haves).cloned().collect();
    if lacked.is_empty() {
        return land(ctx, row, ahead, None);
    }
    ask_pack(ctx, row, ahead, lacked, haves.into_iter().collect())
}

fn with_more_held(
    ctx: &QueryCtx,
    local: &str,
    repo: &Repo,
    mut haves: BTreeSet<String>,
) -> Result<BTreeSet<String>, Error> {
    let most = PAGE as usize;
    let head = head_target(ctx, local, &repo.settings.head)?;
    let (first, _) = refs_after(ctx, local.to_owned(), None, PAGE)?;
    for held in head
        .into_iter()
        .chain(first.into_iter().map(|named| named.target))
    {
        if haves.len() >= most {
            break;
        }
        haves.insert(held);
    }
    Ok(haves)
}

fn head_target(ctx: &QueryCtx, local: &str, head: &[u8]) -> Result<Option<String>, Error> {
    use forge_contract::{Query, Reply};
    let forge = role(ctx, forge_contract::ROLE)?;
    let head = String::from_utf8_lossy(head).into_owned();
    let asked = Query::RefNames {
        repo: local.to_owned(),
        prefix: head.clone(),
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    match ctx.query::<Query, Reply>(&forge, &asked)? {
        Reply::RefNames { page, .. } => Ok(page
            .items
            .into_iter()
            .find(|named| named.name == head)
            .map(|named| named.target)),
        other => Err(unexpected_reply(&forge, "RefNames", &other)),
    }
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
    let op = forge_sync_protocol::Op::Pack {
        repo: row.repo.clone(),
        wants,
        haves,
        ask: asked,
    };
    if let Some(why) = untold(ctx, row.link, &op)? {
        return failed(ctx, row, why);
    }
    WAITING.put(ctx, &(row.link, asked), &row.local);
    watched(ctx, row.link)?;
    say(ctx, &row, asked, &op)?;
    let state = Syncing::Packing {
        ask: asked,
        n: None,
        ahead,
    };
    moved(ctx, row, state)
}

fn waiting(ctx: &QueryCtx, link: LinkId, asked: u64) -> Result<Mirror, Error> {
    let local = WAITING.get(ctx, &(link, asked))?.ok_or_else(|| {
        not_found(format!(
            "this network asked no pack {asked} over link {link}"
        ))
    })?;
    mirror_of(ctx, &local)
}

pub(crate) fn parts(ctx: &ExecCtx, peer: &Peer, asked: u64, parts: Vec<Code>) -> Result<(), Error> {
    let row = waiting(ctx, peer.link, asked)?;
    match row.state.clone() {
        Syncing::Packing { ahead, .. } => fetch(ctx, row, asked, parts, 0, ahead),
        _ => Ok(()),
    }
}

fn fetch(
    ctx: &ExecCtx,
    row: Mirror,
    ask: u64,
    parts: Vec<Code>,
    at: u32,
    ahead: Ahead,
) -> Result<(), Error> {
    let Some(part) = parts.get(at as usize).cloned() else {
        let why = "the other network told a pack of no parts".to_owned();
        return failed(ctx, row, why);
    };
    let crosspond = role(ctx, abi::role::CROSSPOND)?;
    let request = crosspond_contract::Op::Request {
        link: row.link,
        port: port(),
        blob: part.blob,
        len: part.len,
        told: Some(carried_told(&row.local)),
    };
    let id = ctx.emit(crosspond, &request, Wanted::Wanted);
    let pending = Pending::Request {
        local: row.local.clone(),
        blob: part.blob,
    };
    PENDING.put(ctx, &id.seq, &pending);
    let state = Syncing::Fetching {
        ask,
        parts,
        at,
        request: None,
        ahead,
    };
    moved(ctx, row, state)
}

pub(super) fn unanswered(ctx: &ExecCtx, local: &str, link: LinkId) -> Result<(), Error> {
    let Some(row) = MIRRORS.get(ctx, &local.to_owned())? else {
        return Ok(());
    };
    fetch_cancelled(ctx, &row)?;
    let why = format!("link {link} closed before the other network's pack came");
    failed(ctx, row, why)
}

pub(crate) fn unpackable(ctx: &ExecCtx, peer: &Peer, asked: u64, why: String) -> Result<(), Error> {
    let mut row = waiting(ctx, peer.link, asked)?;
    fetch_cancelled(ctx, &row)?;
    stages_given_up(ctx, &row)?;
    WAITING.remove(ctx, &(peer.link, asked));
    row.state = Syncing::Idle;
    failed(ctx, row, format!("the other network cannot pack it: {why}"))
}

pub(crate) fn carried(ctx: &ExecCtx, local: String, carried: Carried) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(row) = MIRRORS.get(ctx, &local)? else {
        return Ok(());
    };
    let Syncing::Fetching {
        ask,
        parts,
        at,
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
        Carrying::Received => received(ctx, row, ask, parts, at, ahead),
        Carrying::Failed { why } => failed(ctx, row, format!("fetching the pack failed: {why}")),
        Carrying::Cancelled => failed(ctx, row, "the pack's request was cancelled".to_owned()),
        Carrying::Open | Carrying::Claimed { .. } => Ok(()),
    }
}

fn received(
    ctx: &ExecCtx,
    row: Mirror,
    ask: u64,
    parts: Vec<Code>,
    at: u32,
    ahead: Ahead,
) -> Result<(), Error> {
    let part = parts[at as usize].blob;
    let is_last = at as usize + 1 == parts.len();
    if is_last {
        pack_let_go(ctx, &row, ask)?;
        return land(ctx, row, ahead, Some(part));
    }
    let stage = forge_contract::Op::Stage {
        repo: row.local.clone(),
        pack: part,
    };
    let pending = Pending::Stage {
        local: row.local.clone(),
    };
    to_forge(ctx, &stage, Some(pending))?;
    let state = Syncing::Staging {
        ask,
        parts,
        at,
        ahead,
    };
    moved(ctx, row, state)
}

fn land(ctx: &ExecCtx, row: Mirror, ahead: Ahead, pack: Option<BlobId>) -> Result<(), Error> {
    let request = COMMANDS.get(ctx, &row.local)?.ok_or_else(|| {
        not_found(format!(
            "mirror {} holds no page of commands to push",
            row.local
        ))
    })?;
    let push = forge_contract::Op::Push {
        repo: row.local.clone(),
        request,
        pack,
    };
    let pending = Pending::Push {
        local: row.local.clone(),
    };
    to_forge(ctx, &push, Some(pending))?;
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
    let fetching = row.and_then(|row| match row.state.clone() {
        Syncing::Fetching {
            ask,
            parts,
            at,
            request: None,
            ahead,
        } if parts[at as usize].blob == blob => Some((row, ask, parts, at, ahead)),
        _ => None,
    });
    match (fetching, outcome) {
        (Some((row, ask, parts, at, ahead)), Outcome::Applied { output }) => {
            let request: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
            let state = Syncing::Fetching {
                ask,
                parts,
                at,
                request: Some(request),
                ahead,
            };
            moved(ctx, row, state)
        }
        (Some((row, ..)), Outcome::Rejected(refused)) => failed(
            ctx,
            row,
            format!("crosspond refused the pack's request: {}", refused.message),
        ),
        (None, Outcome::Applied { output }) => {
            let request: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
            tried_at_crosspond(ctx, &crosspond_contract::Op::Cancel { request })
        }
        (None, Outcome::Rejected(_)) => Ok(()),
    }
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(pending) = PENDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    PENDING.remove(ctx, &id.seq);
    let (local, asked) = match pending {
        Pending::Request { local, blob } => return requested(ctx, &local, blob, outcome),
        Pending::Unstage { local } => return unstaged(ctx, local, outcome),
        Pending::Push { local } => (local, "push"),
        Pending::Create { local } => (local, "new repository"),
        Pending::Stage { local } => (local, "part of a pack"),
    };
    let Some(row) = MIRRORS.get(ctx, &local)? else {
        return Ok(());
    };
    let output = match outcome {
        Outcome::Applied { output } => output,
        Outcome::Rejected(refused) => {
            let why = format!("forge refused the {asked}: {}", refused.message);
            return failed(ctx, row, why);
        }
    };
    match row.state.clone() {
        Syncing::Making { head } => {
            configure(ctx, &local, settings_of(&head))?;
            ask_refs(ctx, row, None)
        }
        Syncing::Staging {
            ask,
            parts,
            at,
            ahead,
        } => fetch(ctx, row, ask, parts, at + 1, ahead),
        Syncing::Landing { ahead } => pushed(ctx, row, ahead, output),
        _ => Ok(()),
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
