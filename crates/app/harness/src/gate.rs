//! Who acts on an agent's conversations: the agent, its manager (a user itself), the owners group on
//! what harness runs, or, once claimed, whom the row's policy admits. What each op needs of the
//! access program where one fills that role, and who owns each key there.
use ::program::{
    Error, ExecCtx, Need, Ownership, Party, Principal, QueryCtx, Resource, code, unauthorized,
    unexpected_reply,
};
use identity_contract::{AccountNumber, Kind};

use crate::agents::harnessed_agent;
use crate::state::{CONVERSATIONS, THREADS};
use crate::{Op, ThreadRow};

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
    resource: &::conversations_contract::Resource,
) -> Result<bool, Error> {
    ctx.sent_by_program(&resource.program)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Run,
    SpeakAsTheAgent,
}

pub(crate) fn stewarded(
    ctx: &ExecCtx,
    agent: AccountNumber,
    opened_under: Option<AccountNumber>,
    act: Act,
) -> Result<(), Error> {
    if ctx.env().kernel().is_ok() {
        return Ok(());
    }
    if let Some(mut row) = CONVERSATIONS.get(ctx, &agent)? {
        row.rev += 1;
        CONVERSATIONS.put(ctx, &agent, &row);
        return Ok(());
    }
    let the_kernel_asked_access = ctx.env().roles.get(abi::role::ACCESS).is_some();
    if the_kernel_asked_access {
        return Ok(());
    }
    unclaimed(ctx, ctx.sender_account()?, agent, opened_under, act)
}

fn unclaimed(
    ctx: &QueryCtx,
    account: AccountNumber,
    agent: AccountNumber,
    opened_under: Option<AccountNumber>,
    act: Act,
) -> Result<(), Error> {
    if account == agent || manager(ctx, agent, opened_under)? == Some(account) {
        return Ok(());
    }
    let owners = match act {
        Act::Run => Owners::of(ctx, agent)?,
        Act::SpeakAsTheAgent => Owners::MayNot,
    };
    if owners.hold(ctx, account)? {
        return Ok(());
    }
    let (named, unnamed) = match owners {
        Owners::Group(_) => (", a member of the network's owners group", ""),
        Owners::Unnamed => (
            "",
            "; a member of the network's owners group may too, but this network names none yet, which the validators' vote does with ownership's NameOwners",
        ),
        Owners::MayNot => ("", ""),
    };
    Err(unauthorized(format!(
        "account {account} may not act on agent {agent}'s conversations: the agent, its manager{named} or whom the manager's policy lists once it claims them (ClaimConversations) may{unnamed}"
    )))
}

pub(crate) fn admits(ctx: &QueryCtx, account: AccountNumber, row: &ThreadRow) -> Result<(), Error> {
    admits_to(
        ctx,
        account,
        row.agent,
        thread_key(row.id),
        Some(row.manager),
    )
}

pub(crate) fn may_start(
    ctx: &QueryCtx,
    account: AccountNumber,
    agent: AccountNumber,
) -> Result<bool, Error> {
    answered(admits_to(
        ctx,
        account,
        agent,
        conversation_key(agent),
        None,
    ))
}

pub(crate) fn may_close(
    ctx: &QueryCtx,
    account: AccountNumber,
    row: &ThreadRow,
) -> Result<bool, Error> {
    answered(admits(ctx, account, row))
}

fn answered(admitted: Result<(), Error>) -> Result<bool, Error> {
    match admitted {
        Ok(()) => Ok(true),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(false),
        Err(failed) => Err(failed),
    }
}

fn admits_to(
    ctx: &QueryCtx,
    account: AccountNumber,
    agent: AccountNumber,
    key: String,
    opened_under: Option<AccountNumber>,
) -> Result<(), Error> {
    if account == agent {
        return Ok(());
    }
    let access = ctx.env().roles.get(abi::role::ACCESS).cloned();
    let owners = Owners::of(ctx, agent)?.hold(ctx, account)?;
    if let Some(access) = access.as_ref().filter(|_| !owners) {
        judged(ctx, access, account, key)?;
    }
    match claimed_under(ctx, agent)? {
        Some(policy) => policy_admits(ctx, policy, account, agent),
        None if access.is_some() => Ok(()),
        None => unclaimed(ctx, account, agent, opened_under, Act::Run),
    }
}

fn policy_admits(
    ctx: &QueryCtx,
    policy: ::ownership_contract::PolicyId,
    account: AccountNumber,
    agent: AccountNumber,
) -> Result<(), Error> {
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ::ownership_contract::Query::Admits { policy, account };
    match ctx
        .query::<::ownership_contract::Query, ::ownership_contract::Reply>(&ownership, &asked)?
    {
        ::ownership_contract::Reply::Admits(true) => Ok(()),
        ::ownership_contract::Reply::Admits(false) => Err(unauthorized(format!(
            "account {account} may not bind agent {agent}'s conversations: policy {policy}, which its manager claimed them under, does not admit it"
        ))),
        other => Err(unexpected_reply(&ownership, "Admits", &other)),
    }
}

fn claimed_under(
    ctx: &QueryCtx,
    agent: AccountNumber,
) -> Result<Option<::ownership_contract::PolicyId>, Error> {
    if !CONVERSATIONS.has(ctx, &agent) {
        return Ok(None);
    }
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ::ownership_contract::Query::Record {
        program: ctx.env().program.clone(),
        key: CONVERSATIONS.key(&agent),
    };
    match ctx
        .query::<::ownership_contract::Query, ::ownership_contract::Reply>(&ownership, &asked)?
    {
        ::ownership_contract::Reply::Record(record) => Ok(record.map(|record| record.policy)),
        other => Err(unexpected_reply(&ownership, "Record", &other)),
    }
}

fn judged(
    ctx: &QueryCtx,
    access: &::program::ProgramId,
    account: AccountNumber,
    key: String,
) -> Result<(), Error> {
    let asked = access_contract::Query::Judge {
        program: ctx.env().program.clone(),
        actor: vec![Party::Account(account)],
        needs: vec![Need::write(key)],
    };
    match ctx.query::<access_contract::Query, access_contract::Reply>(access, &asked)? {
        access_contract::Reply::Judged(None) => Ok(()),
        access_contract::Reply::Judged(Some(refusal)) => Err(unauthorized(refusal)),
        other => Err(unexpected_reply(access, "Judged", &other)),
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
        Op::ChangeModel { thread, .. } => thread_needs(ctx, *thread, false)?,
        Op::Record { thread, .. } => thread_needs(ctx, *thread, true)?,
        Op::Ask { thread, .. } => thread_needs(ctx, *thread, true)?,
        Op::OpenExternal { agent, .. } if sent_by_agent(ctx, *agent) => Vec::new(),
        Op::OpenExternal { agent, .. } => conversation_needs(ctx, *agent)?,
        Op::DrainOwed { agent, .. } => conversation_needs(ctx, *agent)?,
        Op::LetGo { of } => match crate::let_go::waits_in(ctx, of)? {
            Some((_, Some(thread))) => thread_needs(ctx, thread, false)?,
            Some((agent, None)) if !sent_by_agent(ctx, agent) => conversation_needs(ctx, agent)?,
            _ => Vec::new(),
        },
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
        | Op::Retry { .. }
        | Op::Report { .. }
        | Op::Watch { .. }
        | Op::Heard { .. }
        | Op::Wait { .. }
        | Op::WaitSince { .. }
        | Op::Unwait { .. }
        | Op::LookBack { .. }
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
        | Op::CarryOn
        | Op::FillOpenPlaces { .. }
        | Op::EndReadCustody { .. }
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
        | Op::Announced(_)
        | Op::Tell { .. }
        | Op::TakeBack { .. }
        | Op::Unran { .. }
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
        Some(Principal::Account(sender)) => Owners::of(ctx, agent)?.hold(ctx, sender),
        _ => Ok(false),
    }
}

enum Owners {
    Group(ownership_contract::GroupId),
    Unnamed,
    MayNot,
}

impl Owners {
    fn of(ctx: &QueryCtx, agent: AccountNumber) -> Result<Self, Error> {
        match kind(ctx, agent)? {
            Some(Kind::Program { .. }) => {}
            _ => return Ok(Self::MayNot),
        }
        let named = ownership_contract::network_owners_or(ctx, &crate::state::OWNERS)?;
        Ok(named.map_or(Self::Unnamed, Self::Group))
    }

    fn hold(&self, ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
        match self {
            Self::Group(group) => {
                let owners = ownership_contract::Party::Group(*group);
                ownership_contract::acts_for(ctx, &owners, account)
            }
            Self::Unnamed | Self::MayNot => Ok(false),
        }
    }
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let (agent, opened_under) = match key.split_once('/') {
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
    let owner = match agent {
        Some(agent) => manager(ctx, agent, opened_under)?,
        None => None,
    };
    Ok(Resource {
        owner: owner.map(Party::Account),
        default: Some(Ownership::Owner),
    })
}

fn manager(
    ctx: &QueryCtx,
    agent: AccountNumber,
    opened_under: Option<AccountNumber>,
) -> Result<Option<AccountNumber>, Error> {
    Ok(match kind(ctx, agent)? {
        Some(Kind::Program { manager, .. }) => Some(manager),
        Some(Kind::User | Kind::Foreign { .. }) => Some(agent),
        Some(Kind::System(_)) | None => opened_under,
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
