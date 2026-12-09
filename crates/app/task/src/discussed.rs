//! What task answers conversations about a task's conversation (it exists, anyone reads it, it
//! closes to posts once the task is finished, its title) and the ops it sends there and to
//! harness: Register, RegisterHearing, Follow, Retell, the notice of a step (to every agent
//! involved, and to the people involved only when its status changes),
//! Covers, CloseBound, BindFor and the Switch that turns threads in its conversations on or off.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::BorshSerialize;
use conversations::{
    Access, Address, Hearing, Hooks, Label, Level, Notice, Posting, Readers, Switch, Tags,
};

use crate::state::{PARTICIPANTS, TASKS};
use crate::{Happened, Query, Reply, Stamp, TaskId, TaskRow, What};

pub const TASK: &str = "task";
const CONVERSATIONS: &str = conversations::PROGRAM;
const HARNESS: &str = harness::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub fn resource(task: TaskId) -> conversations::Resource {
    conversations::Resource::new(crate::PROGRAM, TASK, &task.to_string())
}

fn send(ctx: &ExecCtx, target: &str, op: &impl BorshSerialize) {
    ctx.emit(target, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) {
    send(
        ctx,
        CONVERSATIONS,
        &conversations::Op::Register { hooks: hooks() },
    );
    register_hearing(ctx);
}

pub(crate) fn set_threads(ctx: &ExecCtx, on: bool) -> Result<(), Error> {
    programs::by_the_vote_or_the_names_holder(ctx, "turns threads in task's conversations")?;
    let op = conversations::Op::Switch {
        switch: Switch::Threads,
        on,
    };
    send(ctx, CONVERSATIONS, &op);
    Ok(())
}

pub(crate) fn register_hearing(ctx: &ExecCtx) {
    let hearing = tags(
        &Query::Hearing {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Hearing(None),
    );
    send(
        ctx,
        CONVERSATIONS,
        &conversations::Op::RegisterHearing { hearing },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, task: TaskId, account: AccountNumber) {
    let op = conversations::Op::Follow {
        resource: resource(task),
        account,
        following: true,
    };
    send(ctx, CONVERSATIONS, &op);
}

pub(crate) fn retell(ctx: &ExecCtx, task: TaskId) {
    let op = conversations::Op::Retell {
        kind: TASK.to_owned(),
        id: task.to_string(),
    };
    send(ctx, CONVERSATIONS, &op);
}

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn told(what: &What) -> String {
    match what {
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
            Happened::Said { .. } => "new message".to_owned(),
        },
    }
}

pub(crate) fn wake(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    said_to: &[AccountNumber],
    what: &What,
    about: Option<String>,
) -> Result<(), Error> {
    if task.status.is_finished() {
        return Ok(());
    }
    tell(ctx, task, at, said_to, what, about)
}

pub(crate) fn tell(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    said_to: &[AccountNumber],
    what: &What,
    about: Option<String>,
) -> Result<(), Error> {
    let concerns = involved_but(ctx, task, at.by, said_to, what)?;
    if concerns.is_empty() {
        return Ok(());
    }
    let link = match (about, what) {
        (Some(message), _) => Some(message),
        (None, What::Happened { link, .. }) => link.clone(),
        (None, _) => None,
    };
    let op = conversations::Op::Notify {
        at: Address::of(resource(task.id)),
        message_id: format!("task-{}-step-{}", task.id, task.steps.saturating_sub(1)),
        notice: Notice {
            kind: TASK.to_owned(),
            group: format!("task-{}", task.id),
            subject: task.title.clone(),
            link,
            status: conversations::message::Status::Note,
            detail: told(what),
            concerns,
        },
        by: None,
        text: None,
    };
    send(ctx, CONVERSATIONS, &op);
    Ok(())
}

fn involved_but(
    ctx: &QueryCtx,
    task: &TaskRow,
    author: AccountNumber,
    said_to: &[AccountNumber],
    what: &What,
) -> Result<Vec<AccountNumber>, Error> {
    let people_hear_it = matches!(what, What::Status(_));
    let participants = PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&task.id))?;
    let everyone = (task.owner.into_iter())
        .chain(task.requester)
        .chain(participants.into_iter().map(|(_, account)| account));
    let mut involved = Vec::new();
    for account in everyone {
        let made_it = account == author;
        let the_post_already_tells_them = said_to.contains(&account);
        let counted = involved.contains(&account);
        let stays_asleep = made_it || the_post_already_tells_them || counted;
        if stays_asleep {
            continue;
        }
        if !people_hear_it && !is_agent(ctx, account)? {
            continue;
        }
        involved.push(account);
    }
    Ok(involved)
}

fn is_agent(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Profile { number: account };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Profile(profile) => Ok(profile.is_some_and(|profile| {
            matches!(profile.kind, identity_contract::Kind::Program { .. })
        })),
        other => Err(::program::unexpected_reply(&identity, "Profile", &other)),
    }
}

pub(crate) fn cover(
    ctx: &ExecCtx,
    task: TaskId,
    at: &conversations::Resource,
    seq: Option<u64>,
    covered: bool,
) {
    let op = harness::Op::Covers {
        resource: resource(task),
        place: harness::Place::of(Address::of(at.clone()), seq),
        covered,
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn bind_for(ctx: &ExecCtx, task: TaskId, account: AccountNumber, thread: u64) {
    let op = harness::Op::BindFor {
        account,
        thread,
        place: harness::Place::Resource {
            resource: resource(task),
            root: None,
        },
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn close_bound(ctx: &ExecCtx, task: TaskId) {
    let op = harness::Op::CloseBound {
        resource: resource(task),
    };
    send(ctx, HARNESS, &op);
}

fn task_of(kind: &str, id: &str) -> Option<TaskId> {
    let names_a_task = kind == TASK;
    if !names_a_task {
        return None;
    }
    id.parse().ok()
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    let posting = match row.status.is_finished() {
        true => Posting::Closed,
        false => Posting::Anyone,
    };
    Ok(Some(Access {
        readers: Readers::Anyone,
        group: None,
        posting,
        hears_posts: false,
        moving: false,
    }))
}

pub(crate) fn hearing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Hearing>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(Hearing {
        owner: row.owner,
        level: Level::All,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let Some(task) = task_of(kind, id) else {
        return Ok(None);
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(Label {
        title: row.title,
        path: vec![task.to_string()],
    }))
}
