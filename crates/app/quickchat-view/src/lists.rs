//! Quickchat's notifier: it posts no notices, and answers `notify.lists` with the reader's
//! quickchats newest first and `notify.titles` with the titles asked, each kept current as its answer
//! moves, and `notify.items_of` with the quickchat each asked address belongs to.
use std::collections::{BTreeMap, BTreeSet};

use view::Notifier;
use view::methods::{
    AnswerItemsOf, AnswerList, AnswerTitles, HostSession, ItemsOfAnswer, ListAsks, ListRow,
    TitleAsks, TitleRead, WatchItemsOfAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

/// Quickchat's notifier: the session's account, the open asks, and what was last read for them.
#[derive(Default)]
pub struct QuickchatLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    title_asks: TitleAsks,
    rows: Reread<Vec<ListRow>>,
    titles: Reread<BTreeMap<String, Option<String>>>,
}

impl Notifier for QuickchatLists {
    const NAME: &'static str = crate::sentences::quickchat.english();
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.rows = Reread::default();
                lists.list(cx);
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
        let widest = self.asks.widest();
        cx.reread_then(
            self,
            |lists| &mut lists.rows,
            |_, reading| first_rows(reading.host(), account, widest),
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
        cx.reread_then(
            self,
            |lists| &mut lists.titles,
            |_, reading| titles(reading.host(), items),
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
        let title = |item: &str| TitleRead::of(titles, item);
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
    items: BTreeSet<String>,
) -> Result<BTreeMap<String, Option<String>>, Error> {
    let quickchats = items.iter().filter_map(|item| item.parse().ok()).collect();
    let told = host
        .query(quickchat_contract::ask::Titles { quickchats })
        .await?;
    let mut titles: BTreeMap<_, _> = items.into_iter().map(|item| (item, None)).collect();
    titles.extend(told.into_iter().map(|(quickchat, title)| {
        let title = title.unwrap_or_else(|| say!(new_quickchat).to_owned());
        (quickchat.to_string(), Some(title))
    }));
    Ok(titles)
}

async fn first_rows(host: Host, account: Option<u64>, widest: u32) -> Result<Vec<ListRow>, Error> {
    let Some(account) = account else {
        return Ok(Vec::new());
    };
    let page = quickchat_contract::PageRequest {
        after: None,
        limit: Some(u64::from(widest) + 1),
    };
    let listed = host
        .query(quickchat_contract::ask::Mine { account, page })
        .await?;
    Ok((listed.items.iter())
        .map(|row| ListRow {
            item: row.id.to_string(),
            title: row.shown_title().to_owned(),
            ..ListRow::default()
        })
        .collect())
}
