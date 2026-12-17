//! The compute extension's chain side: a node's owner offers confined runs, each run waits in one
//! queue until a node whose offer and slot's terms take it claims it, once that node reported on every
//! run it holds; its node's beats, what it kept and its end answer it, with no expiry; Lost queues it again.
mod examples;
mod migrate;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, Program, ProgramId, QueryCtx, invalid, not_found,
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
    #[ask(Reply::Handed(PageResponse<Call>))]
    #[tool_query(description = "The runs handed to a node that it has not ended, a page at a time.", example = crate::examples::handed)]
    Handed { node: Vec<u8>, page: PageRequest } = 8,
    #[ask(Reply::Claimable(PageResponse<u64>))]
    #[tool_query(description = "The runs of one page of the queue, oldest first, that a node takes now: its owner's offer holds each run's toolchain and its compute slot's terms take its want. None while the node holds a run it has sent no event or end of yet, since a node takes its next run only once it has reported on every run it holds; next goes on through the queue.", example = crate::examples::claimable)]
    Claimable { node: Vec<u8>, page: PageRequest } = 9,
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
    Handed(PageResponse<Call>) = 8,
    Claimable(PageResponse<u64>) = 9,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub offer: Offer,
}

pub const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
pub const STOPPING: Set<u64> = Set::new("stopping/");
pub const UNREPORTED: Set<(Vec<u8>, u64)> = Set::new("unreported/");
pub const TURN: Item<Vec<u8>> = Item::new("turn");

pub struct Compute;

impl Program for Compute {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[
        OFFERS.table(),
        STOPPING.table(),
        UNREPORTED.table(),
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
            Query::Handed { node, page } => {
                Ok(Reply::Handed(halo_queue::pending_calls(ctx, &node, &page)?))
            }
            Query::Claimable { node, page } => Ok(Reply::Claimable(claimable(ctx, &node, &page)?)),
        }
    }
}

impl Awaiting for Compute {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let named = runs_named(&op);
        for id in &named {
            halo_queue::untimed(&ctx, *id).await?;
        }
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Offer { node, offer } => offered(&ctx, node, offer).await,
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
                let unheld = match toolchain_of(&run) {
                    Some(named) if !held_by_an_offer(&ctx, &named)? => Some(named),
                    _ => None,
                };
                if let Some(named) = unheld {
                    return Err(invalid(format!(
                        "no node's offer holds toolchain {named:?}, so no node would take this run: compute's Offers names the toolchains offered"
                    )));
                }
                let queue = halo_queue::Queue {
                    ask: abi::encode(&run),
                    delivery: Delivery::Events { deliver },
                    wait,
                    unclaimed,
                };
                let id = halo_queue::queue(&ctx, queue, expiring).await?;
                let line = format!("compute accepted run {id}");
                let accepted = json!({ "line": line, "accepted": { "run": id } });
                halo_queue::tell_queued(&ctx, id, event("note", &accepted.to_string()))
            }
            Op::Cancel { id } => cancel(&ctx, id).await,
            Op::Events(events) => {
                halo_queue::events_saying(&ctx, events, expiring, last_word).await?;
                reported(&ctx, &named)
            }
            Op::Kept { .. } => Err(invalid(
                "Kept says no file's mode: a node says how a run ended with KeptFiles",
            )),
            Op::KeptFiles { id, events, kept } => {
                keep(&ctx, id, events, kept, expiring).await?;
                reported(&ctx, &named)
            }
            Op::End { id, events, end } => {
                halo_queue::end_saying(&ctx, id, events, end, last_word).await?;
                reported(&ctx, &named)
            }
            Op::Expire { id } => expired(&ctx, id),
            Op::Requeue { id, why } => {
                requeue(&ctx, id, why).await?;
                reported(&ctx, &named)
            }
            Op::Lost { node, limit } => {
                let lost = lost(&ctx, node, limit).await?;
                ctx.set_return_data(abi::encode(&lost));
                Ok(())
            }
            Op::Migrate { rows, limit } => {
                TURN.remove(&ctx);
                let next = migrate::migrate(&ctx, rows, limit)?;
                ctx.set_return_data(abi::encode(&next));
                Ok(())
            }
            Op::Reported { id } => reported_by_its_node(&ctx, id),
            Op::Claim { ids } => {
                let took = claimed(&ctx, ids).await?;
                ctx.set_return_data(abi::encode(&took));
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
        return Ok(());
    };
    OFFERS.put(ctx, &node, &OwnersOffer { owner, offer });
    Ok(())
}

fn honoured(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = OFFERS.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

fn run_of(ask: &[u8]) -> Result<Run, Error> {
    abi::decode(ask).map_err(error_from)
}

fn toolchain_of(run: &Run) -> Option<String> {
    let body: Value = serde_json::from_slice(&run.body).unwrap_or_default();
    body["toolchain"].as_str().map(str::to_owned)
}

fn holds(offer: &Offer, toolchain: Option<&str>) -> bool {
    toolchain.is_none_or(|named| offer.toolchains.iter().any(|(held, _)| held == named))
}

struct Taker {
    offer: Offer,
    terms: Terms,
}

impl Taker {
    fn of(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Taker>, Error> {
        let Some(offer) = honoured(ctx, node)? else {
            return Ok(None);
        };
        let Some(slot) = halo_queue::placed_on(ctx, node)? else {
            return Ok(None);
        };
        let terms = halo_queue::terms_of(ctx, slot.id)?;
        Ok(Some(Taker { offer, terms }))
    }

    fn takes(&self, run: &Run) -> bool {
        let holds_it = holds(&self.offer, toolchain_of(run).as_deref());
        holds_it & self.terms.takes(&run.want.labels, Some(run.account))
    }
}

fn owes_a_report(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let first = PageRequest::first(1);
    let unreported = UNREPORTED.range_of(ctx, &node.to_vec(), &first)?;
    Ok(!unreported.items.is_empty())
}

fn claimable(ctx: &QueryCtx, node: &[u8], page: &PageRequest) -> Result<PageResponse<u64>, Error> {
    let queued = halo_queue::queued(ctx, &page.bounded(u64::from(MAX_PAGE)))?;
    let taker = match owes_a_report(ctx, node)? {
        true => None,
        false => Taker::of(ctx, node)?,
    };
    let Some(taker) = taker else {
        return Ok(PageResponse {
            height: queued.height,
            items: Vec::new(),
            next: None,
        });
    };
    let mut items = Vec::new();
    for waiting in queued.items {
        if taker.takes(&run_of(&waiting.ask)?) {
            items.push(waiting.id);
        }
    }
    Ok(PageResponse {
        height: queued.height,
        items,
        next: queued.next,
    })
}

async fn claimed(ctx: &Ctx, ids: Vec<u64>) -> Result<Option<u64>, Error> {
    if ids.len() as u64 > u64::from(MAX_PAGE) {
        return Err(invalid(format!("a Claim names at most {MAX_PAGE} runs")));
    }
    let node = ctx.env().signer()?;
    let Some(taker) = Taker::of(ctx, &node)? else {
        return Err(not_found(format!(
            "node {} holds no compute placement and offer to claim runs with",
            abi::hex(&node)
        )));
    };
    if owes_a_report(ctx, &node)? {
        return Ok(None);
    }
    for id in ids {
        let Some(queued) = halo_queue::waiting(ctx, id)? else {
            continue;
        };
        if !taker.takes(&run_of(&queued.ask)?) {
            continue;
        }
        halo_queue::assign_untimed(ctx, id, node.clone()).await?;
        UNREPORTED.insert(ctx, &(node, id));
        return Ok(Some(id));
    }
    Ok(None)
}

fn reported_by_its_node(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let Some(call) = halo_queue::call_of(ctx, id)? else {
        return Ok(());
    };
    if call.node != node {
        return Err(unauthorized(format!(
            "run {id} is handed to node {}, not to this one",
            abi::hex(&call.node)
        )));
    }
    UNREPORTED.remove(ctx, &(node, id));
    Ok(())
}

fn reported(ctx: &ExecCtx, ids: &[u64]) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    for id in ids {
        UNREPORTED.remove(ctx, &(node.clone(), *id));
    }
    Ok(())
}

fn held_by_an_offer(ctx: &QueryCtx, toolchain: &str) -> Result<bool, Error> {
    let mut offers = OFFERS.prefix_of(&());
    loop {
        let page = OFFERS.scan(ctx, offers.clone().limit(u64::from(MAX_PAGE)))?;
        let Some((last, _)) = page.last() else {
            return Ok(false);
        };
        offers = offers.after(OFFERS.key(last));
        for (node, made) in page {
            let offered_by_its_owner = claimed_owner(ctx, &node)? == Some(made.owner);
            let holds_it = holds(&made.offer, Some(toolchain));
            if offered_by_its_owner & holds_it {
                return Ok(true);
            }
        }
    }
}

pub fn claim_rows(node: &[u8]) -> Vec<Vec<u8>> {
    vec![
        halo_queue::queued_rows(),
        UNREPORTED.key(&node.to_vec()),
        OFFERS.key(&node.to_vec()),
    ]
}

async fn requeue(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    if STOPPING.has(ctx, &id) {
        let cut = End::Cut(format!(
            "run {id} was cancelled and its node lost it: {why}"
        ));
        return halo_queue::end_saying(ctx, id, 0, cut, last_word).await;
    }
    let node = abi::hex(&ctx.env().signer()?);
    halo_queue::requeue(ctx, id, requeued(id, &node, &why)).await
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
        UNREPORTED.remove(ctx, &(node.clone(), id));
        if STOPPING.has(ctx, &id) {
            let cut = format!("run {id} was cancelled and its node lost it: {why}");
            halo_queue::cut_saying(ctx, id, cut, last_word).await?;
            continue;
        }
        halo_queue::put_back(ctx, id, requeued(id, &hex, &why)).await?;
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

pub fn kept_by_compute(policy: &ownership::Policy, program: &str) -> bool {
    match &policy.write {
        ownership::Writers::Listed(parties) => {
            parties.contains(&ownership::Party::Program(program.to_owned()))
        }
        _ => false,
    }
}

fn writable(ctx: &QueryCtx, account: AccountNumber, files_kept: &[KeptFile]) -> Result<(), Error> {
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
                let names_compute = kept_by_compute(&policy, &program);
                names_compute || halo_queue::admits(ctx, policy.id, account)?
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

async fn committed(ctx: &Ctx, id: u64, run: &Run, kept: &KeptFiles) -> Result<BlobId, Error> {
    let outside = (kept.files.iter()).find(|file| !within(&run.keep, &file.path));
    if let Some(file) = outside {
        return Err(unauthorized(format!(
            "{} is outside {}, the folder run {id} keeps to",
            file.path, run.keep
        )));
    }
    writable(ctx, run.account, &kept.files)?;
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
    let committed = committed(ctx, id, &run, &kept).await;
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
        Op::Reported { id } => run(format!("Say run {id} is taken up"), *id),
        Op::Claim { ids } => (
            format!("Take one of {} queued runs", ids.len()),
            vec![field("runs", Value::count(ids.len() as u64))],
        ),
        Op::Lost { node, limit } => (
            format!("Queue again up to {limit} runs of node {}", abi::hex(node)),
            vec![field("limit", Value::count(*limit))],
        ),
    };
    describe::Description { title, fields }
}
