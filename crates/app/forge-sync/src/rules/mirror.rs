//! The mirroring network: each mirror's sync asks what the other repository is, makes or sets the
//! local one to match, walks both sides' refs a page at a time, and lands each page with one pack of
//! what it lacks, fetched part by part and taken by forge a run at a time.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    Error, ExecCtx, MessageId, Outcome, QueryCtx, Reply as Wanted, already_exists, code, not_found,
    unexpected_reply, wrong_state,
};
use awaits_role::{Ending, Ends as _, WorkEnd};
use crosspond_trait::{Carried, Carrying, Delivery, LinkId, needs_role_open};
use forge_contract::{PackFrom, Received, RefMove, Repo, hash_of};
use forge_sync_protocol::{Answer, Code, PAGE, Ref};
use gitcore::server::valid_ref_name;
use gitcore::wire::pktline;
use gitcore::wire::receive::parse_request;
use protocol::Peer;
use scheduler_role::again_next_block;
use store::{PageRequest, PageResponse};

use super::{
    PORT, copies, exhausted, hears_it_close, notice, own_account, refs_after, repo_of, role,
};
use crate::state::{
    COMMANDS, CUT, MIRRORS, NEXT_ASK, PENDING, PROVEN, Pending, TAKING, Taking, UNSTAGING, WAITING,
};
use crate::{Ahead, BlobId, HashKind, Mirror, Op, Syncing};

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
    MIRRORS.get(ctx, &local.to_owned())?.ok_or_else(|| {
        not_found(format!(
            "no mirror {local}: Mirrors lists them by their names here"
        ))
    })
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
    needs_role_open(ctx, link, PORT)?;
    programs_role::by_the_vote_or_the_names_holder(ctx, "mirrors another workspace's repository")?;
    name_is_free(ctx, &local)?;
    start(ctx, unsynced(local, link, repo))
}

pub(super) fn name_is_free(ctx: &QueryCtx, local: &str) -> Result<(), Error> {
    if MIRRORS.has(ctx, &local.to_owned()) {
        return Err(already_exists(format!(
            "mirror {local} exists already: Sync brings it in step, and Repoint has it follow another repository"
        )));
    }
    local_repo(ctx, local).map(drop)
}

fn unsynced(local: String, link: LinkId, repo: String) -> Mirror {
    Mirror {
        local,
        link,
        repo,
        state: Syncing::Idle,
        synced: None,
    }
}

/// Syncs the mirror a copy is held by over `link`, made where there is none yet.
pub(super) fn go_on_over(
    ctx: &ExecCtx,
    local: String,
    link: LinkId,
    repo: String,
) -> Result<(), Error> {
    let row = match MIRRORS.get(ctx, &local)? {
        Some(row) => {
            stopped(ctx, &row)?;
            Mirror { link, ..row }
        }
        None => unsynced(local, link, repo),
    };
    match needs_role_open(ctx, link, PORT) {
        Ok(()) => start(ctx, row),
        Err(shut) => failed(ctx, row, shut.message),
    }
}

pub(crate) fn repoint(
    ctx: &ExecCtx,
    local: String,
    link: LinkId,
    repo: String,
) -> Result<(), Error> {
    needs_role_open(ctx, link, PORT)?;
    programs_role::by_the_vote_or_the_names_holder(ctx, "points a mirror at another repository")?;
    let mut row = mirror_of(ctx, &local)?;
    if copies::holds(ctx, &row)? {
        return Err(wrong_state(format!(
            "{local} is a copy of one branch of {}, which Copy moves to a newer link: for another repository, end it and mirror that one",
            row.repo
        )));
    }
    stopped(ctx, &row)?;
    row.link = link;
    row.repo = repo;
    start(ctx, row)
}

pub(crate) fn end(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(ctx, "ends a mirror")?;
    let row = mirror_of(ctx, &local)?;
    stopped(ctx, &row)?;
    sync_ended(
        ctx,
        &row,
        WorkEnd::withdrawn(format!("mirror {local} was ended")),
    )?;
    copies::forgets(ctx, &row)?;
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
    needs_role_open(ctx, row.link, PORT)?;
    let ended = matches!(row.state, Syncing::Idle | Syncing::Failed { .. });
    if !ended {
        programs_role::by_the_vote_or_the_names_holder(ctx, "restarts a sync that has not ended")
            .map_err(|refused| ends_by_itself(&local, refused))?;
    }
    stopped(ctx, &row)?;
    start(ctx, row)
}

fn ends_by_itself(local: &str, refused: Error) -> Error {
    let waits = format!(
        "mirror {local} is syncing already, and that ends by itself: the query Mirrors says where it stands, idle once it is in step"
    );
    Error::new(
        refused.code,
        format!("{waits}. Otherwise {}", refused.message),
    )
}

fn stopped(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    let taking = TAKING.get(ctx, &row.local)?;
    let forge_answers =
        matches!(row.state, Syncing::Making { .. }) || taking.is_some_and(|taking| taking.asked);
    if forge_answers {
        return Err(waits_on_forge(&row.local));
    }
    fetch_cancelled(ctx, row)?;
    stages_given_up(ctx, row)?;
    cleared(ctx, row)
}

fn waits_on_forge(local: &str) -> Error {
    wrong_state(format!(
        "mirror {local} waits on forge, which answers in this block or the next: send this again then"
    ))
}

fn fetch_cancelled(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    match row.state {
        Syncing::Fetching {
            request: Some(request),
            ..
        } => crosspond_trait::withdraw_request(ctx, request),
        _ => Ok(()),
    }
}

fn holds_stages(row: &Mirror) -> bool {
    match row.state {
        Syncing::Fetching { at, .. } => at > 0,
        Syncing::Staging { .. } | Syncing::Landing { .. } => true,
        _ => false,
    }
}

fn stages_given_up(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    match holds_stages(row) {
        true => a_page_unstaged(ctx, row.local.clone()),
        false => earlier_stages_given_up(ctx, &row.local),
    }
}

fn earlier_stages_given_up(ctx: &ExecCtx, local: &str) -> Result<(), Error> {
    let local = local.to_owned();
    match UNSTAGING.has(ctx, &local) {
        true => again_next_block(ctx, &Op::Unstage { local }),
        false => Ok(()),
    }
}

fn a_page_unstaged(ctx: &ExecCtx, local: String) -> Result<(), Error> {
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
    if !more {
        UNSTAGING.remove(ctx, &local);
        return Ok(());
    }
    UNSTAGING.insert(ctx, &local);
    again_next_block(ctx, &Op::Unstage { local })
}

pub(crate) fn unstage(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let another_sync_stages = MIRRORS.get(ctx, &local)?.as_ref().is_some_and(holds_stages);
    let goes_on = UNSTAGING.has(ctx, &local) && !another_sync_stages;
    match goes_on {
        true => a_page_unstaged(ctx, local),
        false => Ok(()),
    }
}

fn start(ctx: &ExecCtx, row: Mirror) -> Result<(), Error> {
    let local = &row.local;
    let restarted = format!("mirror {local}'s sync was stopped for a newer one");
    sync_ended(ctx, &row, WorkEnd::withdrawn(restarted))?;
    ctx.ending(Ending::later(local, mirror_link(ctx, local)?))?;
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
    names_its_original(ctx, &row)?;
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

fn names_its_original(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    let lives_at = forge_contract::Op::LivesAt {
        repo: row.local.clone(),
        at: original(ctx, row)?,
    };
    to_forge(ctx, &lives_at, None)
}

fn original(ctx: &ExecCtx, row: &Mirror) -> Result<Option<String>, Error> {
    let Some(link) = crosspond_trait::link(ctx, row.link)? else {
        return Ok(None);
    };
    let forge = role(ctx, forge_contract::ROLE)?;
    let network = ducklink::ChainId::of(&link.name, &link.network);
    Ok(network
        .zip(ducklink::path(&forge, &[&row.repo]))
        .and_then(|(network, path)| ducklink::on_chain(&network.authority(), &path)))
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
    let waiting = PROVEN.scan(ctx, PROVEN.prefix_of(&row.local))?.len();
    let room = PAGE.saturating_sub(u32::try_from(waiting).unwrap_or(PAGE));
    let op = forge_sync_protocol::Op::Refs {
        repo: row.repo.clone(),
        after: after.clone(),
        limit: room.max(1),
    };
    if let Err(shut) = needs_role_open(ctx, row.link, PORT) {
        return failed(ctx, row, shut.message);
    }
    say(ctx, &row, asked, &op)?;
    moved(ctx, row, Syncing::Reading { ask: asked, after })
}

fn cleared(ctx: &ExecCtx, row: &Mirror) -> Result<(), Error> {
    for (key, _) in PROVEN.scan(ctx, PROVEN.prefix_of(&row.local))? {
        PROVEN.remove(ctx, &key);
    }
    COMMANDS.remove(ctx, &row.local);
    CUT.remove(ctx, &row.local);
    part_let_go(ctx, &row.local);
    match &row.state {
        Syncing::Packing { ask, .. }
        | Syncing::Fetching { ask, .. }
        | Syncing::Staging { ask, .. } => pack_let_go(ctx, row, *ask),
        _ => Ok(()),
    }
}

fn taken_on(local: &str) -> Vec<u8> {
    [b"taking/".to_vec(), abi::encode(&local)].concat()
}

fn part_let_go(ctx: &ExecCtx, local: &str) {
    let holds_one = TAKING.has(ctx, &local.to_owned());
    if holds_one {
        TAKING.remove(ctx, &local.to_owned());
        ctx.blob_release_lines(taken_on(local));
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

fn sync_ended(ctx: &ExecCtx, row: &Mirror, ended: WorkEnd) -> Result<(), Error> {
    ctx.end(&row.local, ended.at(mirror_link(ctx, &row.local)?))
}

pub(super) fn mirror_link(ctx: &QueryCtx, local: &str) -> Result<Option<String>, Error> {
    let forge = role(ctx, forge_contract::ROLE)?;
    Ok(ducklink::path(&forge, &[local]))
}

fn failed(ctx: &ExecCtx, row: Mirror, why: String) -> Result<(), Error> {
    stages_given_up(ctx, &row)?;
    cleared(ctx, &row)?;
    let local = &row.local;
    sync_ended(
        ctx,
        &row,
        WorkEnd::failed(format!("mirror {local} did not sync: {why}")),
    )?;
    moved(ctx, row, Syncing::Failed { why })
}

fn done(ctx: &ExecCtx, mut row: Mirror) -> Result<(), Error> {
    cleared(ctx, &row)?;
    earlier_stages_given_up(ctx, &row.local)?;
    let Mirror {
        local, link, repo, ..
    } = &row;
    let in_step = format!(
        "mirror {local} is in step with {repo} of the network over link {link} as it stands now. What is pushed there from here on comes over only when somebody sends sync for {local} again"
    );
    sync_ended(ctx, &row, WorkEnd::done(in_step))?;
    row.synced = Some(ctx.env().height);
    moved(ctx, row, Syncing::Idle)
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    local: String,
    asked: u64,
    delivery: Delivery,
) -> Result<(), Error> {
    crosspond_trait::by_the_links_keeper(ctx)?;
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
        (
            Syncing::Packing {
                ask,
                n: None,
                ahead,
            },
            Ok(Answer::PackingRefs { n, refs }),
        ) => packing_refs(ctx, row, (ask, n), ahead, refs),
        (_, Ok(other)) => failed(
            ctx,
            row,
            format!("the other network answered {other:?} out of turn"),
        ),
        (_, Err(why)) => failed(ctx, row, why),
    }
}

/// The refs of a page may have moved between the page and the pack: each is set to what the pack holds,
/// and one gone since is left for the next sync.
fn packing_refs(
    ctx: &ExecCtx,
    row: Mirror,
    (ask, n): (u64, u64),
    ahead: Ahead,
    refs: Vec<Ref>,
) -> Result<(), Error> {
    let hash = match mirrored(ctx, &row.local) {
        Ok(repo) => repo.hash,
        Err(error) => return failed(ctx, row, error.message),
    };
    if let Err(why) = page_fits(hash, None, &refs, None) {
        return failed(ctx, row, why);
    }
    let stands: BTreeMap<Vec<u8>, String> = refs
        .into_iter()
        .map(|named| (named.name.into_bytes(), named.oid))
        .collect();
    let mut moves = Vec::new();
    for asked in moves_of(ctx, &row.local, hash)? {
        let new = match &asked.new {
            None => None,
            Some(_) => match stands.get(&asked.name) {
                None => continue,
                now => now.cloned(),
            },
        };
        if asked.old != new {
            moves.push(RefMove { new, ..asked });
        }
    }
    let state = Syncing::Packing {
        ask,
        n: Some(n),
        ahead: ahead.clone(),
    };
    if moves.is_empty() {
        pack_let_go(ctx, &row, ask)?;
        COMMANDS.remove(ctx, &row.local);
        return walked(ctx, row, ahead);
    }
    COMMANDS.put(ctx, &row.local, &request_of(hash, &moves));
    moved(ctx, row, state)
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
    let of_one_branch = copies::holds(ctx, &row)?;
    let is_followed = |named: &Ref| !of_one_branch || named.name.as_bytes() == repo.settings.head;
    for proven in refs.into_iter().filter(is_followed) {
        PROVEN.put(ctx, &(row.local.clone(), proven.name), &proven.oid);
    }
    again_next_block(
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

fn is_past_all_under(name: &str, to: Option<&str>) -> bool {
    let first_past_them = format!("{name}{}", char::from(b'/' + 1));
    to.is_none_or(|to| *to >= *first_past_them)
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
    let mut sets = Vec::new();
    let mut wants = BTreeSet::new();
    let mut haves = BTreeSet::new();
    for ((_, name), new) in PROVEN.scan(ctx, PROVEN.prefix_of(&local))? {
        if !within(&name) {
            break;
        }
        let old = mine.remove(&name);
        let waits_for_refs_under_it = old.is_none() && !is_past_all_under(&name, to.as_deref());
        if waits_for_refs_under_it {
            continue;
        }
        PROVEN.remove(ctx, &(local.clone(), name.clone()));
        haves.extend(old.clone());
        if old.as_ref() == Some(&new) {
            continue;
        }
        wants.insert(new.clone());
        sets.push(RefMove {
            name: name.into_bytes(),
            old,
            new: Some(new),
        });
    }
    haves.extend(mine.values().cloned());
    let deletions = mine.into_iter().map(|(name, old)| RefMove {
        name: name.into_bytes(),
        old: Some(old),
        new: None,
    });
    let moves: Vec<RefMove> = deletions.chain(sets).collect();
    let ahead = Ahead { to, bound };
    if moves.is_empty() {
        return walked(ctx, row, ahead);
    }
    COMMANDS.put(ctx, &local, &request_of(repo.hash, &moves));
    let haves = with_more_held(ctx, &local, &repo, haves)?;
    let lacked: Vec<String> = wants.difference(&haves).cloned().collect();
    if lacked.is_empty() {
        return land(ctx, row, ahead, None);
    }
    let set = moves.iter().filter(|moved| moved.new.is_some());
    let refs = set
        .map(|moved| String::from_utf8_lossy(&moved.name).into_owned())
        .collect();
    let haves = haves.into_iter().collect();
    let asked = next_ask(ctx)?;
    let of_one_branch = copies::holds(ctx, &row)?;
    let op = match of_one_branch {
        true => newest_op(&row, &repo, haves, asked),
        false => pack_op(ctx, &row, (refs, lacked), haves, asked)?,
    };
    if of_one_branch && !protocol::can_say(ctx, row.link, &op)? {
        let why = "the other network's forge-sync can't send a repository without its history yet: its people bring it to its newest version".to_owned();
        return failed(ctx, row, why);
    }
    ask_pack(ctx, row, ahead, asked, &op)
}

/// What the head branch stands at, less what this forge holds since the copy began.
fn newest_op(row: &Mirror, repo: &Repo, haves: Vec<String>, ask: u64) -> forge_sync_protocol::Op {
    forge_sync_protocol::Op::PackNewest {
        repo: row.repo.clone(),
        branch: String::from_utf8_lossy(&repo.settings.head).into_owned(),
        held: haves.into_iter().next(),
        ask,
    }
}

/// By the refs' names where the other network reads that, else by the objects they stand at.
fn pack_op(
    ctx: &QueryCtx,
    row: &Mirror,
    (refs, wants): (Vec<String>, Vec<String>),
    haves: Vec<String>,
    ask: u64,
) -> Result<forge_sync_protocol::Op, Error> {
    let repo = row.repo.clone();
    let by_name = forge_sync_protocol::Op::PackRefs {
        repo: repo.clone(),
        refs,
        haves: haves.clone(),
        ask,
    };
    if protocol::can_say(ctx, row.link, &by_name)? {
        return Ok(by_name);
    }
    Ok(forge_sync_protocol::Op::Pack {
        repo,
        wants,
        haves,
        ask,
    })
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

fn request_of(hash: HashKind, moves: &[RefMove]) -> Vec<u8> {
    let zero = "0".repeat(oid_width(hash));
    let mut request = Vec::new();
    for moved in moves {
        let old = moved.old.as_ref().unwrap_or(&zero);
        let new = moved.new.as_ref().unwrap_or(&zero);
        let line = [format!("{old} {new} ").as_bytes(), &moved.name].concat();
        pktline::push(&mut request, &line);
    }
    request.extend_from_slice(pktline::flush());
    request
}

fn moves_of(ctx: &QueryCtx, local: &str, hash: HashKind) -> Result<Vec<RefMove>, Error> {
    let request = COMMANDS
        .get(ctx, &local.to_owned())?
        .ok_or_else(|| not_found(format!("mirror {local} holds no page of commands to push")))?;
    let request = parse_request(&request, hash_of(hash))
        .map_err(|error| wrong_state(format!("mirror {local}'s page of commands: {error}")))?;
    let named = |oid: gitcore::Oid| (!oid.is_zero()).then(|| oid.to_hex());
    Ok(request
        .commands
        .into_iter()
        .map(|command| RefMove {
            name: command.name,
            old: named(command.old),
            new: named(command.new),
        })
        .collect())
}

fn walked(ctx: &ExecCtx, row: Mirror, ahead: Ahead) -> Result<(), Error> {
    let Ahead { to, bound } = ahead;
    let Some(to) = to else {
        return done(ctx, row);
    };
    if bound.as_deref() == Some(to.as_str()) {
        return ask_refs(ctx, row, Some(to));
    }
    again_next_block(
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
    asked: u64,
    op: &forge_sync_protocol::Op,
) -> Result<(), Error> {
    if let Err(shut) = needs_role_open(ctx, row.link, PORT) {
        return failed(ctx, row, shut.message);
    }
    WAITING.put(ctx, &(row.link, asked), &row.local);
    hears_it_close(ctx, row.link)?;
    say(ctx, &row, asked, op)?;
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

pub(crate) fn parts(
    ctx: &ExecCtx,
    peer: &Peer,
    asked: u64,
    parts: Vec<Code>,
    cut: Vec<String>,
) -> Result<(), Error> {
    let row = waiting(ctx, peer.link, asked)?;
    let Syncing::Packing { ahead, .. } = row.state.clone() else {
        return Ok(());
    };
    if !cut.is_empty() {
        CUT.put(ctx, &row.local, &cut);
    }
    fetch(ctx, row, asked, parts, 0, ahead)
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
    let wanted = crosspond_trait::Wanted {
        link: row.link,
        role: PORT.to_owned(),
        blob: part.blob,
        len: part.len,
        told: Some(crosspond_trait::told(|carried| Op::Carried {
            local: row.local.clone(),
            carried,
        })),
    };
    let id = crosspond_trait::try_request(ctx, wanted)?;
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
    crosspond_trait::by_the_links_keeper(ctx)?;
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
    to_take(ctx, &row.local, Some(part), 0)?;
    let state = Syncing::Staging {
        ask,
        parts,
        at,
        ahead,
    };
    moved(ctx, row, state)
}

fn land(ctx: &ExecCtx, row: Mirror, ahead: Ahead, pack: Option<BlobId>) -> Result<(), Error> {
    to_take(ctx, &row.local, pack, 0)?;
    moved(ctx, row, Syncing::Landing { ahead })
}

fn to_take(ctx: &ExecCtx, local: &str, pack: Option<BlobId>, from: u64) -> Result<(), Error> {
    if let Some(pack) = pack {
        ctx.blob_hold_on(pack, taken_on(local))?;
    }
    let taking = Taking {
        pack,
        from,
        asked: false,
    };
    TAKING.put(ctx, &local.to_owned(), &taking);
    again_next_block(
        ctx,
        &Op::Take {
            local: local.to_owned(),
        },
    )
}

pub(crate) fn take(ctx: &ExecCtx, local: String) -> Result<(), Error> {
    let row = mirror_of(ctx, &local)?;
    let Some(taking) = TAKING.get(ctx, &local)? else {
        return Err(wrong_state(format!(
            "mirror {local} is {:?}: it has nothing for forge to take",
            row.state
        )));
    };
    if taking.asked {
        return Err(waits_on_forge(&local));
    }
    let (refs, pending) = match &row.state {
        Syncing::Landing { .. } => {
            let local = local.clone();
            let hash = mirrored(ctx, &local)?.hash;
            (moves_of(ctx, &local, hash)?, Pending::Push { local })
        }
        _ => {
            let local = local.clone();
            (Vec::new(), Pending::Stage { local })
        }
    };
    let from = taking.from;
    let receive = forge_contract::Op::Receive {
        repo: local.clone(),
        pack: taking.pack.map(|pack| PackFrom { pack, from }),
        shallow: CUT.get(ctx, &local)?.unwrap_or_default(),
        refs,
    };
    to_forge(ctx, &receive, Some(pending))?;
    let asked = Taking {
        asked: true,
        ..taking
    };
    TAKING.put(ctx, &local, &asked);
    Ok(())
}

fn taken(ctx: &ExecCtx, row: Mirror, output: &[u8]) -> Result<(), Error> {
    let Some(taking) = TAKING.get(ctx, &row.local)? else {
        return Ok(());
    };
    let received: Received = abi::decode(output).map_err(::program::kernel::error_from)?;
    let refused: Vec<String> = received
        .refs
        .iter()
        .filter_map(|decided| {
            let why = decided.refused.as_ref()?;
            Some(format!("{}: {why}", String::from_utf8_lossy(&decided.name)))
        })
        .collect();
    if !refused.is_empty() {
        return failed(ctx, row, format!("forge refused {}", refused.join("; ")));
    }
    if let Some(from) = received.next {
        return to_take(ctx, &row.local, taking.pack, from);
    }
    part_let_go(ctx, &row.local);
    match row.state.clone() {
        Syncing::Staging {
            ask,
            parts,
            at,
            ahead,
        } => fetch(ctx, row, ask, parts, at + 1, ahead),
        Syncing::Landing { ahead } => landed(ctx, row, ahead, received.refs.len()),
        _ => Ok(()),
    }
}

fn landed(ctx: &ExecCtx, row: Mirror, ahead: Ahead, decided: usize) -> Result<(), Error> {
    let hash = mirrored(ctx, &row.local)?.hash;
    let moves = moves_of(ctx, &row.local, hash)?;
    let left = moves.get(decided..).unwrap_or_default();
    if !left.is_empty() {
        COMMANDS.put(ctx, &row.local, &request_of(hash, left));
        return to_take(ctx, &row.local, None, 0);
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
            let request = crosspond_trait::asked(output)?;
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
            let request = crosspond_trait::asked(output)?;
            crosspond_trait::withdraw_request(ctx, request)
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
            names_its_original(ctx, &row)?;
            ask_refs(ctx, row, None)
        }
        Syncing::Staging { .. } | Syncing::Landing { .. } => taken(ctx, row, output),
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
