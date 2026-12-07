//! Tasks' notifier: the sidebar's `notify.titles`, each task asked titled as its tab names it, and
//! told again whenever task's blocks move it.
use std::collections::{BTreeMap, BTreeSet};

use view::Notifier;
use view::methods::{AnswerTitles, TitleAsks, WatchTitleAsks, refusal};
use view::prelude::*;

use crate::words::{route_of, tab_title};

#[cfg(test)]
mod tests;

/// The open title asks, the titles last read for their items, and whether a read is out or owed.
#[derive(Default)]
pub struct TaskTitles {
    asks: TitleAsks,
    titles: BTreeMap<String, String>,
    reading: bool,
    read_again: bool,
}

impl Notifier for TaskTitles {
    const NAME: &'static str = "Tasks";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<WatchTitleAsks>((), |titles, asked, cx| match asked {
            Ok(asked) => {
                titles.asks.heard(asked);
                titles.read(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the title asks", &refused),
        })
        .detach();
        cx.follow::<Changes<::task::Task>>((), |titles, change, cx| match change {
            Ok(_) => titles.read(cx),
            Err(refused) => log_refused(cx, "task's changes", &refused),
        })
        .detach();
        Self::default()
    }
}

impl TaskTitles {
    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading {
            self.read_again = true;
            return;
        }
        let items = self.asks.items();
        if items.is_empty() {
            self.titles.clear();
            return;
        }
        self.reading = true;
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let read = titles_of(&host, items).await;
            let _ = this.update(cx, |titles, cx| titles.read_landed(read, cx));
        })
        .detach();
    }

    fn read_landed(
        &mut self,
        read: Result<BTreeMap<String, String>, Error>,
        cx: &mut Context<Self>,
    ) {
        self.reading = false;
        match read {
            Ok(read) => {
                self.titles = read;
                let Self { asks, titles, .. } = self;
                let answers = asks.answers(&|item| titles.get(item).cloned());
                let host = cx.host();
                for answer in answers {
                    host.notify::<AnswerTitles>(answer);
                }
            }
            Err(refused) => log_refused(cx, "the tasks asked", &refused),
        }
        if std::mem::take(&mut self.read_again) {
            self.read(cx);
        }
    }
}

async fn titles_of(
    host: &Host,
    items: BTreeSet<String>,
) -> Result<BTreeMap<String, String>, Error> {
    let mut titles = BTreeMap::new();
    for item in items {
        let Some(task) = route_of(&item) else {
            continue;
        };
        let Some(row) = host.query(::task::ask::Task { task }).await? else {
            continue;
        };
        titles.insert(item, tab_title(row.status.into(), row.id, &row.title));
    }
    Ok(titles)
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refused}", TaskTitles::NAME));
}
