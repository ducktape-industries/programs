//! Tasks' answer to `notify.lists`: the open tasks (active, waiting and to do) newest first, as many
//! as the widest ask shows and one more, read again when a block of task moves a task between
//! statuses or writes a listed task's row.
use std::collections::BTreeSet;

use ::task_contract::tables::{COUNTS, TASKS};
use ::task_contract::{PageRequest, Status};
use view::methods::{AnswerList, Change, ListAsked, ListAsks, ListRow};
use view::prelude::*;

use super::{TaskTitles, log_refused};
use crate::words::{route_of, tab_title};

const OPEN: [Status; 3] = [Status::Active, Status::Waiting, Status::Todo];

/// The open list asks, the open tasks last read or why they could not be, and the read in flight.
#[derive(Default)]
pub(super) struct OpenTasks {
    asks: ListAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    listed: BTreeSet<u32>,
    reading: bool,
    again: bool,
}

impl OpenTasks {
    pub(super) fn moved(&self, change: &Change) -> bool {
        (change.keys.iter()).any(|key| {
            let counted = COUNTS.key_of(key).is_ok();
            let listed = (TASKS.key_of(key)).is_ok_and(|task| self.listed.contains(&task));
            counted | listed
        })
    }
}

impl TaskTitles {
    pub(super) fn list_asked(&mut self, asked: ListAsked, cx: &mut Context<Self>) {
        self.open.asks.heard(asked);
        self.read_open(cx);
    }

    pub(super) fn read_open(&mut self, cx: &mut Context<Self>) {
        let open = &mut self.open;
        if open.asks.is_empty() {
            return;
        }
        if open.reading {
            open.again = true;
            return;
        }
        open.reading = true;
        let limit = u64::from(open.asks.widest()) + 1;
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let read = open_tasks(&host, limit).await;
            let _ = this.update(cx, |titles, cx| titles.open_landed(read, cx));
        })
        .detach();
    }

    fn open_landed(&mut self, read: Result<Vec<ListRow>, Error>, cx: &mut Context<Self>) {
        self.open.reading = false;
        match read {
            Ok(rows) => {
                let listed = (rows.iter()).filter_map(|row| route_of(&row.item));
                self.open.listed = listed.collect();
                self.open.rows = Some(Ok(rows));
            }
            Err(refused) => {
                log_refused(cx, "the open tasks", &refused);
                let nothing_held = !matches!(self.open.rows, Some(Ok(_)));
                if nothing_held {
                    self.open.rows = Some(Err(refused.to_string()));
                }
            }
        }
        self.answer_open(cx);
        if std::mem::take(&mut self.open.again) {
            self.read_open(cx);
        }
    }

    fn answer_open(&mut self, cx: &mut Context<Self>) {
        let OpenTasks { asks, rows, .. } = &mut self.open;
        let answers = match rows {
            Some(Ok(rows)) => asks.answers(Ok(rows.as_slice())),
            Some(Err(why)) => asks.answers(Err(why.as_str())),
            None => return,
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
    }
}

async fn open_tasks(host: &Host, limit: u64) -> Result<Vec<ListRow>, Error> {
    let mut open = Vec::new();
    for status in OPEN {
        let page = PageRequest {
            after: None,
            limit: Some(limit),
        };
        let found = host
            .query(::task_contract::ask::NewestInStatus { status, page })
            .await?;
        open.extend(found.items);
    }
    open.sort_by_key(|task| std::cmp::Reverse(task.id));
    open.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let row = |task: ::task_contract::TaskRow| ListRow {
        item: task.id.to_string(),
        title: tab_title(task.status.into(), task.id, &task.title),
    };
    Ok(open.into_iter().map(row).collect())
}
