//! Files' notifier: it posts no notices, answers `notify.lists` with the places Files starts from
//! (the reader's home, then `/shared`), and `notify.titles` with each asked path's title: a page
//! by its `<title>`, anything else by its name, read again whenever `files` writes; what lies in a
//! sealed folder by the name asked, with nothing below the seal sent.
use std::collections::{BTreeMap, BTreeSet};

use files_contract::{BlobId, Node};
use view::Notifier;
use view::file_preview::{Preview, Shows, of_bytes, of_name, text};
use view::methods::{
    AnswerList, AnswerTitles, HostSession, ListAsks, ListRow, TitleAsks, WatchListAsks,
    WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::sealing::At;
use crate::state::{Place, ROOT, home_of, name_of};
use crate::{queries, words};

#[derive(Default)]
pub struct FilesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    rows: Option<Result<Vec<ListRow>, String>>,
    reading: bool,
    again: bool,
    title_asks: TitleAsks,
    titles: BTreeMap<String, Titled>,
    reading_titles: bool,
    titles_again: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Titled {
    content: Option<BlobId>,
    title: String,
}

impl Notifier for FilesLists {
    const NAME: &'static str = "Files";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Blob,
    ];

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
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                match lists.rows {
                    Some(_) => lists.answer(cx),
                    None => lists.read(cx),
                }
                lists.read_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Files: the title asks refused: {refused}")),
        })
        .detach();
        let stat = files_contract::ask::Stat {
            path: String::new(),
            at: None,
        };
        cx.follow_reads::<files_contract::Contract>(&[&stat], |lists, change, cx| match change {
            Ok(_) => lists.read_titles(cx),
            Err(refused) => cx
                .host()
                .log(format!("Files: files' live heads refused: {refused}")),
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
        let nothing_asked = self.asks.is_empty() & self.title_asks.is_empty();
        if nothing_asked {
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
                let refused_over_held = read.is_err() & matches!(lists.rows, Some(Ok(_)));
                if !refused_over_held {
                    lists.rows = Some(read.map_err(|refusal| refusal.to_string()));
                }
                lists.answer(cx);
            }
            if std::mem::take(&mut lists.again) || !current {
                lists.read(cx);
            }
        })
        .detach();
    }

    fn read_titles(&mut self, cx: &mut Context<Self>) {
        let asked = self.title_asks.items();
        self.titles.retain(|item, _| asked.contains(item));
        if asked.is_empty() {
            return;
        }
        if self.reading_titles {
            self.titles_again = true;
            return;
        }
        self.reading_titles = true;
        let host = cx.host();
        let known = self.titles.clone();
        let reader = self.account.flatten();
        cx.spawn(async move |this, cx| {
            let told = titles(&host, reader, asked, known).await;
            let _ = this.update(cx, |lists, cx| {
                lists.reading_titles = false;
                lists.titles = told;
                lists.answer(cx);
                if std::mem::take(&mut lists.titles_again) {
                    lists.read_titles(cx);
                }
            });
        })
        .detach();
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let (lists, listed): (_, BTreeMap<&str, &str>) = match &self.rows {
            Some(Ok(rows)) => (
                self.asks.answers(Ok(rows.as_slice())),
                (rows.iter())
                    .map(|row| (row.item.as_str(), row.title.as_str()))
                    .collect(),
            ),
            Some(Err(why)) => (self.asks.answers(Err(why.as_str())), BTreeMap::new()),
            None => return,
        };
        let titles = &self.titles;
        let title = |item: &str| match listed.get(item) {
            Some(listed) => Some((*listed).to_owned()),
            None => titles.get(item).map(|titled| titled.title.clone()),
        };
        let titled = self.title_asks.answers(&title);
        let host = cx.host();
        for answer in lists {
            host.notify::<AnswerList>(answer);
        }
        for answer in titled {
            host.notify::<AnswerTitles>(answer);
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

async fn titles(
    host: &Host,
    reader: Option<u64>,
    asked: BTreeSet<String>,
    known: BTreeMap<String, Titled>,
) -> BTreeMap<String, Titled> {
    let mut titles = BTreeMap::new();
    for item in asked {
        let path = format!("/{item}");
        let titled = match title_of(host, reader, &path, known.get(&item)).await {
            Ok(Some(titled)) => titled,
            Ok(None) => continue,
            Err(refused) => {
                host.log(format!("Files: {path}'s title refused: {refused}"));
                Titled {
                    content: None,
                    title: name_of(&path).to_owned(),
                }
            }
        };
        titles.insert(item, titled);
    }
    titles
}

async fn title_of(
    host: &Host,
    reader: Option<u64>,
    path: &str,
    known: Option<&Titled>,
) -> Result<Option<Titled>, Error> {
    let name = name_of(path).to_owned();
    let clear = ROOT.to_owned();
    let found = queries::entry(host.clone(), path.to_owned(), clear, reader, None).await?;
    let entry = match found {
        At::Entry(entry) => entry,
        At::Nothing => return Ok(None),
        At::Shut(_) => {
            return Ok(Some(Titled {
                content: None,
                title: name,
            }));
        }
    };
    let content = match entry.node {
        Node::File { file, .. } => Some(file),
        Node::Dir { .. } | Node::Symlink { .. } => None,
    };
    let kept = known.filter(|titled| titled.content.is_some() & (titled.content == content));
    let titled = match (kept, content) {
        (Some(kept), _) => kept.clone(),
        (None, Some(file)) if of_name(&name) == Preview::Page => {
            let (head, whole) = queries::head(host, &file).await?;
            let title = page_title(&name, &head, whole).unwrap_or(name);
            Titled {
                content: Some(file),
                title,
            }
        }
        (None, content) => Titled {
            content,
            title: name,
        },
    };
    Ok(Some(titled))
}

fn page_title(name: &str, head: &[u8], whole: bool) -> Option<String> {
    let is_a_page = of_bytes(name, head, whole, Shows::default()) == Preview::Page;
    let page = text(head, whole).filter(|_| is_a_page)?;
    let lowered = page.to_ascii_lowercase();
    let opened = lowered.find("<title")?;
    let starts = opened + lowered[opened..].find('>')? + 1;
    let ends = starts + lowered[starts..].find("</title")?;
    let words: Vec<&str> = page[starts..ends].split_whitespace().collect();
    let title = unescaped(&words.join(" "));
    (!title.is_empty()).then_some(title)
}

fn unescaped(escaped: &str) -> String {
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest.find(';').map(|end| (&rest[1..end], end + 1));
        let character = reference.and_then(|(named, len)| Some((character_of(named)?, len)));
        match character {
            Some((character, len)) => {
                out.push(character);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn character_of(reference: &str) -> Option<char> {
    let numbered = match reference.strip_prefix('#') {
        Some(number) => match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => number.parse().ok(),
        },
        None => None,
    };
    if let Some(number) = numbered {
        return char::from_u32(number);
    }
    match reference {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{a0}'),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
