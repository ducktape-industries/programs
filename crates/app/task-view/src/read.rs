//! What the view reads: a page of one status's tasks newest first or of those waiting on an account,
//! each waiting one with its wait, how many tasks each status holds, and of an opened task its links
//! with their kinds, its participants, its steps newest first, its own row and its brief.
use std::collections::{BTreeSet, HashMap};

use view::prelude::*;

use crate::{Head, PAGE, Row, Said, Wait, Word};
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

fn row(task: TaskRow, wait: Option<Wait>) -> Row {
    Row {
        id: task.id,
        title: task.title,
        status: task.status.into(),
        owner: task.owner,
        now: task.now,
        opened: task.created.time,
        finished: task.finished.map(|stamp| stamp.time),
        updated: task.updated.time,
        updated_by: task.updated.by,
        wait,
    }
}

async fn waits(host: &Host, tasks: &[TaskRow]) -> Result<HashMap<u32, Wait>, Error> {
    let waiting: Vec<u32> = (tasks.iter())
        .filter(|task| task.status == Status::Waiting)
        .map(|task| task.id)
        .collect();
    if waiting.is_empty() {
        return Ok(HashMap::new());
    }
    let every = host.query_all(|cursor| ::task_contract::ask::Waits {
        tasks: waiting.clone(),
        page: after(cursor),
    });
    let held = every.await?.into_iter();
    Ok(held.map(|(task, wait)| (task, wait.into())).collect())
}

async fn rows(host: &Host, tasks: Vec<TaskRow>) -> Result<Vec<Row>, Error> {
    let mut waits = waits(host, &tasks).await?;
    let waited = |task: TaskRow| {
        let wait = waits.remove(&task.id);
        row(task, wait)
    };
    Ok(tasks.into_iter().map(waited).collect())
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
    Ok((rows(&host, found.items).await?, found.next))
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
    Ok((rows(&host, found.items).await?, found.next))
}

pub(crate) async fn numbered(host: Host, tasks: Vec<u32>) -> Result<Vec<Row>, Error> {
    let every = host.query_all(|cursor| ::task_contract::ask::Numbered {
        tasks: tasks.clone(),
        page: after(cursor),
    });
    let found = every.await?;
    rows(&host, found).await
}

/// What a block of task wrote of what the view holds: tasks' rows and waits, the counts, briefs and steps by
/// task, and links and participants each by task.
#[derive(Default)]
pub(crate) struct Written {
    pub(crate) tasks: BTreeSet<u32>,
    pub(crate) counts: bool,
    pub(crate) briefs: BTreeSet<u32>,
    pub(crate) links: BTreeSet<(u32, String)>,
    pub(crate) steps: BTreeSet<u32>,
    pub(crate) people: BTreeSet<(u32, u64)>,
}

impl Written {
    pub(crate) fn of(keys: &[Vec<u8>]) -> Written {
        use ::task_contract::tables::{
            BRIEFS, COUNTS, LINK_KINDS, LINKS, PARTICIPANTS, STEPS, TASKS, WAITS,
        };
        let mut written = Written::default();
        for key in keys {
            written.counts |= COUNTS.owns(key);
            written.tasks.extend(TASKS.key_of(key).ok());
            written.tasks.extend(WAITS.key_of(key).ok());
            written.briefs.extend(BRIEFS.key_of(key).ok());
            written.links.extend(LINKS.key_of(key).ok());
            written.links.extend(LINK_KINDS.key_of(key).ok());
            written
                .steps
                .extend(STEPS.key_of(key).ok().map(|(task, _)| task));
            written.people.extend(PARTICIPANTS.key_of(key).ok());
        }
        written
    }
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

pub(crate) async fn links_of(
    host: Host,
    task: u32,
    links: Vec<String>,
) -> Result<Vec<(String, Option<String>)>, Error> {
    host.query_all(|cursor| ::task_contract::ask::KindedLinksOf {
        task,
        links: links.clone(),
        page: after(cursor),
    })
    .await
}

pub(crate) async fn linked_conversations(host: Host, task: u32) -> Result<Vec<u64>, Error> {
    let links = host
        .query_all(|cursor| ::task_contract::ask::KindedLinks {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((links.into_iter())
        .filter_map(|(link, _)| conversation_linked(&link))
        .collect())
}

fn conversation_linked(link: &str) -> Option<u64> {
    let link = ducklink::Link::parse(link).ok()?;
    (link.program == harness_contract::PROGRAM).then_some(())?;
    harness_contract::conversation_of(&link.tail).map(|(_, conversation)| conversation)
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

pub(crate) async fn steps_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Step>, Error> {
    let found = host
        .query(::task_contract::ask::NewestSteps {
            task,
            page: after(cursor),
        })
        .await?;
    let steps = crate::event::known(&host, found.items).await;
    Ok((steps, found.next))
}

pub(crate) async fn read_head(host: Host, opened: Option<u32>) -> Result<Option<Head>, Error> {
    let Some(task) = opened else {
        return Ok(None);
    };
    let Some(row) = host.query(::task_contract::ask::Task { task }).await? else {
        return Ok(None);
    };
    let wait = waits(&host, std::slice::from_ref(&row)).await?;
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
        wait: wait.into_values().next(),
    }))
}

pub(crate) async fn read_brief(host: Host, opened: Option<u32>) -> Result<Option<Said>, Error> {
    let Some(task) = opened else {
        return Ok(None);
    };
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
