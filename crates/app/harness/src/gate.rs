//! What each harness op needs of the access program, and who owns each key: an agent's, its
//! conversation's and its threads' by its manager, anyone's where no list narrows them, and its
//! threads' kept frames (Record, Ask) and a user's own keys its owner's alone, unless listed.
use ::program::{
    Error, ExecCtx, Need, Ownership, Party, Principal, QueryCtx, Resource, unauthorized,
    unexpected_reply,
};
use identity_contract::{AccountNumber, Category, Kind};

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

pub fn kept_key(thread: u64) -> String {
    format!("threads/{thread}/kept")
}

pub(crate) fn sent_by_agent(ctx: &QueryCtx, agent: AccountNumber) -> bool {
    ctx.env().sender == Some(Principal::Account(agent))
}

pub(crate) fn from_its_program(
    ctx: &QueryCtx,
    resource: &::conversations::Resource,
) -> Result<bool, Error> {
    ctx.sent_by_program(&resource.program)
}

pub(crate) fn stewarded(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    if ctx.env().kernel().is_ok() {
        return Ok(());
    }
    if let Some(mut row) = CONVERSATIONS.get(ctx, &agent)? {
        row.rev += 1;
        CONVERSATIONS.put(ctx, &agent, &row);
    }
    Ok(())
}

pub(crate) fn admits(
    ctx: &QueryCtx,
    account: AccountNumber,
    thread: u64,
    agent: AccountNumber,
) -> Result<(), Error> {
    if account == agent {
        return Ok(());
    }
    let harness = ctx.env().program.clone();
    let access = ctx.env().role(abi::role::ACCESS)?.clone();
    let asked = access::Query::Judge {
        program: harness.clone(),
        actor: vec![Party::Account(account)],
        needs: vec![Need::write(thread_key(thread))],
    };
    match ctx.query::<access::Query, access::Reply>(&access, &asked)? {
        access::Reply::Judged(None) => {}
        access::Reply::Judged(Some(refusal)) => return Err(unauthorized(refusal)),
        other => return Err(unexpected_reply(&access, "Judged", &other)),
    }
    if !CONVERSATIONS.has(ctx, &agent) {
        return Ok(());
    }
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ::ownership::Query::Record {
        program: harness,
        key: CONVERSATIONS.key(&agent),
    };
    let policy = match ctx.query::<::ownership::Query, ::ownership::Reply>(&ownership, &asked)? {
        ::ownership::Reply::Record(Some(record)) => record.policy,
        ::ownership::Reply::Record(None) => return Ok(()),
        other => return Err(unexpected_reply(&ownership, "Record", &other)),
    };
    let asked = ::ownership::Query::Admits { policy, account };
    match ctx.query::<::ownership::Query, ::ownership::Reply>(&ownership, &asked)? {
        ::ownership::Reply::Admits(true) => Ok(()),
        ::ownership::Reply::Admits(false) => Err(unauthorized(format!(
            "account {account} may not bind agent {agent}'s conversations: policy {policy}, which its manager claimed them under, does not admit it"
        ))),
        other => Err(unexpected_reply(&ownership, "Admits", &other)),
    }
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::Close { thread } => match THREADS.get(ctx, thread)? {
            Some(row) if row.closed => Vec::new(),
            _ => thread_needs(ctx, *thread, thread_key(*thread))?,
        },
        Op::CloseBound { resource } if from_its_program(ctx, resource)? => Vec::new(),
        Op::CloseBound { resource } => {
            let mut needs = Vec::new();
            for thread in crate::conversations::bound_in_resource(ctx, resource)? {
                needs.extend(thread_needs(ctx, thread, thread_key(thread))?);
            }
            needs
        }
        Op::Renew { thread } => thread_needs(ctx, *thread, thread_key(*thread))?,
        Op::Bind { thread, .. } => thread_needs(ctx, *thread, thread_key(*thread))?,
        Op::Record { thread, .. } => thread_needs(ctx, *thread, kept_key(*thread))?,
        Op::Ask { thread, .. } => thread_needs(ctx, *thread, kept_key(*thread))?,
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
        | Op::ListModels { .. }
        | Op::RetireRoutes { .. }
        | Op::Revise { .. }
        | Op::Adopt { .. }
        | Op::AdoptContext { .. }
        | Op::Restore { .. }
        | Op::Release { .. }
        | Op::RetirePromptRevisions { .. }
        | Op::SetContext { .. }
        | Op::SetGateway { .. }
        | Op::SetExtensions { .. }
        | Op::IndexUsage { .. }
        | Op::FillUsageHours { .. }
        | Op::FillUsageStats { .. }
        | Op::FillWaitsNotOver { .. }
        | Op::OpenWork { .. }
        | Op::IndexChannels { .. }
        | Op::AdoptTallies { .. }
        | Op::HoldSealed
        | Op::StoreTranscripts { .. }
        | Op::RetireLight { .. }
        | Op::RetirePromises { .. }
        | Op::Sweep
        | Op::RunCall { .. }
        | Op::RetireWaits { .. }
        | Op::RecodeComputeWatches { .. }
        | Op::MovePictures { .. }
        | Op::Covers { .. }
        | Op::BindFor { .. } => Vec::new(),
    })
}

fn thread_needs(ctx: &QueryCtx, thread: u64, key: String) -> Result<Vec<Need>, Error> {
    let by_agent = THREADS
        .get(ctx, &thread)?
        .is_some_and(|row| sent_by_agent(ctx, row.agent));
    Ok(match by_agent {
        true => Vec::new(),
        false => vec![Need::write(key)],
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let (agent, thread_manager, kept) = match key.split_once('/') {
        Some(("agents", agent)) => {
            let agent = agent.trim_end_matches("/conversation").parse().ok();
            (agent, None, false)
        }
        Some(("threads", thread)) => {
            let kept = thread.ends_with("/kept");
            let row = match thread.trim_end_matches("/kept").parse() {
                Ok(thread) => THREADS.get(ctx, &thread)?,
                Err(_) => None,
            };
            let manager = row.as_ref().map(|row| row.manager);
            (row.map(|row| row.agent), manager, kept)
        }
        _ => (None, None, false),
    };
    let kind = match agent {
        Some(agent) => kind(ctx, agent)?,
        None => None,
    };
    let (owner, a_program_agents) = match kind {
        Some(Kind::Program {
            manager, category, ..
        }) => (
            thread_manager.or(Some(manager)),
            matches!(category, Category::Agent),
        ),
        Some(Kind::User | Kind::Foreign { .. }) => (thread_manager.or(agent), false),
        Some(Kind::System(_)) | None => (thread_manager, false),
    };
    let default = match (a_program_agents, kept) {
        (true, false) => Ownership::Anyone,
        (true, true) | (false, _) => Ownership::Owner,
    };
    Ok(Resource {
        owner: owner.map(Party::Account),
        default: Some(default),
    })
}

fn kind(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Kind>, Error> {
    use identity_contract::{Query, Reply};
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(identity, &Query::Profile { number: account })? {
        Reply::Profile(profile) => Ok(profile.map(|profile| profile.kind)),
        other => Err(unexpected_reply(identity, "Profile", &other)),
    }
}
