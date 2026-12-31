//! What task answers of its tasks to whoever talks about them (who reads and posts on each, whose it
//! is, its title, which take in what is said elsewhere), what it tells whoever keeps the
//! conversations, and the notice it posts there for each step that is no post, to the agents involved.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, wrong_state};
pub(crate) use task_contract::{TASK, linked as link, resource};

use identity_role::{Kind, Reference, Standing, ask};
use messaging_trait::{Address, Block, News, Notice, Post, Said, Status};
use resource_trait::{
    Access, Described, Hearing, Label, Level, Posting, Readers, Resource, To, What as Asked,
};

use crate::state::{PARTICIPANTS, STEPS, TASKS, THREADS};

use crate::{Happened, PageRequest, Stamp, TaskId, TaskRow, What};

pub(crate) fn set_threads(ctx: &ExecCtx, on: bool) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(ctx, "turns threads in task's conversations")?;
    THREADS.put(ctx, &on);
    Ok(())
}

pub(crate) fn follow(ctx: &ExecCtx, task: TaskId, account: AccountNumber) {
    messaging_trait::changed(ctx, resource(task), News::Joined(account));
}

pub(crate) fn retell(ctx: &ExecCtx, task: TaskId) {
    messaging_trait::changed(ctx, resource(task), News::Access);
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn told(what: &What) -> Option<String> {
    let detail = match what {
        What::Opened(_) => "opened".to_owned(),
        What::Now(now) => format!("NOW: {now}"),
        What::Status(status) => format!("status: {status:?}"),
        What::Owner(Some(owner)) => format!("assigned to {owner}"),
        What::Owner(None) => "unassigned".to_owned(),
        What::Title(title) => format!("renamed: {title}"),
        What::Linked(link) => format!("linked {link}"),
        What::Unlinked(link) => format!("unlinked {link}"),
        What::Note(note) => format!("note: {note}"),
        What::Brief(_) => "brief changed".to_owned(),
        What::Kind { link, kind } if kind.is_empty() => format!("unmarked {link}"),
        What::Kind { link, kind } => format!("marked {link} as {kind}"),
        What::Happened { happened, .. } => match happened {
            Happened::Opened { head } => format!("change opened at {}", short(head)),
            Happened::Pushed { head } => format!("pushed {}", short(head)),
            Happened::Reviewed { verdict } | Happened::Review { verdict, .. } => {
                format!("reviewed: {verdict}")
            }
            Happened::Merged { commit } => format!("merged as {}", short(commit)),
            Happened::Closed => "change closed".to_owned(),
            Happened::Checked { context, state, .. } => format!("{context}: {state}"),
            Happened::Said { .. } => return None,
            Happened::Announced {
                text,
                settles,
                asks,
                ..
            } if *settles || *asks => text.clone(),
            Happened::Announced { .. } => return None,
            Happened::Untold { refusal } => format!("its owner was not told: {refusal}"),
        },
        What::Awaits { link, .. } => format!("waits on {link}"),
        What::Unawaited(link) => format!("stopped waiting on {link}"),
    };
    Some(detail)
}

pub(crate) fn wake(ctx: &ExecCtx, task: &TaskRow, at: Stamp, what: &What) -> Result<(), Error> {
    if task.status.is_finished() {
        return Ok(());
    }
    let given = task
        .owner
        .filter(|_| matches!(what, What::Opened(_) | What::Owner(_)));
    tell(ctx, task, at, what, given)
}

pub(crate) fn tell(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    what: &What,
    given: Option<AccountNumber>,
) -> Result<(), Error> {
    let Some(detail) = told(what) else {
        return Ok(());
    };
    let concerns = agents_involved_but(ctx, task, at.by, given)?;
    if concerns.is_empty() {
        return Ok(());
    }
    post_notice(ctx, task, what, (detail, None), concerns);
    Ok(())
}

/// Tells the agents a step concerns, and gives its owner the turn where the step is theirs to act
/// on, whoever caused it: a notice passes the turn to whom its words tag.
pub(crate) fn notify(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    what: &What,
    theirs: Option<(AccountNumber, String)>,
) -> Result<(), Error> {
    let owner = theirs.as_ref().map(|(owner, _)| *owner);
    let detail = told(what);
    let concerns = match &detail {
        Some(_) => agents_involved_but(ctx, task, at.by, owner)?,
        None => owner.into_iter().collect(),
    };
    if concerns.is_empty() {
        return Ok(());
    }
    let words = theirs.map(|(owner, words)| (format!("<@{owner}> {words}"), words));
    let (text, words) = words.unzip();
    let detail = detail.or(words).unwrap_or_default();
    post_notice(ctx, task, what, (detail, text), concerns);
    Ok(())
}

fn post_notice(
    ctx: &ExecCtx,
    task: &TaskRow,
    what: &What,
    (detail, text): (String, Option<String>),
    concerns: Vec<AccountNumber>,
) {
    let link = match what {
        What::Happened { link, .. } => link.clone(),
        _ => None,
    };
    let notice = Notice {
        kind: TASK.to_owned(),
        group: format!("task-{}", task.id),
        subject: task.title.clone(),
        link,
        status: Status::Note,
        detail,
        concerns,
    };
    let post = Post {
        at: Address::of(resource(task.id)),
        message_id: notice_id(task.id, task.steps.saturating_sub(1)),
        said: Said::Notice {
            notice,
            text,
            by: None,
        },
        author: None,
    };
    messaging_trait::post(ctx, post);
}

fn agents_involved_but(
    ctx: &QueryCtx,
    task: &TaskRow,
    author: AccountNumber,
    given: Option<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let participants = PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&task.id))?;
    let mut counted = BTreeSet::new();
    let others = (task.owner.into_iter())
        .chain(task.requester)
        .chain(participants.into_iter().map(|(_, account)| account))
        .filter(|account| *account != author || given == Some(*account))
        .filter(|account| counted.insert(*account));
    agents_among(ctx, others.collect())
}

fn agents_among(ctx: &QueryCtx, accounts: Vec<AccountNumber>) -> Result<Vec<AccountNumber>, Error> {
    let agents = (agents(ctx, accounts)?.into_iter()).map(|(account, _)| account);
    Ok(agents.collect())
}

fn agents(
    ctx: &QueryCtx,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<(AccountNumber, Standing)>, Error> {
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let are = accounts.into_iter().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?.into_iter().flatten();
    let agents = known.filter_map(|known| {
        let known = known.read()?;
        match known.kind()? {
            Kind::Program { standing, .. } => Some((known.number, standing)),
            _ => None,
        }
    });
    Ok(agents.collect())
}

/// How an account that is an agent stands; none for one that is no agent.
pub(crate) fn agent(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Standing>, Error> {
    let found = agents(ctx, vec![account])?.into_iter().next();
    Ok(found.map(|(_, standing)| standing))
}

pub(crate) fn is_agent(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(agent(ctx, account)?.is_some())
}

/// Posts `lines` as `account` in a task's conversation, once for a question asked at height `asked`.
pub(crate) fn answer(
    ctx: &ExecCtx,
    task: TaskId,
    account: AccountNumber,
    asked: u64,
    lines: Vec<String>,
) -> Result<(), Error> {
    if messaging_trait::seated(ctx).is_none() {
        return Err(wrong_state(
            "this network keeps no conversations to answer in",
        ));
    }
    let post = Post {
        at: Address::of(resource(task)),
        message_id: format!("task-{task}-answer-{account}-{asked}"),
        said: Said::Blocks(lines.into_iter().map(Block::paragraph).collect()),
        author: Some(Principal::Account(account)),
    };
    messaging_trait::post(ctx, post);
    Ok(())
}

fn notice_id(task: TaskId, step: u32) -> String {
    format!("task-{task}-step-{step}")
}

fn has_a_standing_notice(ctx: &QueryCtx, task: TaskId, step: u32) -> Result<bool, Error> {
    let message = messaging_trait::message(ctx, notice_id(task, step), None)?;
    Ok(message.is_some_and(|message| {
        let is_a_notice_of_task = message.notice().is_some_and(|notice| notice.kind == TASK);
        is_a_notice_of_task && message.at == Address::of(resource(task))
    }))
}

pub(crate) fn withdraw_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = STEPS.range(ctx, page)?;
    for ((task, step), row) in walked.items {
        let sends_a_notice = told(&row.what).is_some();
        if sends_a_notice {
            continue;
        }
        if has_a_standing_notice(ctx, task, step)? {
            messaging_trait::delete(ctx, notice_id(task, step));
        }
    }
    Ok(walked.next)
}

fn task_of(kind: &str, id: &str) -> Option<TaskId> {
    let names_a_task = kind == TASK;
    if !names_a_task {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    if !crate::kept::tells_its_readers(ctx, task)? {
        return Ok(None);
    }
    let kept_to = crate::kept::readers(ctx, task)?;
    let posting = match (row.status.is_finished(), &kept_to) {
        (true, _) => Posting::Closed,
        (false, Some(_)) => Posting::Asked,
        (false, None) => Posting::Anyone,
    };
    Ok(Some(Access {
        readers: kept_to.map_or(Readers::Anyone, Readers::Peers),
        posting,
        hearing: Some(Hearing {
            owner: row.owner,
            level: Level::All,
        }),
        apart: false,
        threads: THREADS.get(ctx)?.unwrap_or(false),
        tells_around: false,
        rules: Some(crate::kept_to::asked(ctx)?),
    }))
}

pub(crate) fn keeps_to(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Vec<Resource>, Error> {
    match task_of(kind, id) {
        Some(task) => crate::kept_to::keeps_to(ctx, task),
        None => Ok(Vec::new()),
    }
}

pub(crate) fn admits(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    to: To,
    who: Vec<Principal>,
) -> Result<Vec<Principal>, Error> {
    let Some(access) = access(ctx, kind, id)? else {
        return Ok(Vec::new());
    };
    let readers = |one: &Principal| match (&access.readers, one) {
        (Readers::Anyone, _) => true,
        (Readers::Peers(peers), Principal::Account(account)) => peers.contains(account),
        (Readers::Peers(_), Principal::Root) => false,
    };
    let is_let = |one: &Principal| match to {
        To::Post => access.posting != Posting::Closed && readers(one),
        To::TakePart | To::Answer => true,
        To::BeNamed => resource_trait::is_of_this_network(one),
    };
    Ok(who.into_iter().filter(is_let).collect())
}

pub(crate) fn describe(ctx: &QueryCtx, what: Asked) -> Result<Option<Described>, Error> {
    let env = ctx.env();
    let program = env.program.as_str();
    let (at, seq, label) = match what {
        Asked::Object { part, .. } if !part.is_empty() => return Ok(None),
        Asked::Item { .. } => return Ok(None),
        Asked::Object { kind, id, .. } => {
            let at = Address::of(messaging_trait::Resource::new(program, &kind, &id));
            let Some(label) = label(ctx, &kind, &id)? else {
                return Ok(None);
            };
            (at, None, Some(label))
        }
        Asked::Link { tail } => {
            let Some(named) = link(&tail) else {
                return Ok(None);
            };
            let at = messaging_trait::Resource::new(program, &named.kind, &named.id);
            (Address::of(at), named.seq, None)
        }
    };
    Ok(Some(Described { at, seq, label }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let (Some(task), Principal::Account(account)) = (task_of(kind, id), sender) else {
        return Ok(false);
    };
    if !crate::kept::tells_its_readers(ctx, task)? {
        return Ok(false);
    }
    Ok(crate::kept::readers(ctx, task)?.is_some_and(|readers| readers.contains(account)))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    if !crate::kept::asked_by_its_conversation(ctx, task)? {
        return Ok(None);
    }
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(Label {
        title: row.title,
        path: vec![task.to_string()],
    }))
}
