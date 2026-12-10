//! The compute extension's chain side: a node's owner offers confined runs, compute hands each run to
//! the next offering node in turn whose compute slot's terms take it (queued while none does), and
//! its node's beats, what it kept and its end answer it, with no expiry; Lost queues it again.
mod examples;
mod migrate;
#[cfg(test)]
mod tests;

use ::program::decoded;
use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, Program, ProgramId, QueryCtx, Range, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_queue::claimed_owner;
use identity_contract::{self as identity, AccountNumber};
use serde_json::{Value, json};
use store::{Item, Map, Set};

pub use contract::*;
pub use halo_queue::Terms;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    Queued(Queued),
    Assigned { row: Row, stopping: bool },
    Handed { call: Call, stopping: bool },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Compute)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Offer(Option<crate::Offer>))]
    #[tool_query(description = "A node's offer, or null.", example = crate::examples::offer)]
    Offer { node: Vec<u8> } = 0,
    #[ask(Reply::Offers(PageResponse<(Vec<u8>, crate::Offer)>))]
    #[tool_query(description = "Every node's offer by its key, a page at a time.", example = crate::examples::offers)]
    Offers { page: PageRequest } = 1,
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The runs handed to a node, before compute held handed runs with no expiry, that it has not ended, a page at a time; Handed answers every run handed to it.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 3,
    #[ask(Reply::Run(Option<State>))]
    #[tool_query(description = "A run still open: queued, or handed to a node, with that node and whether it is stopping; null once it ended.", example = crate::examples::run)]
    Run { id: u64 } = 4,
    #[ask(Reply::Queued(PageResponse<crate::Queued>))]
    #[tool_query(description = "The runs waiting for a node whose slot takes them, oldest first, a page at a time.", example = crate::examples::queued)]
    Queued { page: PageRequest } = 5,
    #[ask(Reply::Terms(crate::Terms))]
    #[tool_query(description = "The terms the placement ACL or the vote rules on a node's compute slot: the labels a want names it by, whether it takes only a want naming one of them, and the accounts that may call it; none ruled reads as no labels, open to anyone.", example = crate::examples::terms)]
    Terms { node: Vec<u8> } = 6,
    #[ask(Reply::Writes(Vec<String>))]
    #[tool_query(description = "The folders a node's owner lets the runs on its node write beside each run's own tree; none if its owner named none or changed since.", example = crate::examples::writes)]
    Writes { node: Vec<u8> } = 7,
    #[ask(Reply::Handed(PageResponse<Call>))]
    #[tool_query(description = "The runs handed to a node that it has not ended, a page at a time.", example = crate::examples::handed)]
    Handed { node: Vec<u8>, page: PageRequest } = 8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Offer(Option<Offer>) = 0,
    Offers(PageResponse<(Vec<u8>, Offer)>) = 1,
    Pending(PageResponse<Row>) = 3,
    Run(Option<State>) = 4,
    Queued(PageResponse<Queued>) = 5,
    Terms(Terms) = 6,
    Writes(Vec<String>) = 7,
    Handed(PageResponse<Call>) = 8,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub offer: Offer,
}

pub const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
pub const WRITES: Map<Vec<u8>, OwnersWrites> = Map::new("writes/");
pub const STOPPING: Set<u64> = Set::new("stopping/");
pub const TURN: Item<Vec<u8>> = Item::new("turn");

pub struct Compute;

impl Program for Compute {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[
        OFFERS.table(),
        WRITES.table(),
        STOPPING.table(),
        TURN.table(),
        migrate::OFFERED.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Offer { node } => Ok(Reply::Offer(honoured(ctx, &node)?)),
            Query::Offers { page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let found = OFFERS.range(ctx, &page)?;
                let mut items = Vec::with_capacity(found.items.len());
                for (node, made) in found.items {
                    if claimed_owner(ctx, &node)? == Some(made.owner) {
                        items.push((node, made.offer));
                    }
                }
                Ok(Reply::Offers(PageResponse {
                    height: found.height,
                    items,
                    next: found.next,
                }))
            }
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Run { id } => Ok(Reply::Run(state(ctx, id)?)),
            Query::Queued { page } => Ok(Reply::Queued(halo_queue::queued(ctx, &page)?)),
            Query::Terms { node } => Ok(Reply::Terms(halo_queue::terms_on(ctx, &node)?)),
            Query::Writes { node } => Ok(Reply::Writes(folders_written(ctx, &node)?)),
            Query::Handed { node, page } => {
                Ok(Reply::Handed(halo_queue::pending_calls(ctx, &node, &page)?))
            }
        }
    }
}

impl Awaiting for Compute {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        for id in runs_named(&op) {
            halo_queue::untimed(&ctx, id).await?;
        }
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Offer { node, offer } => offered(&ctx, node, offer).await,
            Op::Writes { node, write } => written(&ctx, node, write),
            Op::Run {
                body,
                want,
                every,
                keep,
                deliver,
                wait,
                unclaimed,
            } => {
                if every == 0 {
                    return Err(invalid(
                        "a run beats every so many milliseconds, more than 0",
                    ));
                }
                if segments(&keep).is_none() {
                    return Err(invalid(format!(
                        "a run keeps to an absolute files folder, like /shared/jobs/J-1-x/runs/r1, not {keep:?}"
                    )));
                }
                let run = Run {
                    account: asker(&ctx)?,
                    body,
                    want,
                    every,
                    keep,
                };
                let node = match take_turn(&ctx, &run)? {
                    Turn::To(node) => Some(node),
                    Turn::Waits => None,
                    Turn::Unheld(named) => {
                        return Err(invalid(format!(
                            "no node's offer holds toolchain {named:?}, so no node would take this run: compute's Offers names the toolchains offered"
                        )));
                    }
                };
                let queue = halo_queue::Queue {
                    ask: abi::encode(&run),
                    delivery: Delivery::Events { deliver },
                    wait,
                    unclaimed: unclaimed.filter(|_| node.is_none()),
                };
                let id = halo_queue::queue(&ctx, queue, expiring).await?;
                match node {
                    Some(node) => halo_queue::assign_untimed(&ctx, id, node).await.map(drop),
                    None => Ok(()),
                }
            }
            Op::Cancel { id } => cancel(&ctx, id).await,
            Op::Events(events) => {
                halo_queue::events_saying(&ctx, events, expiring, last_word).await
            }
            Op::Kept { .. } => Err(invalid(
                "Kept says no file's mode: a node says how a run ended with KeptFiles",
            )),
            Op::KeptFiles { id, events, kept } => keep(&ctx, id, events, kept, expiring).await,
            Op::End { id, events, end } => {
                halo_queue::end_saying(&ctx, id, events, end, last_word).await
            }
            Op::Expire { id } => expired(&ctx, id),
            Op::Requeue { id, why } => requeue(&ctx, id, why).await,
            Op::Lost { node, limit } => {
                let lost = lost(&ctx, node, limit).await?;
                ctx.set_return_data(abi::encode(&lost));
                Ok(())
            }
            Op::Migrate { rows, limit } => {
                let trusted = config(&ctx)?.trusted;
                let next = migrate::migrate(&ctx, rows, limit, &trusted)?;
                ctx.set_return_data(abi::encode(&next));
                Ok(())
            }
            Op::HandOut { page } => {
                let next = hand_out_queued(&ctx, &page).await?;
                ctx.set_return_data(abi::encode(&next));
                Ok(())
            }
        }
    }
}

fn runs_named(op: &Op) -> Vec<u64> {
    match op {
        Op::Cancel { id }
        | Op::KeptFiles { id, .. }
        | Op::End { id, .. }
        | Op::Expire { id }
        | Op::Requeue { id, .. } => vec![*id],
        Op::Events(events) => events.iter().map(|event| event.id).collect(),
        _ => Vec::new(),
    }
}

fn expired(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    match halo_queue::waiting(ctx, id)? {
        Some(_) => halo_queue::expire_saying(ctx, id, last_word),
        None => Ok(()),
    }
}

fn asker(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    if let Ok(account) = ctx.sender_account() {
        return Ok(account);
    }
    let program = ctx.env().sending_program()?;
    let identity_program = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::OfProgram {
        program: program.clone(),
    };
    let answer = ctx.query_raw(identity_program, abi::encode(&asked))?;
    match abi::decode(&answer).map_err(error_from)? {
        identity::Reply::Number(Some(account)) => Ok(account),
        identity::Reply::Number(None) => Err(unauthorized(format!(
            "{program} asks a run as no account, and has none of its own"
        ))),
        _ => Err(wrong_state(
            "identity answered OfProgram with another reply",
        )),
    }
}

async fn offered(ctx: &Ctx, node: Vec<u8>, offer: Option<Offer>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, offers its runs",
            abi::hex(&node)
        )));
    }
    migrate::OFFERED.remove(ctx, &node);
    let Some(offer) = offer else {
        OFFERS.remove(ctx, &node);
        WRITES.remove(ctx, &node);
        return Ok(());
    };
    OFFERS.put(ctx, &node, &OwnersOffer { owner, offer });
    let oldest = PageRequest::first(u64::from(MAX_PAGE));
    hand_out_queued(ctx, &oldest).await.map(drop)
}

fn written(ctx: &Ctx, node: Vec<u8>, write: Vec<String>) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, names the folders its runs write",
            abi::hex(&node)
        )));
    }
    if let Some(relative) = write.iter().find(|path| !path.starts_with('/')) {
        return Err(invalid(format!(
            "a folder runs write is an absolute path, not {relative:?}"
        )));
    }
    match write.is_empty() {
        true => WRITES.remove(ctx, &node),
        false => WRITES.put(ctx, &node, &OwnersWrites { owner, write }),
    }
    Ok(())
}

fn folders_written(ctx: &QueryCtx, node: &[u8]) -> Result<Vec<String>, Error> {
    let Some(named) = WRITES.get(ctx, &node.to_vec())? else {
        return Ok(Vec::new());
    };
    let current = claimed_owner(ctx, node)? == Some(named.owner);
    Ok(if current { named.write } else { Vec::new() })
}

fn honoured(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = OFFERS.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

pub fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Program(ctx.env().program.clone());
    match ctx.query::<programs_contract::Query, programs_contract::Reply>(programs, &asked)? {
        programs_contract::Reply::Program {
            entry: Some(entry), ..
        } if !entry.params.is_empty() => decoded(PROGRAM, "Config", &entry.params),
        programs_contract::Reply::Program { .. } => Ok(Config::default()),
        _ => Err(wrong_state("programs answered Program with another reply")),
    }
}

fn run_of(ask: &[u8]) -> Result<Run, Error> {
    abi::decode(ask).map_err(error_from)
}

enum Turn {
    To(Vec<u8>),
    Waits,
    Unheld(String),
}

fn toolchain_of(run: &Run) -> Option<String> {
    let body: Value = serde_json::from_slice(&run.body).unwrap_or_default();
    body["toolchain"].as_str().map(str::to_owned)
}

fn holds(offer: &Offer, toolchain: Option<&str>) -> bool {
    toolchain.is_none_or(|named| offer.toolchains.iter().any(|(held, _)| held == named))
}

async fn hand_out(ctx: &Ctx, id: u64, run: &Run) -> Result<(), Error> {
    let Turn::To(node) = take_turn(ctx, run)? else {
        return Ok(());
    };
    halo_queue::assign_untimed(ctx, id, node).await.map(drop)
}

fn take_turn(ctx: &Ctx, run: &Run) -> Result<Turn, Error> {
    let turn = next_in_turn(ctx, run)?;
    if let Turn::To(node) = &turn {
        TURN.put(ctx, node);
    }
    Ok(turn)
}

async fn hand_out_queued(ctx: &Ctx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let queued = halo_queue::queued(ctx, page)?;
    for waiting in queued.items {
        hand_out(ctx, waiting.id, &run_of(&waiting.ask)?).await?;
    }
    Ok(queued.next)
}

fn next_in_turn(ctx: &QueryCtx, run: &Run) -> Result<Turn, Error> {
    let toolchain = toolchain_of(run);
    let mut held = false;
    for offers in turn_order(ctx)? {
        if let Some(node) = first_taking(ctx, offers, run, toolchain.as_deref(), &mut held)? {
            return Ok(Turn::To(node));
        }
    }
    Ok(match toolchain {
        Some(named) if !held => Turn::Unheld(named),
        _ => Turn::Waits,
    })
}

fn turn_order(ctx: &QueryCtx) -> Result<Vec<Range>, Error> {
    let every_offer = OFFERS.prefix_of(&());
    let Some(last) = TURN.get(ctx)? else {
        return Ok(vec![every_offer]);
    };
    let after_the_last = every_offer.clone().after(OFFERS.key(&last));
    let up_to_the_last = Range::new(every_offer.start, Some(after_the_last.start.clone()));
    Ok(vec![after_the_last, up_to_the_last])
}

fn first_taking(
    ctx: &QueryCtx,
    mut offers: Range,
    run: &Run,
    toolchain: Option<&str>,
    held: &mut bool,
) -> Result<Option<Vec<u8>>, Error> {
    loop {
        let page = OFFERS.scan(ctx, offers.clone().limit(u64::from(MAX_PAGE)))?;
        let Some((last, _)) = page.last() else {
            return Ok(None);
        };
        offers = offers.after(OFFERS.key(last));
        for (node, made) in page {
            if takes_in_turn(ctx, &node, &made, run, toolchain, held)? {
                return Ok(Some(node));
            }
        }
    }
}

fn takes_in_turn(
    ctx: &QueryCtx,
    node: &[u8],
    made: &OwnersOffer,
    run: &Run,
    toolchain: Option<&str>,
    held: &mut bool,
) -> Result<bool, Error> {
    let offered_by_its_owner = claimed_owner(ctx, node)? == Some(made.owner);
    if !offered_by_its_owner {
        return Ok(false);
    }
    let holds_it = holds(&made.offer, toolchain);
    *held |= holds_it;
    let Some(slot) = halo_queue::placed_on(ctx, node)? else {
        return Ok(false);
    };
    let terms = halo_queue::terms_of(ctx, slot.id)?;
    Ok(holds_it & terms.takes(&run.want.labels, Some(run.account)))
}

async fn requeue(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    if STOPPING.has(ctx, &id) {
        let cut = End::Cut(format!(
            "run {id} was cancelled and its node lost it: {why}"
        ));
        return halo_queue::end_saying(ctx, id, 0, cut, last_word).await;
    }
    let node = abi::hex(&ctx.env().signer()?);
    halo_queue::requeue(ctx, id, requeued(id, &node, &why)).await?;
    hand_out_again(ctx, id).await
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<LostRuns, Error> {
    if halo_queue::placed_on(ctx, &node)?.is_some() {
        return Ok(LostRuns::Placed);
    }
    let hex = abi::hex(&node);
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let handed = halo_queue::pending_calls(ctx, &node, &page)?;
    let why = format!("node {hex} holds compute's placement no more");
    for Call { id, .. } in handed.items {
        halo_queue::untimed(ctx, id).await?;
        if STOPPING.has(ctx, &id) {
            let cut = format!("run {id} was cancelled and its node lost it: {why}");
            halo_queue::cut_saying(ctx, id, cut, last_word).await?;
            continue;
        }
        halo_queue::put_back(ctx, id, requeued(id, &hex, &why)).await?;
        hand_out_again(ctx, id).await?;
    }
    Ok(LostRuns::Back {
        left: handed.next.is_some(),
    })
}

fn requeued(id: u64, node: &str, why: &str) -> Vec<u8> {
    let line = format!("run {id} was lost by node {node} ({why}) and is queued again");
    let told = json!({
        "line": line,
        "requeued": { "run": id, "node": node, "why": why },
    });
    event("note", &told.to_string())
}

async fn hand_out_again(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let queued = halo_queue::waiting(ctx, id)?
        .ok_or_else(|| wrong_state(format!("run {id} went back but is not queued")))?;
    hand_out(ctx, id, &run_of(&queued.ask)?).await
}

fn state(ctx: &QueryCtx, id: u64) -> Result<Option<State>, Error> {
    if let Some(queued) = halo_queue::waiting(ctx, id)? {
        return Ok(Some(State::Queued(queued)));
    }
    let stopping = STOPPING.has(ctx, &id);
    if let Some(row) = halo_queue::row(ctx, id)? {
        return Ok(Some(State::Assigned { row, stopping }));
    }
    let handed = halo_queue::call_of(ctx, id)?;
    Ok(handed.map(|call| State::Handed { call, stopping }))
}

fn theirs(ctx: &ExecCtx, id: u64, ask: &[u8], requester: &ProgramId) -> Result<(), Error> {
    let run = run_of(ask)?;
    let account = ctx.sender_account().ok();
    let by_requester = match ctx.env().sending_program() {
        Ok(program) => ctx.same_program(&program, requester)?,
        Err(_) => false,
    };
    let asker = (account == Some(run.account)) | by_requester;
    match asker {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "run {id} is account {}'s, asked through {requester}: only they cancel it",
            run.account
        ))),
    }
}

async fn cancel(ctx: &Ctx, id: u64) -> Result<(), Error> {
    match state(ctx, id)? {
        None => Err(not_found(format!("no open run {id}"))),
        Some(State::Queued(queued)) => {
            theirs(ctx, id, &queued.ask, &queued.requester)?;
            STOPPING.insert(ctx, &id);
            let reason = format!("run {id} was cancelled");
            halo_queue::withdraw_saying(ctx, id, reason, last_word).await
        }
        Some(State::Assigned { row, .. }) => {
            theirs(ctx, id, &row.ask, &row.requester)?;
            STOPPING.insert(ctx, &id);
            Ok(())
        }
        Some(State::Handed { call, .. }) => {
            theirs(ctx, id, &call.ask, &call.requester)?;
            STOPPING.insert(ctx, &id);
            Ok(())
        }
    }
}

fn segments(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    let clean = (parts.iter()).all(|part| !part.is_empty() && *part != "." && *part != "..");
    clean.then_some(parts)
}

pub fn within(keep: &str, path: &str) -> bool {
    match (segments(keep), segments(path)) {
        (Some(keep), Some(path)) => path.len() > keep.len() && path.starts_with(&keep),
        _ => false,
    }
}

fn trusted_run(ctx: &QueryCtx, run: &Run, node: &[u8]) -> Result<bool, Error> {
    let trusted = config(ctx)?.trusted;
    let terms = halo_queue::terms_on(ctx, node)?;
    Ok(trusts(&trusted, &terms, run))
}

pub fn trusts(trusted: &[String], terms: &halo_queue::Terms, run: &Run) -> bool {
    let names_a_trusted_label = run.want.labels.iter().any(|label| trusted.contains(label));
    let taken = terms.takes(&run.want.labels, Some(run.account));
    names_a_trusted_label & taken
}

pub fn kept_by_compute(trusted: bool, policy: &ownership::Policy, program: &str) -> bool {
    let listed = match &policy.write {
        ownership::Writers::Listed(parties) => {
            parties.contains(&ownership::Party::Program(program.to_owned()))
        }
        _ => false,
    };
    trusted && listed
}

fn writable(
    ctx: &QueryCtx,
    account: AccountNumber,
    trusted: bool,
    files_kept: &[KeptFile],
) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let ownership_program = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut admitted: Vec<String> = Vec::new();
    for file in files_kept {
        let asked = files::Query::Guarded {
            path: file.path.clone(),
        };
        let answer = ctx.query_raw(files::PROGRAM, abi::encode(&asked))?;
        let guard = match abi::decode(&answer).map_err(error_from)? {
            files::Reply::Guarded(guard) => guard,
            _ => return Err(wrong_state("files answered Guarded with another reply")),
        };
        let Some(guard) = guard.filter(|guard| !admitted.contains(guard)) else {
            continue;
        };
        let asked = ownership::Query::Effective {
            program: files::PROGRAM.into(),
            key: files::guard_key(&guard),
        };
        let answer = ctx.query_raw(ownership_program.clone(), abi::encode(&asked))?;
        let policy = match abi::decode(&answer).map_err(error_from)? {
            ownership::Reply::Policy(policy) => policy,
            _ => {
                return Err(wrong_state(
                    "ownership answered Effective with another reply",
                ));
            }
        };
        let admits = match policy {
            Some(policy) => {
                kept_by_compute(trusted, &policy, &program)
                    || halo_queue::admits(ctx, policy.id, account)?
            }
            None => true,
        };
        if !admits {
            return Err(unauthorized(format!(
                "account {account} may not write {}: the write list at {guard} leaves it out",
                file.path
            )));
        }
        admitted.push(guard);
    }
    Ok(())
}

async fn committed(
    ctx: &Ctx,
    id: u64,
    run: &Run,
    node: &[u8],
    kept: &KeptFiles,
) -> Result<BlobId, Error> {
    let outside = (kept.files.iter()).find(|file| !within(&run.keep, &file.path));
    if let Some(file) = outside {
        return Err(unauthorized(format!(
            "{} is outside {}, the folder run {id} keeps to",
            file.path, run.keep
        )));
    }
    let trusted = trusted_run(ctx, run, node)?;
    writable(ctx, run.account, trusted, &kept.files)?;
    let head = ctx.query_raw(files::PROGRAM, abi::encode(&files::Query::Head))?;
    let base = match abi::decode(&head).map_err(error_from)? {
        files::Reply::Head(row) => row.map(|row| row.id),
        _ => return Err(wrong_state("files answered Head with another reply")),
    };
    let commit = files::Op::Commit {
        base,
        message: format!("compute run {id}: {}", kept.line),
        changes: puts(&kept.files),
    };
    let answer = ctx.call_raw(files::PROGRAM, abi::encode(&commit)).await?;
    abi::decode(&answer).map_err(error_from)
}

fn puts(files_kept: &[KeptFile]) -> Vec<files::Change> {
    let put = |file: &KeptFile| files::Change::Put {
        path: file.path.clone(),
        exec: file.exec,
        meta: Default::default(),
        content: files::Content::Chunks {
            size: file.size,
            chunks: file.chunks.clone(),
        },
    };
    files_kept.iter().map(put).collect()
}

pub fn blob_json(id: &BlobId) -> Value {
    match id {
        BlobId::Sha256(digest) => json!({ "sha256": abi::hex(digest) }),
        BlobId::Sha1(digest) => json!({ "sha1": abi::hex(digest) }),
    }
}

pub fn word(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Passed => "passed",
        Outcome::Failed => "failed",
        Outcome::Errored => "errored",
        Outcome::Cancelled => "cancelled",
    }
}

pub fn ended(id: u64, keep: &str, kept: &KeptFiles, committed: Result<BlobId, Error>) -> Value {
    let (said, line, outcome) = match committed {
        Ok(snapshot) => (
            json!({ "path": keep, "snapshot": blob_json(&snapshot) }),
            kept.line.clone(),
            kept.outcome,
        ),
        Err(error) => (
            Value::Null,
            format!(
                "{}; its log and out were not kept in {}: {}",
                kept.line, keep, error.message
            ),
            match kept.outcome {
                Outcome::Passed => Outcome::Errored,
                other => other,
            },
        ),
    };
    let outputs: Vec<Value> = (kept.outputs.iter())
        .map(|output| {
            json!({ "path": output.path, "blob": blob_json(&output.blob), "size": output.size })
        })
        .collect();
    json!({
        "run": id,
        "outcome": word(outcome),
        "exit_code": kept.exit_code,
        "line": format!("run {id} ended: {line}"),
        "tail": kept.tail,
        "kept": said,
        "outputs": match outputs.is_empty() {
            true => Value::Null,
            false => Value::Array(outputs),
        },
    })
}

async fn keep(
    ctx: &Ctx,
    id: u64,
    events: u64,
    kept: KeptFiles,
    expire: impl Fn(u64) -> Op,
) -> Result<(), Error> {
    let row =
        halo_queue::call_of(ctx, id)?.ok_or_else(|| not_found(format!("no open run {id}")))?;
    if row.node != ctx.env().signer()? {
        return Err(unauthorized(format!("run {id} is another node's")));
    }
    let run = run_of(&row.ask)?;
    let committed = committed(ctx, id, &run, &row.node, &kept).await;
    let data = event("ended", &ended(id, &run.keep, &kept, committed).to_string());
    let at = events.max(halo_queue::stream_next(ctx, id)?);
    let said = Event { id, seq: at, data };
    halo_queue::events_saying(ctx, vec![said], expire, last_word).await?;
    let end = End::Complete(stream_end());
    halo_queue::end_saying(ctx, id, at + 1, end, last_word).await
}

fn last_word(ctx: &ExecCtx, id: u64, answer: &Result<Vec<u8>, Error>) -> Option<Vec<u8>> {
    let cancelled = STOPPING.has(ctx, &id);
    STOPPING.remove(ctx, &id);
    let Err(why) = answer else {
        return None;
    };
    let outcome = match cancelled {
        true => Outcome::Cancelled,
        false => Outcome::Errored,
    };
    Some(event("ended", &unanswered(id, outcome, why).to_string()))
}

pub fn unanswered(id: u64, outcome: Outcome, why: &Error) -> Value {
    json!({
        "run": id,
        "outcome": word(outcome),
        "exit_code": Value::Null,
        "line": format!("run {id} ended: {}", why.message),
        "tail": Value::Null,
        "kept": Value::Null,
        "outputs": Value::Null,
    })
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let run = |title: String, id: u64| (title, vec![field("run", Value::count(id))]);
    let (title, fields) = match op {
        Op::Offer {
            offer: Some(offer), ..
        } => (
            format!("Offer runs with {} toolchains", offer.toolchains.len()),
            vec![field(
                "toolchains",
                Value::count(offer.toolchains.len() as u64),
            )],
        ),
        Op::Offer { offer: None, .. } => ("Withdraw this node's offer".to_owned(), Vec::new()),
        Op::Writes { write, .. } => (
            format!("Let this node's runs write {} folders", write.len()),
            vec![field("folders", Value::count(write.len() as u64))],
        ),
        Op::Run { body, .. } => (
            "Ask for a confined run".to_owned(),
            vec![field("body", Value::count(body.len() as u64))],
        ),
        Op::Cancel { id } => run(format!("Cancel run {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of runs", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::Kept { id, .. } => run(
            format!("Keep how run {id} ended, with no modes (refused)"),
            *id,
        ),
        Op::KeptFiles { id, .. } => run(format!("Keep how run {id} ended"), *id),
        Op::End { id, .. } => run(format!("End run {id}'s stream"), *id),
        Op::Expire { id } => run(format!("Expire run {id}"), *id),
        Op::Requeue { id, .. } => run(format!("Put lost run {id} back in the queue"), *id),
        Op::Migrate { limit, .. } => (
            format!("Recode at most {limit} offers or runs kept in the old shape"),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::HandOut { .. } => ("Hand the queued runs out in turn".to_owned(), Vec::new()),
        Op::Lost { node, limit } => (
            format!("Queue again up to {limit} runs of node {}", abi::hex(node)),
            vec![field("limit", Value::count(*limit))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);
