//! Pages' notifier: it posts no notices, and answers `notify.lists` with the pages the view's trees
//! hold, everyone's then the reader's own, in reading order (`store::tree`), read again as pages
//! moves while an ask is open.
use view::Notifier;
use view::methods::{AnswerList, HostSession, ListAsks, ListRow, WatchListAsks};
use view::prelude::*;

use pages::Place;

use crate::store;

/// Pages' notifier: the session's account, the open list asks, and the list as last read.
#[derive(Default)]
pub struct PagesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    reading: bool,
    again: bool,
}

impl Notifier for PagesLists {
    const NAME: &'static str = "Pages";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |lists, session, cx| match session {
            Ok(session) if lists.account != Some(session.account) => {
                lists.account = Some(session.account);
                lists.moved(cx);
            }
            Ok(_) => {}
            Err(refusal) => cx
                .host()
                .log(format!("Pages: the session refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchListAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.asks.heard(asked);
                match lists.rows {
                    Some(_) => lists.answer(cx),
                    None => lists.read(cx),
                }
            }
            Err(refusal) => cx
                .host()
                .log(format!("Pages: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<Changes<pages::Pages>>((), |lists, change, cx| match change {
            Ok(_) => lists.moved(cx),
            Err(refusal) => cx
                .host()
                .log(format!("Pages: pages' live heads refused: {refusal}")),
        })
        .detach();
        Self::default()
    }
}

impl PagesLists {
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.rows = None;
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        if self.asks.is_empty() {
            return;
        }
        if self.reading {
            self.again = true;
            return;
        }
        self.reading = true;
        let host = cx.host();
        let read = async move { rows(&host, account).await };
        cx.land(read, move |lists, read, cx| {
            lists.reading = false;
            let current = lists.account == Some(account);
            if current {
                lists.rows = Some(read.map_err(|refusal| refusal.to_string()));
                lists.answer(cx);
            }
            if std::mem::take(&mut lists.again) || !current {
                lists.read(cx);
            }
        })
        .detach();
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let answers = match &self.rows {
            Some(Ok(rows)) => self.asks.answers(Ok(rows.as_slice())),
            Some(Err(why)) => self.asks.answers(Err(why.as_str())),
            None => return,
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerList>(answer);
        }
    }
}

async fn rows(host: &Host, account: Option<u64>) -> Result<Vec<ListRow>, Error> {
    let mut found = store::tree(host.clone(), Place::Shared).await?;
    if let Some(account) = account {
        found.extend(store::tree(host.clone(), Place::Home(account)).await?);
    }
    Ok(found
        .into_iter()
        .map(|found| ListRow {
            item: found.page.to_string(),
            title: found.title,
        })
        .collect())
}
