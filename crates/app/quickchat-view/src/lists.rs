//! Quickchat's notifier: it posts no notices, and answers `notify.lists` with the reader's
//! quickchats newest first and `notify.titles` with the titles asked, reading both again whenever
//! quickchat writes, and `notify.items_of` with the quickchat each asked address belongs to.
use std::collections::BTreeMap;

use view::methods::{
    AnswerItemsOf, AnswerList, AnswerTitles, Change, HostSession, ItemsOfAnswer, ListAsks, ListRow,
    TitleAsks, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;
use view::{Notifier, Task};

/// Quickchat's notifier: the session's account, the open asks, and what was last read for them.
#[derive(Default)]
pub struct QuickchatLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    titles: BTreeMap<String, String>,
    reading: Option<Task<()>>,
    again: bool,
}

/// What one read brought back: the list's first rows and the titles asked, each where it was asked.
type Read = (
    Option<Result<Vec<ListRow>, String>>,
    Option<Result<Vec<(u64, Option<String>)>, String>>,
);

impl Notifier for QuickchatLists {
    const NAME: &'static str = "Quickchat";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.rows = None;
                lists.read(cx);
            }
            Ok(_) => {}
            Err(refusal) => cx
                .host()
                .log(format!("Quickchat: the session refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchListAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.asks.heard(asked);
                lists.read(cx);
            }
            Err(refusal) => cx
                .host()
                .log(format!("Quickchat: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                lists.read(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Quickchat: the title asks refused: {refused}")),
        })
        .detach();
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &crate::words::item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Quickchat: the item asks refused: {refused}")),
        })
        .detach();
        cx.follow_reads::<quickchat_contract::Contract>(&[&crate::mine()], |lists, change, cx| {
            match change {
                Ok(Some(change)) if !lists.moved(&change) => {}
                Ok(_) => lists.read(cx),
                Err(refused) => cx
                    .host()
                    .log(format!("Quickchat: quickchat's changes refused: {refused}")),
            }
        })
        .detach();
        Self::default()
    }
}

impl QuickchatLists {
    fn moved(&self, change: &Change) -> bool {
        let account = self.account.flatten();
        let written = quickchat_contract::view::written(&change.keys, account);
        let listed = self.rows.iter().flatten().flatten().map(|row| &row.item);
        let titled = self.title_asks.items();
        let mut held = listed.chain(&titled).filter_map(|item| item.parse().ok());
        !written.listed.is_empty() | held.any(|quickchat: u64| written.rows.contains(&quickchat))
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        let Some(account) = self.account else {
            return;
        };
        let nothing_asked = self.asks.is_empty() & self.title_asks.is_empty();
        if nothing_asked {
            return;
        }
        let listed = (!self.asks.is_empty()).then(|| (account, self.asks.widest()));
        let quickchats: Vec<u64> = (self.title_asks.items().iter())
            .filter_map(|item| item.parse().ok())
            .collect();
        let titled = (!quickchats.is_empty()).then_some(quickchats);
        let host = cx.host();
        let read = async move { Ok::<Read, Error>(read_lists(host, listed, titled).await) };
        self.reading = Some(cx.land(read, |lists, read, cx| lists.landed(read, cx)));
    }

    fn landed(&mut self, read: Result<Read, Error>, cx: &mut Context<Self>) {
        self.reading = None;
        let (rows, titles) = read.unwrap_or_default();
        let refused_over_held = matches!((&rows, &self.rows), (Some(Err(_)), Some(Ok(_))));
        if !refused_over_held {
            self.rows = rows.or(self.rows.take());
        }
        if let Some(Ok(titles)) = titles {
            for (quickchat, title) in titles {
                let title = title.unwrap_or_else(|| quickchat_contract::UNTITLED.to_owned());
                self.titles.insert(quickchat.to_string(), title);
            }
        }
        self.answer(cx);
        if std::mem::take(&mut self.again) {
            self.read(cx);
        }
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let lists = match &self.rows {
            Some(Ok(rows)) => self.asks.answers(Ok(rows.as_slice())),
            Some(Err(why)) => self.asks.answers(Err(why.as_str())),
            None => Vec::new(),
        };
        let titles = &self.titles;
        let title = |item: &str| titles.get(item).cloned();
        let titles = self.title_asks.answers(&title);
        let host = cx.host();
        for answer in lists {
            host.notify::<AnswerList>(answer);
        }
        for answer in titles {
            host.notify::<AnswerTitles>(answer);
        }
    }
}

async fn read_lists(
    host: Host,
    listed: Option<(Option<u64>, u32)>,
    titled: Option<Vec<u64>>,
) -> Read {
    let rows = match listed {
        None => None,
        Some((None, _)) => Some(Ok(Vec::new())),
        Some((Some(account), widest)) => Some(first_rows(&host, account, widest).await),
    };
    let titles = match titled {
        None => None,
        Some(quickchats) => Some(
            (host
                .query(quickchat_contract::ask::Titles { quickchats })
                .await)
                .map_err(|refused| refused.to_string()),
        ),
    };
    (rows, titles)
}

async fn first_rows(host: &Host, account: u64, widest: u32) -> Result<Vec<ListRow>, String> {
    let page = quickchat_contract::PageRequest {
        after: None,
        limit: Some(u64::from(widest) + 1),
    };
    let mine = quickchat_contract::ask::Mine { account, page };
    let listed = host
        .query(mine)
        .await
        .map_err(|refused| refused.to_string())?;
    Ok((listed.items.iter())
        .map(|row| ListRow {
            item: row.id.to_string(),
            title: row.shown_title().to_owned(),
        })
        .collect())
}
