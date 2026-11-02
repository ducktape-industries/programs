//! What each harness op needs of the access program, and who owns each key: an agent, its
//! conversation and its threads by its manager. Another's Close, Renew, NewThread or ForkThread of
//! an agent's conversation also answers to its claimed conversations row's policy, else its manager.
use ::program::{
    Error, ExecCtx, Need, Ownership, Party, Principal, QueryCtx, Resource, unauthorized,
    unexpected_reply,
};
use abi::role::identity::{AccountNumber, Kind};

use crate::Op;
use crate::agents::harnessed_agent;
use crate::state::{CONVERSATIONS, THREADS};

pub fn agent_key(agent: AccountNumber) -> String {
    format!("agents/{agent}")
}

pub fn conversation_key(agent: AccountNumber) -> String {
    format!("agents/{agent}/conversation")
}

pub fn thread_key(thread: u64) -> String {
    format!("threads/{thread}")
}

pub(crate) fn sent_by_agent(ctx: &QueryCtx, agent: AccountNumber) -> bool {
    ctx.env().sender == Some(Principal::Account(agent))
}

pub(crate) fn stewarded(
    ctx: &ExecCtx,
    agent: AccountNumber,
    manager: AccountNumber,
) -> Result<(), Error> {
    if ctx.env().kernel().is_ok() {
        return Ok(());
    }
    if let Some(mut row) = CONVERSATIONS.get(ctx, &agent)? {
        row.rev += 1;
        CONVERSATIONS.put(ctx, &agent, &row);
        return Ok(());
    }
    if ctx.env().sender == Some(Principal::Account(manager)) {
        return Ok(());
    }
    Err(unauthorized(format!(
        "agent {agent}'s conversations answer to its manager, account {manager}, or once it claims them (ClaimConversations) to whom that row's policy lists, not to {:?}",
        ctx.env().actor()
    )))
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::Close { thread } => match THREADS.get(ctx, thread)? {
            Some(row) if row.closed => Vec::new(),
            _ => thread_needs(ctx, *thread)?,
        },
        Op::Renew { thread } => thread_needs(ctx, *thread)?,
        Op::Bind { thread, .. } => thread_needs(ctx, *thread)?,
        Op::Record { thread, .. } => thread_needs(ctx, *thread)?,
        Op::Ask { thread, .. } => thread_needs(ctx, *thread)?,
        Op::OpenExternal { agent, .. } if sent_by_agent(ctx, *agent) => Vec::new(),
        Op::OpenExternal { agent, .. } => vec![Need::write(conversation_key(*agent))],
        Op::NewThread { agent } if sent_by_agent(ctx, *agent) => Vec::new(),
        Op::NewThread { agent } | Op::ForkThread { agent } => match harnessed_agent(ctx, *agent)? {
            Some(_) => vec![Need::write(conversation_key(*agent))],
            None => Vec::new(),
        },
        #[allow(deprecated)]
        Op::Attributed(_)
        | Op::Streamed { .. }
        | Op::StreamedBatch { .. }
        | Op::OpenThread { .. }
        | Op::Book { .. }
        | Op::Unbook { .. }
        | Op::RunBooked
        | Op::Resume { .. }
        | Op::ChangeModel { .. }
        | Op::Retry { .. }
        | Op::Report { .. }
        | Op::Watch { .. }
        | Op::Heard { .. }
        | Op::Wait { .. }
        | Op::Unwait { .. }
        | Op::ClaimConversations { .. }
        | Op::AdoptOwners { .. }
        | Op::SetRoute { .. }
        | Op::RemoveRoute { .. }
        | Op::ListModels { .. }
        | Op::ServeManaged { .. }
        | Op::ShareService { .. }
        | Op::SetContext { .. }
        | Op::SetGateway { .. }
        | Op::IndexUsage { .. }
        | Op::FillUsageHours { .. }
        | Op::FillUsageStats { .. }
        | Op::IndexChannels { .. }
        | Op::AdoptTallies { .. }
        | Op::HoldSealed
        | Op::StoreTranscripts { .. }
        | Op::RetireLight { .. }
        | Op::RetirePromises { .. }
        | Op::Sweep
        | Op::RunCall { .. }
        | Op::RetireWaits { .. } => Vec::new(),
    })
}

fn thread_needs(ctx: &QueryCtx, thread: u64) -> Result<Vec<Need>, Error> {
    let by_agent = THREADS
        .get(ctx, &thread)?
        .is_some_and(|row| sent_by_agent(ctx, row.agent));
    Ok(match by_agent {
        true => Vec::new(),
        false => vec![Need::write(thread_key(thread))],
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let owner = match key.split_once('/') {
        Some(("agents", agent)) => match agent.trim_end_matches("/conversation").parse() {
            Ok(agent) => manager(ctx, agent)?,
            Err(_) => None,
        },
        Some(("threads", thread)) => match thread.parse() {
            Ok(thread) => THREADS.get(ctx, &thread)?.map(|row| row.manager),
            Err(_) => None,
        },
        _ => None,
    };
    Ok(Resource {
        owner: owner.map(Party::Account),
        default: Some(Ownership::Owner),
    })
}

fn manager(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<AccountNumber>, Error> {
    use abi::role::identity::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let profile = match ctx.query::<Query, Reply>(identity, &Query::Profile(agent))? {
        Reply::Profile(profile) => profile,
        other => return Err(unexpected_reply(identity, "Profile", &other)),
    };
    Ok(profile.and_then(|profile| match profile.kind {
        Kind::Program { manager, .. } => Some(manager),
        Kind::User | Kind::System(_) => None,
    }))
}
