//! What agents waited for before every call came to report its own end: each conversation that still
//! had such a wait hears once how those things stand now, and every row of them goes, a page a run.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::PageRequest;

use crate::state::{
    ARMED, MESSAGE_WAITS, MESSAGE_WAITS_AT, NOT_OVER, NOT_OVER_FILL_DONE, NOT_OVER_FILLED, THREADS,
    WAIT_COUNT, WAIT_WAKES, WAITING, WAITS, WAKE_WAITS, WATCHED,
};
use crate::turns::say;
use crate::{Body, HarnessNotice, Op, Until, WaitFor};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitRow {
    pub id: u64,
    pub agent: AccountNumber,
    pub thread: u64,
    pub made: u64,
    pub event: WaitFor,
    pub ended: Option<Ended>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    pub height: u64,
    pub text: String,
}

pub(crate) const TABLES: &[&str] = &[
    ARMED.prefix(),
    WAITS.prefix(),
    WAITING.prefix(),
    WAIT_WAKES.prefix(),
    WAKE_WAITS.prefix(),
    MESSAGE_WAITS.prefix(),
    MESSAGE_WAITS_AT.prefix(),
    WATCHED.prefix(),
    NOT_OVER.pairs_table().name,
    NOT_OVER.counts_table().name,
];

pub(crate) fn cleared_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let (told, after) = match after {
        Some(row) if ARMED.owns(&row) => (Some(row), None),
        after => (None, after),
    };
    if after.is_none() {
        let next = ARMED.batch(ctx, told.as_deref(), 1)?.rows;
        if let Some(((thread, _), ())) = next.first() {
            let armed = ARMED.scan(ctx, ARMED.prefix_of(thread))?;
            over_in(ctx, *thread, &armed)?;
            return Ok(armed.last().map(|last| ARMED.key(last)));
        }
    }
    let next = moves::clear(ctx, &TABLES[1..], after, limit);
    if next.is_none() {
        WAIT_COUNT.remove(ctx);
        NOT_OVER_FILLED.remove(ctx);
        NOT_OVER_FILL_DONE.remove(ctx);
    }
    Ok(next)
}

fn over_in(ctx: &ExecCtx, thread: u64, armed: &[(u64, u64)]) -> Result<(), Error> {
    let mut left = Vec::new();
    for (_, wait) in armed {
        ARMED.remove(ctx, &(thread, *wait));
        let written = ctx.get(WAITS.key(wait));
        let read = written.and_then(|row| abi::decode::<WaitRow>(&row).ok());
        let Some(row) = read else {
            continue;
        };
        if let WaitFor::Message { channel, .. } = &row.event
            && WATCHED.has(ctx, wait)
            && acts(ctx, row.agent)?
        {
            crate::listening::watch(ctx, row.agent, channel, false)?;
        }
        left.push(stands(ctx, &row.event));
    }
    let open = THREADS.get(ctx, &thread)?.filter(|row| !row.closed);
    let (Some(mut row), false) = (open, left.is_empty()) else {
        return Ok(());
    };
    let notice = HarnessNotice::WaitsGone { left };
    say(ctx, &mut row, Body::Harness { notice })?;
    THREADS.put(ctx, &thread, &row);
    if acts(ctx, row.agent)? {
        let resume = Op::Resume { thread };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    }
    Ok(())
}

fn acts(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    Ok(crate::agents::running(ctx, agent)?.is_some())
}

fn stands(ctx: &QueryCtx, event: &WaitFor) -> String {
    let unwatched = |what: String| format!("{what}: no longer watched");
    match event {
        WaitFor::Height { height } => unwatched(format!("block {height}")),
        WaitFor::Pod { name } => unwatched(format!("pod {name}")),
        WaitFor::Message { channel, from, .. } => {
            let who = from.map_or("anyone".to_owned(), |from| format!("account {from}"));
            unwatched(format!("a message from {who} in chat channel {channel}"))
        }
        WaitFor::Ref { repo, reference } => unwatched(format!("{reference} in {repo}")),
        WaitFor::File { path } => unwatched(path.clone()),
        WaitFor::Change { repo, n } => change_stands(ctx, repo, *n, "to move or be reviewed"),
        WaitFor::Settled { repo, n, until } => {
            let until = match until {
                Until::Merged => "to be merged",
                Until::Closed => "to be closed",
                Until::Either => "to be merged or closed",
            };
            change_stands(ctx, repo, *n, until)
        }
        WaitFor::Status {
            repo,
            commit,
            context,
        } => checks_stand(ctx, repo, commit, context.as_deref()),
        WaitFor::Work { program, about } => {
            unwatched(about.clone().unwrap_or_else(|| program.clone()))
        }
    }
}

fn change_stands(ctx: &QueryCtx, repo: &str, n: u64, waited: &str) -> String {
    let asked = forge_contract::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::first(1),
    };
    let now = match ctx.query(forge_contract::PROGRAM, &asked) {
        Ok(forge_contract::Reply::Change { change, .. }) => match change.state {
            forge_contract::ChangeState::Open => "it is open",
            forge_contract::ChangeState::Closed => "it is closed",
            forge_contract::ChangeState::Merged => "it is merged",
        },
        Ok(_) | Err(_) => "it does not read now",
    };
    format!("change {n} in {repo} {waited}: {now}")
}

fn checks_stand(ctx: &QueryCtx, repo: &str, commit: &str, context: Option<&str>) -> String {
    let what = match context {
        Some(context) => format!("{context} on commit {commit} in {repo}"),
        None => format!("the checks on commit {commit} in {repo}"),
    };
    let asked = forge_contract::Query::Statuses {
        repo: repo.to_owned(),
        commit: commit.to_owned(),
        page: PageRequest::every(),
    };
    let now = match ctx.query(forge_contract::PROGRAM, &asked) {
        Ok(forge_contract::Reply::Statuses { page, .. }) => {
            let named = page
                .items
                .into_iter()
                .filter(|row| context.is_none_or(|context| row.context == context));
            let now: Vec<String> = named
                .map(|row| format!("{} {}", row.context, row.state.word()))
                .collect();
            now.join(", ")
        }
        Ok(_) | Err(_) => String::new(),
    };
    match now.is_empty() {
        true => format!("{what}: none reads now"),
        false => format!("{what}: {now}"),
    }
}
