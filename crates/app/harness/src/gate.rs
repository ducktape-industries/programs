//! What each harness op needs of the access program, and who owns each key: an agent's, its
//! conversation's and its threads' by its manager, a user's by itself, each its owner's alone unless
//! a list names more. The agent's own ops pass, and on a program agent's unkept keys the owners group's.
use ::program::{
    Error, ExecCtx, Need, Ownership, Party, Principal, QueryCtx, Resource, not_found, unauthorized,
    unexpected_reply,
};
use identity_contract::{AccountNumber, Kind};

use crate::Op;
use crate::agents::harnessed_agent;
use crate::state::{CONVERSATIONS, OWNERS, THREADS};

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

pub(crate) fn set_owners(ctx: &ExecCtx, group: ownership::GroupId) -> Result<(), Error> {
    crate::network_context::by_the_vote_or_the_names_holder(ctx, "names the owners group")?;
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Group { id: group };
    match ctx.query::<ownership::Query, ownership::Reply>(&guardian, &asked)? {
        ownership::Reply::Group(Some(_)) => {}
        ownership::Reply::Group(None) => {
            return Err(not_found(format!("ownership has no group {group}")));
        }
        other => return Err(unexpected_reply(&guardian, "Group", &other)),
    }
    OWNERS.put(ctx, &group);
    Ok(())
}

pub(crate) fn owners(ctx: &QueryCtx) -> Result<Option<ownership::GroupId>, Error> {
    OWNERS.get(ctx)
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
    if !of_the_owners(ctx, account, agent)? {
        judged(ctx, account, thread)?;
    }
    if !CONVERSATIONS.has(ctx, &agent) {
        return Ok(());
    }
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ::ownership::Query::Record {
        program: ctx.env().program.clone(),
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

fn judged(ctx: &QueryCtx, account: AccountNumber, thread: u64) -> Result<(), Error> {
    let Some(access) = ctx.env().roles.get(abi::role::ACCESS).cloned() else {
        return Ok(());
    };
    let asked = access::Query::Judge {
        program: ctx.env().program.clone(),
        actor: vec![Party::Account(account)],
        needs: vec![Need::write(thread_key(thread))],
    };
    match ctx.query::<access::Query, access::Reply>(&access, &asked)? {
        access::Reply::Judged(None) => Ok(()),
        access::Reply::Judged(Some(refusal)) => Err(unauthorized(refusal)),
        other => Err(unexpected_reply(&access, "Judged", &other)),
    }
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::Close { thread } => match THREADS.get(ctx, thread)? {
            Some(row) if row.closed => Vec::new(),
            _ => thread_needs(ctx, *thread, false)?,
        },
        Op::CloseBound { resource } if from_its_program(ctx, resource)? => Vec::new(),
        Op::CloseBound { resource } => {
            let mut needs = Vec::new();
            for thread in crate::conversations::bound_in_resource(ctx, resource)? {
                needs.extend(thread_needs(ctx, thread, false)?);
            }
            needs
        }
        Op::Renew { thread } => thread_needs(ctx, *thread, false)?,
        Op::Bind { thread, .. } => thread_needs(ctx, *thread, false)?,
        Op::Record { thread, .. } => thread_needs(ctx, *thread, true)?,
        Op::Ask { thread, .. } => thread_needs(ctx, *thread, true)?,
        Op::OpenExternal { agent, .. } if sent_by_agent(ctx, *agent) => Vec::new(),
        Op::OpenExternal { agent, .. } => conversation_needs(ctx, *agent)?,
        Op::DrainOwed { agent, .. } => conversation_needs(ctx, *agent)?,
        Op::NewThread { agent } | Op::ForkThread { agent } if sent_by_agent(ctx, *agent) => {
            Vec::new()
        }
        Op::NewThread { agent } | Op::ForkThread { agent } => match harnessed_agent(ctx, *agent)? {
            Some(_) => conversation_needs(ctx, *agent)?,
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
        | Op::SetOwners { .. }
        | Op::IndexUsage { .. }
        | Op::FillUsageHours { .. }
        | Op::FillUsageStats { .. }
        | Op::FillWaitsNotOver { .. }
        | Op::OpenWork { .. }
        | Op::Hand { .. }
        | Op::Carried { .. }
        | Op::Posted(_)
        | Op::Answered { .. }
        | Op::TakeOverTurns { .. }
        | Op::Register
        | Op::WithdrawResumeNotices { .. }
        | Op::RespellPlaceKeys { .. }
        | Op::Rested { .. }
        | Op::CloseQuiet { .. }
        | Op::IndexChannels { .. }
        | Op::FillOpenPlaces { .. }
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
        | Op::MoveQueued { .. }
        | Op::RetireUnanswered { .. }
        | Op::Covers { .. }
        | Op::Give { .. }
        | Op::BindFor { .. } => Vec::new(),
    })
}

fn thread_needs(ctx: &QueryCtx, thread: u64, kept: bool) -> Result<Vec<Need>, Error> {
    let key = match kept {
        true => kept_key(thread),
        false => thread_key(thread),
    };
    let passes = match THREADS.get(ctx, &thread)? {
        Some(row) if sent_by_agent(ctx, row.agent) => true,
        Some(row) if !kept => sent_by_the_owners(ctx, row.agent)?,
        _ => false,
    };
    Ok(match passes {
        true => Vec::new(),
        false => vec![Need::write(key)],
    })
}

fn conversation_needs(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<Need>, Error> {
    Ok(match sent_by_the_owners(ctx, agent)? {
        true => Vec::new(),
        false => vec![Need::write(conversation_key(agent))],
    })
}

fn sent_by_the_owners(ctx: &QueryCtx, agent: AccountNumber) -> Result<bool, Error> {
    match ctx.env().sender {
        Some(Principal::Account(sender)) => of_the_owners(ctx, sender, agent),
        _ => Ok(false),
    }
}

fn of_the_owners(
    ctx: &QueryCtx,
    account: AccountNumber,
    agent: AccountNumber,
) -> Result<bool, Error> {
    let Some(group) = OWNERS.get(ctx)? else {
        return Ok(false);
    };
    match kind(ctx, agent)? {
        Some(Kind::Program { .. }) => {
            ownership::acts_for(ctx, &ownership::Party::Group(group), account)
        }
        _ => Ok(false),
    }
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let (agent, thread_manager) = match key.split_once('/') {
        Some(("agents", agent)) => {
            let agent = agent.trim_end_matches("/conversation").parse().ok();
            (agent, None)
        }
        Some(("threads", thread)) => {
            let row = match thread.trim_end_matches("/kept").parse() {
                Ok(thread) => THREADS.get(ctx, &thread)?,
                Err(_) => None,
            };
            let manager = row.as_ref().map(|row| row.manager);
            (row.map(|row| row.agent), manager)
        }
        _ => (None, None),
    };
    let kind = match agent {
        Some(agent) => kind(ctx, agent)?,
        None => None,
    };
    let owner = match kind {
        Some(Kind::Program { manager, .. }) => thread_manager.or(Some(manager)),
        Some(Kind::User | Kind::Foreign { .. }) => thread_manager.or(agent),
        Some(Kind::System(_)) | None => thread_manager,
    };
    Ok(Resource {
        owner: owner.map(Party::Account),
        default: Some(Ownership::Owner),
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
