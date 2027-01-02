//! Files' notifier: it posts no notices, answers `notify.lists` with the places Files starts from
//! (the reader's home, then `/shared`), and `notify.titles` with each asked path's title: a page
//! by its `<title>`, anything else by its name, read again when what stands at an asked path moves;
//! what lies in a sealed folder by the name asked, with nothing below the seal sent. It answers
//! `notify.endings` with the asked paths nothing stands at any more.
use std::collections::{BTreeMap, BTreeSet};

use files_contract::{BlobId, NodeRow};
use futures::future::join_all;
use view::Notifier;
use view::file_preview::{Preview, Shows, of_bytes, of_name, text};
use view::methods::{
    AnswerEnded, AnswerList, AnswerTitles, EndingAsks, HostSession, ListAsks, ListRow, TitleAsks,
    TitleRead, WatchEndingAsks, WatchListAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::sealed::Protection;
use crate::state::{Place, ROOT, name_of};
use crate::{queries, words};

#[derive(Default)]
pub struct FilesLists {
    account: Option<Option<u64>>,
    asks: ListAsks,
    rows: Reread<Vec<ListRow>>,
    title_asks: TitleAsks,
    ending_asks: EndingAsks,
    titles: Reread<Titles>,
}

/// Each item read, by the title of what stands at its path, none where nothing does.
type Titles = BTreeMap<String, Option<Titled>>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Titled {
    content: Option<BlobId>,
    title: String,
    only_here: bool,
}

impl Notifier for FilesLists {
    const NAME: &'static str = crate::sentences::files.english();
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
                *lists.rows = Loadable::Idle;
                lists.titles = Reread::default();
                lists.read(cx);
                lists.read_titles(cx);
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
                match lists.rows.is_idle() {
                    true => lists.read(cx),
                    false => lists.answer(cx),
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refusal) => cx
                .host()
                .log(format!("Files: the list asks refused: {refusal}")),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.title_asks.heard(asked);
                match lists.rows.is_idle() {
                    true => lists.read(cx),
                    false => lists.answer(cx),
                }
                lists.read_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Files: the title asks refused: {refused}")),
        })
        .detach();
        cx.follow::<WatchEndingAsks>((), |lists, asked, cx| match asked {
            Ok(asked) => {
                lists.ending_asks.heard(asked);
                match lists.rows.is_idle() {
                    true => lists.read(cx),
                    false => lists.answer(cx),
                }
                lists.read_titles(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("Files: the ending asks refused: {refused}")),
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
        let nothing_asked =
            self.asks.is_empty() & self.title_asks.is_empty() & self.ending_asks.is_empty();
        if nothing_asked {
            return;
        }
        cx.reread_then(
            self,
            |lists| &mut lists.rows,
            |_, reading| rows(reading.host(), account),
            Self::read,
            Self::answer,
        );
    }

    fn read_titles(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.account else {
            return;
        };
        let mut asked = self.title_asks.items();
        asked.extend(self.ending_asks.items());
        if asked.is_empty() {
            self.titles = Reread::default();
            return;
        }
        cx.reread_then(
            self,
            |lists| &mut lists.titles,
            |lists, reading| {
                let known = lists.titles.ready().cloned().unwrap_or_default();
                titles(reading.host(), reader, asked, known)
            },
            Self::read_titles,
            Self::answer,
        );
    }

    fn answer(&mut self, cx: &mut Context<Self>) {
        let (lists, listed): (_, BTreeMap<&str, &str>) =
            match (self.rows.ready(), self.rows.failed()) {
                (Some(rows), _) => (
                    self.asks.answers(Ok(rows.as_slice())),
                    (rows.iter())
                        .map(|row| (row.item.as_str(), row.title.as_str()))
                        .collect(),
                ),
                (None, Some(refused)) => (
                    self.asks.answers(Err(&view::design::sentence(refused))),
                    BTreeMap::new(),
                ),
                (None, None) => return,
            };
        let titles = self.titles.ready();
        let read = |item: &str| titles.and_then(|titles| titles.get(item));
        let title = |item: &str| match (listed.get(item), read(item)) {
            (Some(listed), _) => TitleRead::Titled((*listed).to_owned()),
            (None, None) => TitleRead::Unread,
            (None, Some(None)) => TitleRead::Untitled,
            (None, Some(Some(titled))) => {
                let title = titled.title.clone();
                match titled.only_here {
                    true => TitleRead::TitledOnlyHere(title),
                    false => TitleRead::Titled(title),
                }
            }
        };
        let titled = self.title_asks.answers(&title);
        let ended = (self.ending_asks).answers(&|item| title(item).is_untitled());
        let host = cx.host();
        for answer in lists {
            host.notify::<AnswerList>(answer);
        }
        for answer in titled {
            host.notify::<AnswerTitles>(answer);
        }
        for answer in ended {
            host.notify::<AnswerEnded>(answer);
        }
    }
}

async fn rows(host: Host, account: Option<u64>) -> Result<Vec<ListRow>, Error> {
    let home = match account {
        Some(account) => queries::home(host.clone(), account).await?,
        None => None,
    };
    let listed = |path: &str| ListRow {
        item: path.trim_start_matches('/').to_owned(),
        title: words::called(path, home.as_deref()).to_owned(),
        ..ListRow::default()
    };
    let places = home.as_deref().into_iter().chain([Place::Shared.path()]);
    Ok(places.map(listed).collect())
}

async fn titles(
    host: Host,
    reader: Option<u64>,
    asked: BTreeSet<String>,
    known: Titles,
) -> Result<Titles, Error> {
    let (mut titles, mut open) = (BTreeMap::new(), Vec::new());
    let guarded = asked.into_iter().map(async |item| {
        let path = format!("/{item}");
        let protection = Protection::at(&host, reader, &path, ROOT).await;
        (item, path, protection)
    });
    for (item, path, protection) in join_all(guarded).await {
        let only_here = match protection {
            Ok(None) => {
                open.push((item, path));
                continue;
            }
            Ok(Some(_)) => true,
            Err(refused) => {
                host.log(format!("Files: {path}'s title refused: {refused}"));
                false
            }
        };
        let titled = Titled {
            content: None,
            title: name_of(&path).to_owned(),
            only_here,
        };
        titles.insert(item, Some(titled));
    }
    let paths = open.iter().map(|(_, path)| path.clone()).collect();
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    let read = open.into_iter().zip(entries);
    let read = read.map(async |((item, path), entry)| {
        let known = known.get(&item).and_then(Option::as_ref);
        let titled = match entry {
            Some(entry) => Some(titled(&host, &path, entry.node, known).await),
            None => None,
        };
        (item, titled)
    });
    titles.extend(join_all(read).await);
    Ok(titles)
}

async fn titled(host: &Host, path: &str, node: NodeRow, known: Option<&Titled>) -> Titled {
    let name = name_of(path);
    let content = match node {
        NodeRow::File { file, .. } => Some(file),
        NodeRow::Dir { .. } | NodeRow::Symlink { .. } => None,
    };
    let kept = known.filter(|titled| titled.content.is_some() & (titled.content == content));
    if let Some(kept) = kept {
        return kept.clone();
    }
    let page = content.filter(|_| of_name(name) == Preview::Page);
    let head = match page {
        Some(file) => queries::head(host, &file).await.map(Some),
        None => Ok(None),
    };
    let (content, title) = match head {
        Ok(head) => {
            let title = head.and_then(|(head, whole)| page_title(name, &head, whole));
            (content, title)
        }
        Err(refused) => {
            host.log(format!("Files: {path}'s title refused: {refused}"));
            (None, None)
        }
    };
    Titled {
        content,
        only_here: title.is_some(),
        title: title.unwrap_or_else(|| name.to_owned()),
    }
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
