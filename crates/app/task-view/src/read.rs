//! What the view reads: a page of one status's tasks, each with who takes part, or of those waiting
//! on an account, a waiting one with its wait; how many tasks each status holds; and of an opened
//! task its links and their kinds, participants, sessions, steps newest first, row, stages and brief.
use std::collections::HashMap;

use conversations_contract::frame::RowsAsk;
use harness_contract::BoundConversation;
use view::prelude::*;
use view::renamed::Names;

use crate::words::on_this_chain;
use crate::{Head, PAGE, Row, Said, StageRow, Wait, Word};
use ::task_contract::{PageRequest, Status, Step, TaskRow};

type Page<T> = (Vec<T>, Option<Vec<u8>>);

impl From<Status> for Word {
    fn from(status: Status) -> Word {
        match status {
            Status::Active => Word::Active,
            Status::Waiting => Word::Waiting,
            Status::Todo => Word::Todo,
            Status::Done => Word::Done,
            Status::Cancelled => Word::Cancelled,
        }
    }
}

impl From<Word> for Status {
    fn from(word: Word) -> Status {
        match word {
            Word::Active => Status::Active,
            Word::Waiting => Status::Waiting,
            Word::Todo => Status::Todo,
            Word::Done => Status::Done,
            Word::Cancelled => Status::Cancelled,
        }
    }
}

fn after(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(PAGE),
    }
}

impl From<::task_contract::Wait> for Wait {
    fn from(wait: ::task_contract::Wait) -> Wait {
        Wait {
            link: wait.link,
            awaited: wait.awaited,
            since: wait.at.time,
            unwoken: wait.state == ::task_contract::WaitState::Unwoken,
        }
    }
}

fn row(task: TaskRow, wait: Option<Wait>, people: Vec<u64>) -> Row {
    Row {
        id: task.id,
        title: task.title,
        status: task.status.into(),
        owner: task.owner,
        now: task.now,
        opened: task.created.time,
        finished: task.finished.map(|stamp| stamp.time),
        updated: task.updated.time,
        people,
        wait,
    }
}

async fn every_wait(host: &Host, tasks: &[TaskRow]) -> Result<Vec<(u32, Wait)>, Error> {
    let waiting: Vec<u32> = (tasks.iter())
        .filter(|task| task.status == Status::Waiting)
        .map(|task| task.id)
        .collect();
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let every = host.query_all(|cursor| ::task_contract::ask::Waits {
        tasks: waiting.clone(),
        page: after(cursor),
    });
    let read = every.await?.into_iter();
    Ok(read.map(|(task, wait)| (task, wait.into())).collect())
}

async fn waits(
    host: &Host,
    tasks: &[TaskRow],
    reader: Option<u64>,
) -> Result<HashMap<u32, Wait>, Error> {
    let mut shown: HashMap<u32, Wait> = HashMap::new();
    for (task, wait) in every_wait(host, tasks).await? {
        let theirs = reader.is_some() && wait.awaited == reader;
        if theirs || !shown.contains_key(&task) {
            shown.insert(task, wait);
        }
    }
    Ok(shown)
}

async fn people(host: &Host, tasks: &[TaskRow]) -> Result<HashMap<u32, Vec<u64>>, Error> {
    let listed: Vec<u32> = tasks.iter().map(|task| task.id).collect();
    if listed.is_empty() {
        return Ok(HashMap::new());
    }
    let every = host.query_all(|cursor| ::task_contract::ask::ParticipantsOf {
        tasks: listed.clone(),
        each: crate::faces::READ,
        page: after(cursor),
    });
    Ok(every.await?.into_iter().collect())
}

fn rows(
    tasks: Vec<TaskRow>,
    mut waits: HashMap<u32, Wait>,
    mut people: HashMap<u32, Vec<u64>>,
) -> Vec<Row> {
    let whole = |task: TaskRow| {
        let wait = waits.remove(&task.id);
        let people = people.remove(&task.id).unwrap_or_default();
        row(task, wait, people)
    };
    tasks.into_iter().map(whole).collect()
}

pub(crate) async fn yours_page(
    host: Host,
    account: u64,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Row>, Error> {
    let found = host
        .query(::task_contract::ask::AwaitedBy {
            account,
            page: after(cursor),
        })
        .await?;
    let waits = waits(&host, &found.items, Some(account)).await?;
    Ok((rows(found.items, waits, HashMap::new()), found.next))
}

pub(crate) async fn status_page(
    host: Host,
    word: Word,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Row>, Error> {
    let found = host
        .query(::task_contract::ask::NewestInStatus {
            status: word.into(),
            page: after(cursor),
        })
        .await?;
    let (waits, people) = futures::join!(
        waits(&host, &found.items, None),
        people(&host, &found.items)
    );
    Ok((rows(found.items, waits?, people?), found.next))
}

pub(crate) async fn read_counts(host: Host) -> Result<Vec<(Word, u64)>, Error> {
    let counts = host.query(::task_contract::ask::Counts).await?;
    Ok(counts
        .into_iter()
        .map(|(status, count)| (status.into(), count))
        .collect())
}

pub(crate) async fn links_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<(String, Option<String>)>, Error> {
    let found = host
        .query(::task_contract::ask::KindedLinks {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn here_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<BoundConversation>, Error> {
    let here = conversations_contract::Address::in_thread(::task_contract::resource(task), None);
    let found = host
        .query(harness_contract::ask::BoundHere {
            at: here,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn linked_page(
    host: Host,
    chain: String,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<BoundConversation>, Error> {
    let conversations = linked_conversations(&host, &chain, task).await?;
    if conversations.is_empty() {
        return Ok((Vec::new(), None));
    }
    let found = host
        .query(harness_contract::ask::StandingOf {
            conversations,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

async fn linked_conversations(host: &Host, chain: &str, task: u32) -> Result<Vec<u64>, Error> {
    let mut limit = PAGE;
    let links = host.query_all(move |after| {
        let page = PageRequest {
            after,
            limit: Some(limit),
        };
        limit *= 2;
        ::task_contract::ask::KindedLinks { task, page }
    });
    let links = links.await?;
    let mut names = Names::default();
    let mut linked = Vec::new();
    for (link, _) in links {
        let Some((program, conversation)) = conversation_linked(&link, chain) else {
            continue;
        };
        let names_harness = names.same(host, &program, harness_contract::PROGRAM);
        if names_harness.await? {
            linked.push(conversation);
        }
    }
    Ok(linked)
}

fn conversation_linked(link: &str, chain: &str) -> Option<(String, u64)> {
    let link = on_this_chain(link, chain)?;
    let (_, conversation) = harness_contract::conversation_of(&link.tail)?;
    Some((link.program, conversation))
}

pub(crate) async fn people_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<u64>, Error> {
    let found = host
        .query(::task_contract::ask::Participants {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn steps_down(
    host: &Host,
    names: &mut Names,
    task: u32,
    ask: RowsAsk,
) -> Result<Page<Step>, Error> {
    let mut steps: Vec<Step> = Vec::new();
    let mut after = ask.after;
    loop {
        let page = PageRequest {
            after,
            limit: Some(ask.limit.max(steps.len() as u64)),
        };
        let found = host
            .query(::task_contract::ask::NewestSteps { task, page })
            .await?;
        steps.extend(found.items);
        after = found.next;
        let is_down = match (ask.since, steps.last()) {
            (Some(since), Some(oldest)) => oldest.at.time < since,
            _ => true,
        };
        let ends_here = is_down || after.is_none();
        if ends_here {
            return Ok((crate::event::known(host, names, steps).await, after));
        }
    }
}

pub(crate) async fn read_head(host: Host, task: u32) -> Result<Option<Head>, Error> {
    let Some(row) = host.query(::task_contract::ask::Task { task }).await? else {
        return Ok(None);
    };
    let waits = every_wait(&host, std::slice::from_ref(&row)).await?;
    let way = host.query(::task_contract::ask::Stages { task }).await?;
    let way = way.and_then(|way| way.read()).unwrap_or_default();
    Ok(Some(Head {
        id: row.id,
        title: row.title,
        status: row.status.into(),
        owner: row.owner,
        requester: row.requester,
        now: row.now,
        steps: row.steps,
        opened: Said {
            what: String::new(),
            by: row.created.by,
            time: row.created.time,
        },
        updated: row.updated.time,
        waits: waits.into_iter().map(|(_, wait)| wait).collect(),
        stage: way.at,
        share: way.share(),
        stages: way.all.into_iter().map(StageRow::from).collect(),
    }))
}

impl From<::task_contract::StageMark> for StageRow {
    fn from(stage: ::task_contract::StageMark) -> StageRow {
        StageRow {
            name: stage.name,
            icon: stage.icon,
            color: (stage.color)
                .map(|[red, green, blue]| u32::from_be_bytes([0, red, green, blue])),
        }
    }
}

pub(crate) async fn read_brief(host: Host, task: u32) -> Result<Option<Said>, Error> {
    let brief = host.query(::task_contract::ask::Brief { task }).await?;
    Ok(brief.map(|brief| Said {
        what: brief.text,
        by: brief.at.by,
        time: brief.at.time,
    }))
}

pub(crate) fn status_word(word: Word) -> &'static str {
    match word {
        Word::Active => "Active",
        Word::Waiting => "Waiting",
        Word::Todo => "Todo",
        Word::Done => "Done",
        Word::Cancelled => "Cancelled",
    }
}
