//! What the view reads from task: a page of one status's tasks, of a task's links or of its steps
//! newest first, and the opened task's own row.
use view::prelude::*;

use crate::{Head, Line, PAGE, Said, Word};
use ::task::{PageRequest, Status, Step, TaskRow, What};

pub(crate) const OPEN: [Word; 3] = [Word::Active, Word::Waiting, Word::Todo];
pub(crate) const FINISHED: [Word; 2] = [Word::Done, Word::Cancelled];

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

pub(crate) async fn shelf_page(
    host: Host,
    word: Word,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Line>, Error> {
    let found = host
        .query(::task::ask::Tasks {
            status: word.into(),
            page: after(cursor),
        })
        .await?;
    let line = |row: TaskRow| Line {
        id: row.id,
        title: row.title,
        now: row.now,
    };
    Ok((found.items.into_iter().map(line).collect(), found.next))
}

pub(crate) async fn links_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<String>, Error> {
    let found = host
        .query(::task::ask::Links {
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
) -> Result<Page<Said>, Error> {
    let found = host
        .query(::task::ask::NewestSteps {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items.iter().map(said).collect(), found.next))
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
            height: row.created.height,
            sets_now: false,
        },
    }))
}

fn said(step: &Step) -> Said {
    Said {
        what: step_words(&step.what),
        by: step.at.by,
        height: step.at.height,
        sets_now: matches!(step.what, What::Now(_)),
    }
}

pub(crate) fn status_word(word: Word) -> &'static str {
    match word {
        Word::Active => "active",
        Word::Waiting => "waiting",
        Word::Todo => "todo",
        Word::Done => "done",
        Word::Cancelled => "cancelled",
    }
}

fn step_words(what: &What) -> String {
    match what {
        What::Opened(title) => format!("Opened: {title}"),
        What::Now(now) => now.clone(),
        What::Status(status) => format!("Status {}", status_word((*status).into())),
        What::Owner(Some(owner)) => format!("Owner account {owner}"),
        What::Owner(None) => "No owner".to_owned(),
        What::Title(title) => format!("Renamed: {title}"),
        What::Linked(link) => format!("Linked {link}"),
        What::Unlinked(link) => format!("Unlinked {link}"),
        What::Note(note) => note.clone(),
    }
}
