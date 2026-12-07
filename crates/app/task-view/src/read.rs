//! What the view reads: a page of the river (every task, newest first), and of an opened task's
//! links marked with a kind, its participants and its steps newest first, and the task's own row
//! and brief.
use view::prelude::*;

use crate::{Head, PAGE, Row, Said, Word};
use ::task::{PageRequest, Status, Step, TaskRow};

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

fn after(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(PAGE),
    }
}

fn row(task: TaskRow) -> Row {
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
    }
}

pub(crate) async fn river_page(host: Host, cursor: Option<Vec<u8>>) -> Result<Page<Row>, Error> {
    let found = host
        .query(::task::ask::River {
            page: after(cursor),
        })
        .await?;
    Ok((found.items.into_iter().map(row).collect(), found.next))
}

pub(crate) async fn kinds_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<(String, String)>, Error> {
    let found = host
        .query(::task::ask::LinkKinds {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn people_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<u64>, Error> {
    let found = host
        .query(::task::ask::Participants {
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
        .query(::task::ask::NewestSteps {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
}

pub(crate) async fn read_head(host: Host, opened: Option<u32>) -> Result<Option<Head>, Error> {
    let Some(task) = opened else {
        return Ok(None);
    };
    let row = host.query(::task::ask::Task { task }).await?;
    Ok(row.map(|row| Head {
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
    }))
}

pub(crate) async fn read_brief(host: Host, opened: Option<u32>) -> Result<Option<Said>, Error> {
    let Some(task) = opened else {
        return Ok(None);
    };
    let brief = host.query(::task::ask::Brief { task }).await?;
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
