//! Tasks' notifier: the sidebar's `notify.titles`, each task asked titled as its tab names it, read
//! once when asked and again when a block of task writes that task's row, `notify.lists`, and
//! `notify.items_of`, the task each asked address belongs to.
use std::collections::{BTreeMap, BTreeSet};

use ::task_contract::tables::{COUNTS, TASKS};
use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerTitles, Change, ItemsOfAnswer, TitleAsked, TitleAsks, WatchItemsOfAsks,
    WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::words::{item_of, route_of, tab_title};

mod lists;
#[cfg(test)]
mod tests;

/// The open title asks, the title last read of each asked item, the items owed a read, and whether a read is out.
#[derive(Default)]
pub struct TaskTitles {
    asks: TitleAsks,
    titles: BTreeMap<String, String>,
    owed: BTreeSet<String>,
    reading: bool,
    open: lists::OpenTasks,
}

impl Notifier for TaskTitles {
    const NAME: &'static str = "Tasks";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<WatchTitleAsks>((), |titles, asked, cx| match asked {
            Ok(asked) => titles.asked(asked, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the title asks", &refused),
        })
        .detach();
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the item asks", &refused),
        })
        .detach();
        cx.follow::<WatchListAsks>((), |titles, asked, cx| match asked {
            Ok(asked) => titles.list_asked(asked, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the list asks", &refused),
        })
        .detach();
        cx.follow_reads::<::task_contract::Contract>(&[&TASKS, &COUNTS], |titles, change, cx| {
            match change {
                Ok(change) => titles.task_moved(change, cx),
                Err(refused) => log_refused(cx, "task's changes", &refused),
            }
        })
        .detach();
        Self::default()
    }
}

impl TaskTitles {
    fn asked(&mut self, asked: TitleAsked, cx: &mut Context<Self>) {
        let opened = match &asked {
            TitleAsked::Open { items, .. } => items.clone(),
            TitleAsked::Closed { .. } => Vec::new(),
        };
        self.asks.heard(asked);
        let asked_now = self.asks.items();
        self.titles.retain(|item, _| asked_now.contains(item));
        self.owed.retain(|item| asked_now.contains(item));
        for item in opened {
            let unread = !self.titles.contains_key(&item);
            if unread {
                self.owed.insert(item);
            }
        }
        self.answer(cx);
        self.read(cx);
    }

    fn task_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let open_moved = (change.as_ref()).is_none_or(|change| self.open.moved(change));
        let asked_now = self.asks.items();
        let moved: Vec<String> = match change {
            None => asked_now.into_iter().collect(),
            Some(change) => {
                let rows = change.keys.iter();
                let tasks: BTreeSet<u32> =
                    (rows.filter_map(|key| TASKS.key_of(key).ok())).collect();
                let named =
                    |item: &String| route_of(item).is_some_and(|task| tasks.contains(&task));
                asked_now.into_iter().filter(named).collect()
            }
        };
        self.owed.extend(moved);
        self.read(cx);
        if open_moved {
            self.read_open(cx);
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let idle = !self.reading;
        let has_work = !self.owed.is_empty();
        let starts = idle && has_work;
        if !starts {
            return;
        }
        self.reading = true;
        let items = std::mem::take(&mut self.owed);
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let read = titles_of(&host, items).await;
            let _ = this.update(cx, |titles, cx| titles.read_landed(read, cx));
        })
        .detach();
    }

    fn read_landed(&mut self, read: Result<Read, Refused>, cx: &mut Context<Self>) {
        self.reading = false;
        match read {
            Ok(read) => {
                let asked_now = self.asks.items();
                for (item, title) in read.titled {
                    if asked_now.contains(&item) {
                        self.titles.insert(item, title);
                    }
                }
                for item in read.untitled {
                    self.titles.remove(&item);
                }
                self.answer(cx);
            }
            Err(refused) => {
                self.owed.extend(refused.items);
                log_refused(cx, "the tasks asked", &refused.error);
                return;
            }
        }
        self.read(cx);
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let Self { asks, titles, .. } = self;
        let answers = asks.answers(&|item| titles.get(item).cloned());
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }
}

/// What one read found: the title of each item naming a task task holds, and the items naming none.
struct Read {
    titled: Vec<(String, String)>,
    untitled: Vec<String>,
}

/// A read task refused, with the items it was to read, owed again.
struct Refused {
    items: BTreeSet<String>,
    error: Error,
}

async fn titles_of(host: &Host, items: BTreeSet<String>) -> Result<Read, Refused> {
    let mut read = Read {
        titled: Vec::new(),
        untitled: Vec::new(),
    };
    for item in &items {
        let Some(task) = route_of(item) else {
            read.untitled.push(item.clone());
            continue;
        };
        let row = match host.query(::task_contract::ask::Task { task }).await {
            Ok(row) => row,
            Err(error) => return Err(Refused { items, error }),
        };
        match row {
            Some(row) => {
                let title = tab_title(row.status.into(), row.id, &row.title);
                read.titled.push((item.clone(), title));
            }
            None => read.untitled.push(item.clone()),
        }
    }
    Ok(read)
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refused}", TaskTitles::NAME));
}
