//! What each program says of its own duck:// links a view shows: their labels (`store::labels`), how
//! the things they name stand (`store::standings`), how far along they are (`store::progress`) and
//! what they say at a glance (`store::glance`). A program without that query says nothing: what a
//! link reads as then, where it leads, is this file's own and never a label.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use borsh_json::Interface;
use futures::future::join_all;
use serde::de::DeserializeOwned;

use crate::asks::{Asks, Blocks, Landed, is_stale};
use crate::schema::{self, Unanswered, Unread};
use crate::{Context, Host, Task};

type Path = Vec<String>;

pub type Of<V, Q = Named> = fn(&mut V) -> &mut Links<Q>;

pub type Labels = Links<Named>;

pub type Standings = Links<Stands>;

pub type Progresses = Links<Goes>;

pub type Glances = Links<Says>;

/// One question every program answers of its own links, a page at a time.
pub trait Question: 'static {
    type Answer: Clone + PartialEq + DeserializeOwned + 'static;

    const QUERY: &'static str;
}

/// What a link reads as: `link_previews`.
pub enum Named {}

impl Question for Named {
    type Answer = String;

    const QUERY: &'static str = ::store::labels::QUERY;
}

/// How what a link names stands now: `link_standings`.
pub enum Stands {}

impl Question for Stands {
    type Answer = ::store::standings::Standing;

    const QUERY: &'static str = ::store::standings::QUERY;
}

/// How far along what a link names is, and what is said of it now: `link_progress`.
pub enum Goes {}

impl Question for Goes {
    type Answer = ::store::progress::Progress;

    const QUERY: &'static str = ::store::progress::QUERY;
}

/// What stands now at what a link names, in a few words: `link_glances`.
pub enum Says {}

impl Question for Says {
    type Answer = ::store::glance::Glance;

    const QUERY: &'static str = ::store::glance::QUERY;
}

/// What one program's links read as.
#[derive(Debug, PartialEq, Eq)]
pub enum Read<T> {
    /// What its answers gave.
    Answered(BTreeMap<Path, T>),
    /// It has no such query.
    Unasked,
    /// An answer it is made of was refused or did not read; it is read again when that answer moves.
    Refused,
    /// What refused it stands for nothing: its interface was not fetched, or a write outran its cursor. It is asked again at the program's next block.
    Unstood,
}

struct Source<T> {
    paths: Vec<Path>,
    heard: Vec<Path>,
    answers: BTreeMap<Path, T>,
    _kept: Task<()>,
}

/// What the links one view shows on one chain read as, by program.
pub struct Links<Q: Question> {
    chain: String,
    limit: u64,
    moved: u64,
    shown: Vec<String>,
    sources: BTreeMap<String, Source<Q::Answer>>,
}

impl<Q: Question> Default for Links<Q> {
    fn default() -> Self {
        Links {
            chain: String::new(),
            limit: 0,
            moved: 0,
            shown: Vec::new(),
            sources: BTreeMap::new(),
        }
    }
}

impl Links<Named> {
    pub fn label(&self, link: &str) -> Option<&str> {
        self.answer(link).map(String::as_str)
    }

    pub fn by_link(&self) -> BTreeMap<String, String> {
        let links = self.shown.iter();
        links.map(|link| (link.clone(), self.shown(link))).collect()
    }

    /// What a link's card is titled: its label, or what it is called unnamed where its program gives
    /// it none or is not asked. None while its label is on its way.
    pub fn title<'a>(&'a self, link: &'a str) -> Option<Cow<'a, str>> {
        let title = || (self.label(link)).map_or_else(|| unnamed(link), Cow::Borrowed);
        (!self.is_coming(link)).then(title)
    }

    pub fn shown(&self, link: &str) -> String {
        match self.label(link) {
            Some(label) => label.to_owned(),
            None => self.place(link),
        }
    }

    pub fn place(&self, link: &str) -> String {
        place(&self.chain, link)
    }
}

/// Where a link leads, read on `chain`: what a link reads as until its program has named it.
pub fn place(chain: &str, link: &str) -> String {
    let Ok(led) = ducklink::Link::parse(link) else {
        return link.to_owned();
    };
    let place = program_path(&led.program, &led.tail);
    let here = chain.parse::<ducklink::ChainId>();
    match here.is_ok_and(|here| here != led.chain) {
        true => format!("{} · {place}", led.chain.label),
        false => place,
    }
}

/// What a card calls what it links where nothing names it: the end of the link, or the program's name
/// where that end is only an id.
fn unnamed(link: &str) -> Cow<'_, str> {
    let trimmed = link.trim_end_matches('/');
    let end = trimmed.rsplit('/').next().unwrap_or(trimmed);
    let led = ducklink::Link::parse(link).ok();
    match led.filter(|_| crate::design::is_made_up(end)) {
        Some(led) => Cow::Owned(crate::design::program_called(&led.program)),
        None => Cow::Borrowed(end),
    }
}

impl<Q: Question> Links<Q> {
    pub fn answer(&self, link: &str) -> Option<&Q::Answer> {
        self.heard(link).flatten()
    }

    pub fn heard(&self, link: &str) -> Option<Option<&Q::Answer>> {
        let on_chain = self.chain.parse::<ducklink::ChainId>().ok()?;
        let link = ducklink::Link::parse(link).ok();
        let Some(link) = link.filter(|link| link.chain == on_chain) else {
            return Some(None);
        };
        let source = self.sources.get(&link.program)?;
        let answer = source.answers.get(&link.tail);
        let is_heard = answer.is_some() || source.heard.binary_search(&link.tail).is_ok();
        is_heard.then_some(answer)
    }

    /// Whether an answer about `link` is still to come: its program is asked and not heard, or no
    /// link was shown yet. None comes for a link that is not among those shown.
    pub fn is_coming(&self, link: &str) -> bool {
        let Ok(on_chain) = self.chain.parse::<ducklink::ChainId>() else {
            return true;
        };
        let link = ducklink::Link::parse(link).ok();
        let Some(link) = link.filter(|link| link.chain == on_chain) else {
            return false;
        };
        self.sources.get(&link.program).is_some_and(|source| {
            let is_asked = source.paths.binary_search(&link.tail).is_ok();
            is_asked && source.heard.binary_search(&link.tail).is_err()
        })
    }

    pub fn moved(&self) -> u64 {
        self.moved
    }

    pub fn show<V: 'static>(
        &mut self,
        chain: &str,
        links: impl IntoIterator<Item = String>,
        limit: u64,
        cx: &mut Context<V>,
        of: Of<V, Q>,
    ) {
        let links: Vec<String> = links.into_iter().collect();
        let limit = limit.max(1);
        let is_as_shown = (self.chain == chain) & (self.limit == limit) & (self.shown == links);
        if is_as_shown {
            return;
        }
        if self.chain != chain {
            self.sources.clear();
            self.chain = chain.to_owned();
        }
        self.limit = limit;
        let on_chain = chain.parse::<ducklink::ChainId>().ok();
        let mut wanted: BTreeMap<String, BTreeSet<Path>> = BTreeMap::new();
        for link in &links {
            let Ok(link) = ducklink::Link::parse(link) else {
                continue;
            };
            let on_this_chain = Some(link.chain) == on_chain;
            if on_this_chain {
                wanted.entry(link.program).or_default().insert(link.tail);
            }
        }
        self.shown = links;
        self.sources
            .retain(|program, _| wanted.contains_key(program));
        for (program, paths) in wanted {
            let paths: Vec<Path> = paths.into_iter().collect();
            let held = self.sources.remove(&program);
            let source = match held {
                Some(held) if held.paths == paths => held,
                held => {
                    let (mut answers, mut heard) = held
                        .map(|held| (held.answers, held.heard))
                        .unwrap_or_default();
                    answers.retain(|path, _| paths.binary_search(path).is_ok());
                    heard.retain(|path| paths.binary_search(path).is_ok());
                    let kept = keep(program.clone(), paths.clone(), self.limit, cx, of);
                    Source {
                        paths,
                        heard,
                        answers,
                        _kept: kept,
                    }
                }
            };
            self.sources.insert(program, source);
        }
    }

    fn landed(&mut self, program: &str, read: Read<Q::Answer>) -> bool {
        let Some(source) = self.sources.get_mut(program) else {
            return false;
        };
        let answers = match read {
            Read::Answered(answers) => Some(answers),
            Read::Unasked => Some(BTreeMap::new()),
            Read::Refused | Read::Unstood => None,
        };
        let mut paths = source.paths.iter();
        let is_first = paths.any(|path| source.heard.binary_search(path).is_err());
        source.heard.clone_from(&source.paths);
        let reads_otherwise = answers.is_some_and(|answers| {
            let reads_otherwise = source.answers != answers;
            source.answers = answers;
            reads_otherwise
        });
        let moved = is_first || reads_otherwise;
        self.moved += u64::from(moved);
        moved
    }
}

fn keep<V: 'static, Q: Question>(
    program: String,
    paths: Vec<Path>,
    limit: u64,
    cx: &mut Context<V>,
    of: Of<V, Q>,
) -> Task<()> {
    let asks = Asks::new(cx);
    cx.spawn(async move |this, cx| {
        let host = asks.host();
        let mut blocks = Blocks::default();
        loop {
            let read = read::<Q>(&asks.begin().host(), &program, &paths, limit).await;
            let answered = matches!(read, Read::Answered(_) | Read::Unasked);
            if !answered && asks.waits_for_a_node() {
                continue;
            }
            asks.landed(match answered {
                true => Landed::Anew,
                false => Landed::Refused,
            });
            let unstood = matches!(read, Read::Unstood);
            let landed = this.update(cx, |view, cx| {
                if of(view).landed(&program, read) {
                    cx.notify();
                }
            });
            if landed.is_err() {
                return;
            }
            match unstood {
                true => {
                    let next_block = async {
                        let reached = blocks.reached(&host, &program).await;
                        if !reached {
                            std::future::pending::<()>().await;
                        }
                    };
                    futures::future::select(asks.moved(), Box::pin(next_block)).await;
                }
                false => {
                    blocks = Blocks::default();
                    asks.moved().await;
                }
            }
        }
    })
}

async fn read<Q: Question>(
    host: &Host,
    target: &str,
    paths: &[Path],
    limit: u64,
) -> Read<Q::Answer> {
    let interface = match schema::read_for(host, target, Q::QUERY).await {
        Ok(interface) => interface,
        Err(Unread::Refused(_) | Unread::NoCode) => return Read::Unstood,
        Err(_) => return Read::Refused,
    };
    let each_page = paths
        .chunks(limit as usize)
        .map(|paths| read_page::<Q>(host, target, &interface, paths, limit));
    let mut answers = BTreeMap::new();
    for read in join_all(each_page).await {
        match read {
            Read::Answered(page) => answers.extend(page),
            unanswered => return unanswered,
        }
    }
    Read::Answered(answers)
}

async fn read_page<Q: Question>(
    host: &Host,
    target: &str,
    interface: &Interface,
    paths: &[Path],
    limit: u64,
) -> Read<Q::Answer> {
    let mut after = serde_json::Value::Null;
    let mut answers = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query = ::store::labels::query(Q::QUERY, paths, &after, limit);
        let reply = match schema::ask(host, target, interface, &query).await {
            Ok(reply) => reply,
            Err(Unanswered::Unfit(_)) => return Read::Unasked,
            Err(Unanswered::Refused(refusal)) if is_stale(&refusal) => return Read::Unstood,
            Err(_) => return Read::Refused,
        };
        let Some((items, next)) = ::store::labels::page::<Q::Answer>(Q::QUERY, &reply) else {
            return Read::Refused;
        };
        answers.extend(
            items
                .into_iter()
                .filter_map(|(path, answer)| answer.map(|answer| (path, answer))),
        );
        if next.is_null() {
            return Read::Answered(answers);
        }
        if !cursors.insert(next.to_string()) {
            return Read::Refused;
        }
        after = next;
    }
}

pub async fn of_link<Q: Question>(host: &Host, link: &ducklink::Link) -> Option<Q::Answer> {
    let paths = [link.tail.clone()];
    match read::<Q>(host, &link.program, &paths, 1).await {
        Read::Answered(mut answers) => answers.remove(&link.tail),
        Read::Unasked | Read::Refused | Read::Unstood => None,
    }
}

fn program_path(program: &str, path: &[String]) -> String {
    let program = crate::design::program_called(program);
    let told: Vec<&str> = (path.iter().map(String::as_str))
        .filter(|part| !crate::design::is_made_up(part))
        .collect();
    match told.is_empty() {
        true => program,
        false => format!("{program} · {}", told.join("/")),
    }
}

#[cfg(test)]
pub(crate) mod tests;
