//! Tasks' notifier: the sidebar's `notify.titles`, each task asked titled as its tab names it, read
//! once when asked and again when a block of task writes that task's row, `notify.lists`, and
//! `notify.items_of`, the task each asked address belongs to.
use std::collections::{BTreeMap, BTreeSet, HashMap};

use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerTitles, ItemsOfAnswer, TitleAsked, TitleAsks, TitleRead, WatchItemsOfAsks,
    WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::PAGE;
use crate::words::{item_of, route_of};
use ::task_contract::{PageRequest, listed_title};

mod lists;
#[cfg(test)]
mod tests;

/// The open title asks and the title of each asked item, none where it names no task.
#[derive(Default)]
pub struct TaskTitles {
    asks: TitleAsks,
    titles: Reread<BTreeMap<String, Option<String>>>,
    open: lists::OpenTasks,
}

impl Notifier for TaskTitles {
    const NAME: &'static str = crate::sentences::tasks.english();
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
        Self::default()
    }
}

impl TaskTitles {
    fn asked(&mut self, asked: TitleAsked, cx: &mut Context<Self>) {
        self.asks.heard(asked);
        self.answer(cx);
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.asks.items().is_empty() {
            self.titles = Reread::default();
            return;
        }
        cx.reread_then(
            self,
            |titles| &mut titles.titles,
            |titles, reading| titles_of(reading.host(), titles.asks.items()),
            Self::read,
            |titles, cx| {
                let refused = titles.titles.refused().or(titles.titles.failed()).cloned();
                match refused {
                    Some(refused) => log_refused(cx, "the tasks asked", &refused),
                    None => titles.answer(cx),
                }
            },
        );
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let Self { asks, titles, .. } = self;
        let titles = titles.ready();
        let answers = asks.answers(&|item| TitleRead::of(titles, item));
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }
}

async fn titles_of(
    host: Host,
    items: BTreeSet<String>,
) -> Result<BTreeMap<String, Option<String>>, Error> {
    let tasks: BTreeSet<u32> = items.iter().filter_map(|item| route_of(item)).collect();
    let tasks: Vec<u32> = tasks.into_iter().collect();
    let pages = tasks.chunks(PAGE as usize).map(|tasks| {
        host.query(::task_contract::ask::Numbered {
            tasks: tasks.to_vec(),
            page: PageRequest {
                after: None,
                limit: Some(PAGE),
            },
        })
    });
    let pages = futures::future::try_join_all(pages).await?;
    let titles: HashMap<u32, String> = (pages.into_iter())
        .flat_map(|page| page.items)
        .map(|row| (row.id, listed_title(row.status, row.id, &row.title)))
        .collect();
    let titled = |item: String| {
        let title = route_of(&item).and_then(|task| titles.get(&task)).cloned();
        (item, title)
    };
    Ok(items.into_iter().map(titled).collect())
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refused: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refused}", TaskTitles::NAME));
}
