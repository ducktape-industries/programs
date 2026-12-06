//! What the view reads and writes: a page of the river (every task, newest first), and of an opened
//! task's links, the links marked with a kind, its participants and its steps newest first with the
//! messages they posted, the task's own row and brief, and a reply posted in its conversation.
use std::collections::HashMap;

use view::prelude::*;

use crate::timeline::{Entry, said_seq};
use crate::{Head, PAGE, Row, Said, Word};
use ::task::{PageRequest, Status, TaskRow};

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
) -> Result<Page<String>, Error> {
    let found = host
        .query(::task::ask::Links {
            task,
            page: after(cursor),
        })
        .await?;
    Ok((found.items, found.next))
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
) -> Result<Page<Entry>, Error> {
    let found = host
        .query(::task::ask::NewestSteps {
            task,
            page: after(cursor),
        })
        .await?;
    let resource = ::task::resource(task);
    let sources: Vec<(conversations::Resource, u64)> = (found.items.iter())
        .filter_map(|step| said_seq(&step.what))
        .map(|seq| (resource.clone(), seq))
        .collect();
    let mut said = HashMap::new();
    if !sources.is_empty() {
        let limit = sources.len() as u64;
        let quoted = host
            .query(conversations::ask::Quotes {
                sources,
                page: PageRequest {
                    after: None,
                    limit: Some(limit),
                },
            })
            .await?;
        let rows = quoted.items.into_iter();
        said.extend(rows.filter_map(|((_, seq), row)| row.map(|row| (seq, row))));
    }
    let entries = (found.items.into_iter())
        .map(|step| Entry {
            said: said_seq(&step.what).and_then(|seq| said.remove(&seq)),
            step,
        })
        .collect();
    Ok((entries, found.next))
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

pub(crate) async fn post_reply(host: Host, task: u32, text: String) -> Result<(), Error> {
    let message_id = host.ask::<HostId>("message".into()).await?;
    host.ask::<Submit<::conversations::Conversations>>(conversations::Op::Post {
        at: conversations::Address::in_thread(::task::resource(task), None),
        message_id,
        blocks: conversations::parse_message(&text),
        in_timeline: false,
    })
    .await?;
    Ok(())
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
