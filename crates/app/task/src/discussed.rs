//! What task answers conversations about a task's conversation, and what it sends there and to
//! harness: its hooks, Follow, Retell, a notice per step that is no post (after Give for an owner
//! told), the Delete of notices once sent for posts, Covers, TakeBack, CloseBound, BindFor, the Switch.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, unexpected_reply};
pub(crate) use task_contract::{TASK, resource};

use borsh::BorshSerialize;
use conversations_contract::{
    Access, Address, Hearing, Hooks, Label, Level, Notice, Posting, Readers, Switch, Tags,
};

use crate::state::{PARTICIPANTS, STEPS, TASKS};

use crate::{Happened, PageRequest, PageRows, Query, Reply, Stamp, TaskId, TaskRow, What};

const CONVERSATIONS: &str = conversations_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;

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
        may_post: Some(tags(
            &Query::MayPost {
                kind: kind.clone(),
                id: id.clone(),
                sender: Principal::Account(0),
            },
            &Reply::MayPost(false),
        )),
        told: None,
        link: Some(tags(&Query::Link { tail: vec![] }, &Reply::Link(None))),
        hand: None,
        label: Some(tags(&Query::Label { kind, id }, &Reply::Label(None))),
    }
}

pub(crate) fn link(tail: &[String]) -> Option<conversations_contract::Linked> {
    let (task, seq) = match tail {
        [task] => (task, None),
        [task, seq] => (task, Some(seq.parse().ok()?)),
        _ => return None,
    };
    let task: TaskId = task.parse().ok()?;
    Some(conversations_contract::Linked {
        kind: TASK.to_owned(),
        id: task.to_string(),
        seq,
    })
}

fn send(ctx: &ExecCtx, target: &str, op: &impl BorshSerialize) {
    ctx.emit(target, op, ::program::Reply::None);
}

pub(crate) fn register(ctx: &ExecCtx) {
    register_answers(ctx);
    switch_threads(ctx, false);
}

pub(crate) fn register_answers(ctx: &ExecCtx) {
    register_hooks(ctx);
    register_hearing(ctx);
    register_linking(ctx);
}

fn register_hooks(ctx: &ExecCtx) {
    send(
        ctx,
        CONVERSATIONS,
        &conversations_contract::Op::Register { hooks: hooks() },
    );
}

pub(crate) fn set_threads(ctx: &ExecCtx, on: bool) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(
        ctx,
        "turns threads in task's conversations",
    )?;
    switch_threads(ctx, on);
    Ok(())
}

fn switch_threads(ctx: &ExecCtx, on: bool) {
    let op = conversations_contract::Op::Switch {
        switch: Switch::Threads,
        on,
    };
    send(ctx, CONVERSATIONS, &op);
}

fn register_hearing(ctx: &ExecCtx) {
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
        &conversations_contract::Op::RegisterHearing { hearing },
    );
}

fn register_linking(ctx: &ExecCtx) {
    let asked = Query::Linking {
        at: Address::of(resource(0)),
        between: Vec::new(),
        page: PageRequest::default(),
    };
    let nothing = PageRows {
        items: Vec::new(),
        next: None,
    };
    let linking = tags(&asked, &Reply::Linking(nothing));
    send(
        ctx,
        CONVERSATIONS,
        &conversations_contract::Op::RegisterLinking { linking },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, task: TaskId, account: AccountNumber) {
    let op = conversations_contract::Op::Follow {
        resource: resource(task),
        account,
        following: true,
    };
    send(ctx, CONVERSATIONS, &op);
}

pub(crate) fn retell(ctx: &ExecCtx, task: TaskId) {
    let op = conversations_contract::Op::Retell {
        kind: TASK.to_owned(),
        id: task.to_string(),
    };
    send(ctx, CONVERSATIONS, &op);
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
    let owner_told = task.owner.filter(|owner| concerns.contains(owner));
    if let Some(owner) = owner_told.filter(|_| !task.status.is_finished()) {
        give(ctx, task.id, owner, at.by);
    }
    post_notice(ctx, task, what, detail, concerns);
    Ok(())
}

pub(crate) fn notify(
    ctx: &ExecCtx,
    task: &TaskRow,
    at: Stamp,
    what: &What,
    owner_told: bool,
) -> Result<(), Error> {
    let Some(detail) = told(what) else {
        return Ok(());
    };
    let mut concerns = agents_involved_but(ctx, task, at.by, None)?;
    if owner_told {
        concerns.retain(|account| Some(*account) != task.owner);
    }
    if concerns.is_empty() {
        return Ok(());
    }
    post_notice(ctx, task, what, detail, concerns);
    Ok(())
}

fn post_notice(
    ctx: &ExecCtx,
    task: &TaskRow,
    what: &What,
    detail: String,
    concerns: Vec<AccountNumber>,
) {
    let link = match what {
        What::Happened { link, .. } => link.clone(),
        _ => None,
    };
    let op = conversations_contract::Op::Notify {
        at: Address::of(resource(task.id)),
        message_id: notice_id(task.id, task.steps.saturating_sub(1)),
        notice: Notice {
            kind: TASK.to_owned(),
            group: format!("task-{}", task.id),
            subject: task.title.clone(),
            link,
            status: conversations_contract::message::Status::Note,
            detail,
            concerns,
        },
        by: None,
        text: None,
    };
    send(ctx, CONVERSATIONS, &op);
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
    if accounts.is_empty() {
        return Ok(accounts);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Faces { accounts };
    let faces = match ctx.query::<_, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Faces(faces) => faces,
        other => return Err(unexpected_reply(&identity, "Faces", &other)),
    };
    let agents = (faces.into_iter().flatten())
        .filter_map(|face| face.read())
        .filter(|face| matches!(face.kind, identity_contract::Kind::Program { .. }));
    Ok(agents.map(|face| face.number).collect())
}

pub(crate) fn is_agent(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    Ok(!agents_among(ctx, vec![account])?.is_empty())
}

/// Posts `lines` as `account` in a task's conversation, once for a question asked at height `asked`.
pub(crate) fn answer(
    ctx: &ExecCtx,
    task: TaskId,
    account: AccountNumber,
    asked: u64,
    lines: Vec<String>,
) {
    let op = conversations_contract::Op::Relay {
        resource: resource(task),
        author: Principal::Account(account),
        write: conversations_contract::Carried::Post {
            thread: None,
            message_id: format!("task-{task}-answer-{account}-{asked}"),
            blocks: lines
                .into_iter()
                .map(conversations_contract::Block::paragraph)
                .collect(),
        },
    };
    send(ctx, CONVERSATIONS, &op);
}

fn notice_id(task: TaskId, step: u32) -> String {
    format!("task-{task}-step-{step}")
}

fn standing_notice_of(ctx: &QueryCtx, task: TaskId, step: u32) -> Result<Option<u64>, Error> {
    let asked = conversations_contract::Query::MessageById {
        message_id: notice_id(task, step),
    };
    let row = match ctx.query::<_, conversations_contract::Reply>(CONVERSATIONS, &asked)? {
        conversations_contract::Reply::Message(row) => row,
        other => return Err(unexpected_reply(CONVERSATIONS, "MessageById", &other)),
    };
    let its_conversation = resource(task).key();
    let standing = row.filter(|row| {
        let is_a_notice_of_task = row.notice().is_some_and(|notice| notice.kind == TASK);
        is_a_notice_of_task && row.root_key == its_conversation
    });
    Ok(standing.map(|row| row.seq))
}

pub(crate) fn withdraw_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = STEPS.range(ctx, page)?;
    for ((task, step), row) in walked.items {
        let sends_a_notice = told(&row.what).is_some();
        if sends_a_notice {
            continue;
        }
        if let Some(seq) = standing_notice_of(ctx, task, step)? {
            let delete = conversations_contract::Op::Delete {
                resource: resource(task),
                seq,
            };
            send(ctx, CONVERSATIONS, &delete);
        }
    }
    Ok(walked.next)
}

pub(crate) fn cover(ctx: &ExecCtx, task: TaskId, at: Address, covered: bool) {
    let thread = at.thread();
    let op = harness_contract::Op::Covers {
        resource: resource(task),
        place: harness_contract::Place::of(at, thread),
        covered,
    };
    send(ctx, HARNESS, &op);
}

fn give(ctx: &ExecCtx, task: TaskId, agent: AccountNumber, by: AccountNumber) {
    let op = harness_contract::Op::Give {
        resource: resource(task),
        agent,
        by,
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn take_back(ctx: &ExecCtx, task: TaskId, agent: AccountNumber, by: AccountNumber) {
    let op = harness_contract::Op::TakeBack {
        resource: resource(task),
        agent,
        by,
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn bind_for(ctx: &ExecCtx, task: TaskId, account: AccountNumber, thread: u64) {
    let op = harness_contract::Op::BindFor {
        account,
        thread,
        place: harness_contract::Place::Resource {
            resource: resource(task),
            root: None,
        },
    };
    send(ctx, HARNESS, &op);
}

pub(crate) fn close_bound(ctx: &ExecCtx, task: TaskId) {
    let op = harness_contract::Op::CloseBound {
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
    if !crate::kept::asked_by_its_conversation(ctx, task)? {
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
    if !crate::kept::asked_by_its_conversation(ctx, task)? {
        return Ok(None);
    }
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(Hearing {
        owner: row.owner,
        level: Level::All,
    }))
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
    if !crate::kept::asked_by_its_conversation(ctx, task)? {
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
