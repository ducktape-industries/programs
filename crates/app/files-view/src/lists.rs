//! Files' notifier: it posts no notices, and answers `notify.lists` with the places Files starts
//! from: the reader's home, then `/shared`, read again as the session moves.
use view::Notifier;
use view::methods::{AnswerList, HostSession, ListAsks, ListRow, WatchListAsks};
use view::prelude::*;

use crate::state::{Place, home_of};
use crate::{queries, words};

/// Files' notifier: the session's account, the open list asks, and the list as last read.
#[derive(Default)]
pub struct FilesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    reading: bool,
    again: bool,
}

impl Notifier for FilesLists {
    const NAME: &'static str = "Files";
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
                .log(format!("Files: the session refused: {refusal}")),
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
                .log(format!("Files: the list asks refused: {refusal}")),
        })
        .detach();
        Self::default()
    }
}

impl FilesLists {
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
    let name = match account {
        Some(account) => queries::name(host.clone(), account).await?,
        None => None,
    };
    let home = name.map(|name| (home_of(&name), words::HOME.to_owned()));
    let shared = (
        Place::Shared.path().to_owned(),
        words::place(Place::Shared).0.to_owned(),
    );
    Ok(home
        .into_iter()
        .chain([shared])
        .map(|(path, title)| ListRow {
            item: path.trim_start_matches('/').to_owned(),
            title,
        })
        .collect())
}
