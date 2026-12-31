//! Quickchat's notifier: it posts no notices, and answers `notify.lists` with the reader's
//! quickchats newest first and `notify.titles` with the titles asked, each kept current as its answer
//! moves, and `notify.items_of` with the quickchat each asked address belongs to. A title that this device
//! opened is told as one of this device's own.
use std::collections::{BTreeMap, BTreeSet};

use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerList, AnswerTitles, HostSession, ItemsOfAnswer, ListAsks, ListRow,
    TitleAsks, TitleRead, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::listed::{self, Called};

/// Quickchat's notifier: the session's account, the open asks, and what was last read for them.
#[derive(Default)]
pub struct QuickchatLists {
    account: Option<Option<u64>>,
    chain_id: String,
    /// The name the network runs this program as.
    runs_as: String,
    asks: ListAsks,
    title_asks: TitleAsks,
    rows: Reread<Vec<ListRow>>,
    titles: Reread<BTreeMap<String, Called>>,
}

impl Notifier for QuickchatLists {
    const NAME: &'static str = crate::sentences::quickchat.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        // the names of encrypted quickchats, and the keys they are under
        Capability::Key,
        Capability::Device,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) => {
                let runs_as = session.runs_as(quickchat_contract::PROGRAM);
                if lists.account == Some(session.account)
                    && lists.chain_id == session.chain_id
                    && lists.runs_as == runs_as
                {
                    return;
                }
                lists.account = Some(session.account);
                lists.runs_as = runs_as.to_owned();
                lists.chain_id = session.chain_id;
                lists.rows = Reread::default();
                lists.titles = Reread::default();
                lists.list(cx);
                lists.title(cx);
            }
            Err(refusal) => cx
                .host()
                .log(format!("Quickchat: the session refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchListAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.asks.heard(asked);
                lists.list(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refusal) => cx
                .host()
                .log(format!("Quickchat: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                lists.title(cx);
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
        Self::default()
    }
}

impl QuickchatLists {
    fn list(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        if self.asks.is_empty() {
            self.rows = Reread::default();
            return;
        }
        let (widest, runs_as) = (self.asks.widest(), self.runs_as.clone());
        cx.reread_then(
            self,
            |lists| &mut lists.rows,
            move |_, reading| first_rows(reading.host(), runs_as, account, widest),
            Self::list,
            Self::answer,
        );
    }

    fn title(&mut self, cx: &mut Context<Self>) {
        let items = self.title_asks.items();
        if items.is_empty() {
            self.titles = Reread::default();
            return self.answer(cx);
        }
        if self.account.is_none() {
            return;
        }
        let runs_as = self.runs_as.clone();
        cx.reread_then(
            self,
            |lists| &mut lists.titles,
            move |_, reading| titles(reading.host(), runs_as, items),
            Self::title,
            Self::answer,
        );
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let lists = match (self.rows.ready(), self.rows.failed()) {
            (Some(rows), _) => self.asks.answers(Ok(rows.as_slice())),
            (None, Some(refused)) => self.asks.answers(Err(&view::design::sentence(refused))),
            (None, None) => Vec::new(),
        };
        let titles = self.titles.ready();
        let title = |item: &str| match titles.map(|titles| titles.get(item)) {
            None | Some(None) => TitleRead::Unread,
            Some(Some(called)) => match called.title.clone() {
                None if called.sealed => TitleRead::Unread,
                None => TitleRead::Untitled,
                Some(title) if called.sealed => TitleRead::TitledOnlyHere(title),
                Some(title) => TitleRead::Titled(title),
            },
        };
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

async fn titles(
    host: Host,
    runs_as: String,
    items: BTreeSet<String>,
) -> Result<BTreeMap<String, Called>, Error> {
    let quickchats = items.iter().filter_map(|item| item.parse().ok()).collect();
    let titled = host
        .query(quickchat_contract::ask::Titles { quickchats })
        .await?;
    let called = listed::called(&host, &runs_as, titled).await?;
    let unread = |item| (item, Called::default());
    let mut titles: BTreeMap<_, _> = items.into_iter().map(unread).collect();
    titles.extend(called.into_iter().map(|(id, mut called)| {
        if !called.sealed {
            let unnamed = || say!(new_quickchat).to_owned();
            called.title.get_or_insert_with(unnamed);
        }
        (id.to_string(), called)
    }));
    Ok(titles)
}

async fn first_rows(
    host: Host,
    runs_as: String,
    account: Option<u64>,
    widest: u32,
) -> Result<Vec<ListRow>, Error> {
    let Some(account) = account else {
        return Ok(Vec::new());
    };
    let page = quickchat_contract::PageRequest {
        after: None,
        limit: Some(u64::from(widest) + 1),
    };
    let rows = host
        .query(quickchat_contract::ask::Mine { account, page })
        .await?
        .items;
    let titled = rows.iter().map(|row| (row.id, listed::clear_title(row)));
    let mut called = listed::called(&host, &runs_as, titled.collect()).await?;
    let rows = rows.iter().map(|row| {
        let called = called.remove(&row.id).unwrap_or_default();
        let title = called.title;
        ListRow {
            item: row.id.to_string(),
            only_here: called.sealed && title.is_some(),
            title: title.unwrap_or_else(|| say!(new_quickchat).to_owned()),
        }
    });
    Ok(rows.collect())
}
