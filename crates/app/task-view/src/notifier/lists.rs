//! Tasks' answer to `notify.lists`: the open tasks (active, waiting and to do) newest first, as many
//! as the widest ask shows and one more.
use ::task_contract::{PageRequest, Status};
use view::methods::{AnswerList, ListAsked, ListAsks, ListRow};
use view::prelude::*;

use super::{TaskTitles, log_refused};

const OPEN: [Status; 3] = [Status::Active, Status::Waiting, Status::Todo];

/// The open list asks and the open tasks.
#[derive(Default)]
pub(super) struct OpenTasks {
    asks: ListAsks,
    rows: Reread<Vec<ListRow>>,
}

impl TaskTitles {
    pub(super) fn list_asked(&mut self, asked: ListAsked, cx: &mut Context<Self>) {
        self.open.asks.heard(asked);
        self.answer_open(cx);
        self.read_open(cx);
    }

    fn read_open(&mut self, cx: &mut Context<Self>) {
        if self.open.asks.is_empty() {
            self.open.rows = Reread::default();
            return;
        }
        cx.reread_then(
            self,
            |titles| &mut titles.open.rows,
            |titles, reading| {
                let limit = u64::from(titles.open.asks.widest()) + 1;
                open_tasks(reading.host(), limit)
            },
            Self::read_open,
            |titles, cx| {
                let rows = &titles.open.rows;
                if let Some(refused) = rows.refused().or(rows.failed()).cloned() {
                    log_refused(cx, "the open tasks", &refused);
                }
                titles.answer_open(cx);
            },
        );
    }

    fn answer_open(&mut self, cx: &mut Context<Self>) {
        let OpenTasks { asks, rows } = &mut self.open;
        let answers = match (rows.ready(), rows.failed()) {
            (Some(rows), _) => asks.answers(Ok(rows.as_slice())),
            (None, Some(refused)) => asks.answers(Err(&view::design::sentence(refused))),
            (None, None) => return,
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
    }
}

async fn open_tasks(host: Host, limit: u64) -> Result<Vec<ListRow>, Error> {
    let found = OPEN.map(|status| {
        let page = PageRequest {
            after: None,
            limit: Some(limit),
        };
        host.query(::task_contract::ask::NewestInStatus { status, page })
    });
    let found = futures::future::try_join_all(found).await?.into_iter();
    let mut open: Vec<_> = found.flat_map(|found| found.items).collect();
    open.sort_by_key(|task| std::cmp::Reverse(task.id));
    open.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let row = |task: ::task_contract::TaskRow| ListRow {
        item: task.id.to_string(),
        title: ::task_contract::listed_title(task.status, task.id, &task.title),
        ..ListRow::default()
    };
    Ok(open.into_iter().map(row).collect())
}
