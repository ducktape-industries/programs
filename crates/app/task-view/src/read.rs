//! What the view reads from task: a page of the river (every task, newest first), and of an opened
//! task's links with who linked each, its participants and its steps newest first, and the opened
//! task's own row and brief.
use view::prelude::*;

use crate::{Card, Head, PAGE, Row, Said, Word};
use ::task::{Happened, PageRequest, Status, Step, TaskRow, What};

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

pub(crate) async fn links_page(
    host: Host,
    task: u32,
    cursor: Option<Vec<u8>>,
) -> Result<Page<Card>, Error> {
    let found = host
        .query(::task::ask::LinkStamps {
            task,
            page: after(cursor),
        })
        .await?;
    let card = |(link, linked): (String, Option<::task::Stamp>)| Card {
        link,
        linked: linked.map(|stamp| (stamp.by, stamp.time)),
    };
    Ok((found.items.into_iter().map(card).collect(), found.next))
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
            link: None,
            by: row.created.by,
            time: row.created.time,
            sets_now: false,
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
        link: None,
        by: brief.at.by,
        time: brief.at.time,
        sets_now: false,
    }))
}

fn said(step: &Step) -> Said {
    Said {
        what: step_words(&step.what),
        link: step_link(&step.what),
        by: step.at.by,
        time: step.at.time,
        sets_now: matches!(step.what, What::Now(_)),
    }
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

fn short(commit: &str) -> &str {
    commit.get(..12).unwrap_or(commit)
}

fn happened_words(happened: &Happened) -> String {
    match happened {
        Happened::Opened { head } => format!("opened at {}", short(head)),
        Happened::Pushed { head } => format!("pushed {}", short(head)),
        Happened::Reviewed { verdict } => format!("reviewed: {verdict}"),
        Happened::Merged { commit } => format!("merged as {}", short(commit)),
        Happened::Closed => "closed".to_owned(),
        Happened::Checked { context, state, .. } => format!("{context}: {state}"),
        Happened::Said { seq, .. } => format!("message {seq}"),
    }
}

fn step_link(what: &What) -> Option<String> {
    match what {
        What::Linked(link) | What::Unlinked(link) => Some(link.clone()),
        What::Happened { link, .. } => link.clone(),
        _ => None,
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
        What::Linked(_) => "linked".to_owned(),
        What::Unlinked(_) => "unlinked".to_owned(),
        What::Note(note) => note.clone(),
        What::Brief(_) => "Brief changed".to_owned(),
        What::Happened {
            link: Some(_),
            happened,
        } => happened_words(happened),
        What::Happened {
            link: None,
            happened,
        } => format!("This task: {}", happened_words(happened)),
    }
}
