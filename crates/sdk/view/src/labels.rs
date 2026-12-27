//! What each program says of its own duck:// links a view shows: their labels (`store::labels`), how
//! the things they name stand (`store::standings`), how far along they are (`store::progress`) and
//! what they say at a glance (`store::glance`). A program without that query says nothing: what a
//! link reads as then, where it leads, is this file's own and never a label.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use borsh_json::Interface;
use futures::future::join_all;
use serde::de::DeserializeOwned;

use crate::asks::{Asks, Blocks, Given, Landed, is_stale};
use crate::schema::{self, Unanswered, Unread};
use crate::{App, Context, Host, Task};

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

/// What a view does once some of its links read otherwise, which it is told.
pub type Then<V> = fn(&mut V, Vec<String>, &mut Context<V>);

/// What one question of a program's links was answered.
enum Read<T> {
    /// What it says of them: nothing, where the program has no such query.
    Answered(BTreeMap<Path, T>),
    /// An answer it is made of was refused or did not read; it is read again when that answer moves.
    Refused,
    /// What refused it stands for nothing: its interface was not fetched, or a write outran its cursor. It is asked again at the program's next block.
    Unstood,
}

/// The links asked of one program, by the path each leads to there.
type Asked = BTreeMap<Path, Vec<String>>;

type Known = (Rc<Interface>, Given);

/// Links asked in one question. It is read again once an answer it was `given` moved, whatever
/// becomes of the others.
#[derive(Clone)]
struct Page {
    paths: Rc<[Path]>,
    given: Option<Given>,
}

impl Page {
    fn unread(paths: &[Path]) -> Page {
        Page {
            paths: paths.into(),
            given: None,
        }
    }

    /// `asked`, `limit` to a question. A full page all of whose links are still asked stays the
    /// question it is, so a link that comes or goes asks its own page and the last one.
    fn of(asked: &Asked, limit: usize, held: Vec<Page>) -> Vec<Page> {
        let stays = |page: &Page| {
            let mut paths = page.paths.iter();
            page.paths.len() == limit && paths.all(|path| asked.contains_key(path))
        };
        let (mut pages, others): (Vec<Page>, Vec<Page>) = held.into_iter().partition(stays);
        let placed: BTreeSet<&Path> = pages.iter().flat_map(|page| page.paths.iter()).collect();
        let rest = asked.keys().filter(|path| !placed.contains(path));
        let rest: Vec<Path> = rest.cloned().collect();
        pages.extend(rest.chunks(limit).map(|paths| {
            let same = others.iter().find(|page| *page.paths == *paths);
            same.cloned().unwrap_or_else(|| Page::unread(paths))
        }));
        pages
    }
}

/// What a read goes over: the program's interface as last read, and every page of its links.
struct Held {
    interface: Option<Known>,
    pages: Vec<Page>,
}

/// What a read that is over gave: each page it read, by its place, with the answers it was given.
struct Round<T> {
    interface: Option<Known>,
    pages: Vec<(usize, Option<Given>, Read<T>)>,
}

impl<T> Round<T> {
    fn any(&self, is_so: impl Fn(&Read<T>) -> bool) -> bool {
        self.pages.iter().any(|(_, _, read)| is_so(read))
    }
}

struct Source<T> {
    asked: Asked,
    /// What the program said of each path it was heard of, nothing too.
    heard: BTreeMap<Path, Option<T>>,
    asks: Asks,
    interface: Option<Known>,
    pages: Vec<Page>,
    _kept: Option<Task<()>>,
}

impl<T: Clone + PartialEq> Source<T> {
    fn new(app: &App) -> Self {
        Source {
            asked: Asked::new(),
            heard: BTreeMap::new(),
            asks: Asks::new(app),
            interface: None,
            pages: Vec::new(),
            _kept: None,
        }
    }

    fn turn_to(&mut self, asked: Asked, limit: u64) {
        self.heard.retain(|path, _| asked.contains_key(path));
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        self.pages = Page::of(&asked, limit, std::mem::take(&mut self.pages));
        self.asked = asked;
    }

    fn held(&self) -> Held {
        Held {
            interface: self.interface.clone(),
            pages: self.pages.clone(),
        }
    }

    /// The links that read otherwise by it.
    fn landed(&mut self, round: Round<T>) -> Vec<String> {
        self.interface = round.interface;
        let mut moved = Vec::new();
        for (at, given, read) in round.pages {
            let page = &mut self.pages[at];
            page.given = given;
            let mut answers = match read {
                Read::Answered(answers) => Some(answers),
                Read::Refused | Read::Unstood => None,
            };
            for path in page.paths.iter() {
                let before = self.heard.get(path);
                let now = match &mut answers {
                    Some(answers) => answers.remove(path),
                    None => before.cloned().flatten(),
                };
                if before != Some(&now) {
                    self.heard.insert(path.clone(), now);
                    moved.extend(self.asked.get(path).into_iter().flatten().cloned());
                }
            }
        }
        moved
    }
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
        let heard = self.sources.get(&link.program)?.heard.get(&link.tail)?;
        Some(heard.as_ref())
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
            source.asked.contains_key(&link.tail) && !source.heard.contains_key(&link.tail)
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
        self.show_then(chain, links, limit, cx, of, |_, _, cx| cx.notify());
    }

    /// `show`, for a view that draws nothing by its links itself: `then` runs in place of its redraw.
    pub fn show_then<V: 'static>(
        &mut self,
        chain: &str,
        links: impl IntoIterator<Item = String>,
        limit: u64,
        cx: &mut Context<V>,
        of: Of<V, Q>,
        then: Then<V>,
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
        let mut wanted: BTreeMap<String, Asked> = BTreeMap::new();
        for link in &links {
            let Ok(led) = ducklink::Link::parse(link) else {
                continue;
            };
            let on_this_chain = Some(led.chain) == on_chain;
            if on_this_chain {
                let asked = wanted.entry(led.program).or_default();
                asked.entry(led.tail).or_default().push(link.clone());
            }
        }
        self.shown = links;
        self.sources
            .retain(|program, _| wanted.contains_key(program));
        for (program, asked) in wanted {
            let held = self.sources.remove(&program);
            let mut source = held.unwrap_or_else(|| Source::new(cx));
            match source.asked.keys().eq(asked.keys()) {
                true => source.asked = asked,
                false => {
                    source.turn_to(asked, limit);
                    let asks = source.asks.clone();
                    source._kept = Some(keep(program.clone(), limit, asks, cx, (of, then)));
                }
            }
            self.sources.insert(program, source);
        }
    }

    fn landed(&mut self, program: &str, round: Round<Q::Answer>) -> Vec<String> {
        let source = self.sources.get_mut(program);
        let moved = source.map_or_else(Vec::new, |source| source.landed(round));
        self.moved += u64::from(!moved.is_empty());
        moved
    }
}

/// Reads each page of a program's links again as an answer it was given moves, and no other.
fn keep<V: 'static, Q: Question>(
    program: String,
    limit: u64,
    asks: Asks,
    cx: &mut Context<V>,
    (of, then): (Of<V, Q>, Then<V>),
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let host = asks.host();
        let mut blocks = Blocks::default();
        loop {
            let held = this.update(cx, |view, _| {
                let source = of(view).sources.get(&program);
                source.map(Source::held)
            });
            let Ok(Some(held)) = held else {
                return;
            };
            let round = read::<Q>(&asks.begin(), &program, held, limit).await;
            let answered = !round.any(|read| !matches!(read, Read::Answered(_)));
            if !answered && asks.waits_for_a_node() {
                continue;
            }
            asks.landed(match round.interface.is_some() {
                true => Landed::Each,
                false => Landed::Refused,
            });
            let unstood = round.any(|read| matches!(read, Read::Unstood));
            let landed = this.update(cx, |view, cx| {
                let moved = of(view).landed(&program, round);
                if !moved.is_empty() {
                    then(view, moved, cx);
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

/// Reads the interface unless it stands, and with it the pages that do not.
async fn read<Q: Question>(asks: &Asks, target: &str, held: Held, limit: u64) -> Round<Q::Answer> {
    let known = held.interface.filter(|(_, given)| asks.stands(given));
    let is_known = known.is_some();
    let known = match known {
        Some(known) => Ok(known),
        None => {
            let given = Given::default();
            let host = asks.reading_into(&given).host();
            let interface = schema::read_for(&host, target, Q::QUERY).await;
            interface.map(|interface| (interface, given))
        }
    };
    let (interface, given) = match known {
        Ok(known) => known,
        Err(unread) => {
            let of_a_page = |at| {
                let read = match unread {
                    Unread::Refused(_) | Unread::NoCode => Read::Unstood,
                    _ => Read::Refused,
                };
                (at, None, read)
            };
            return Round {
                interface: None,
                pages: (0..held.pages.len()).map(of_a_page).collect(),
            };
        }
    };
    let stands = |page: &Page| {
        let given = page.given.as_ref().filter(|_| is_known);
        given.is_some_and(|given| asks.stands(given))
    };
    let pages = held.pages.into_iter().enumerate();
    let moved = pages.filter(|(_, page)| !stands(page));
    let each = moved.map(|(at, page)| {
        let (given, interface) = (Given::default(), &interface);
        let host = asks.reading_into(&given).host();
        async move {
            let read = read_page::<Q>(&host, target, interface, &page.paths, limit).await;
            (at, Some(given), read)
        }
    });
    let pages = join_all(each).await;
    Round {
        interface: Some((interface, given)),
        pages,
    }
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
        let reply = match schema::ask_listing(host, target, interface, &query).await {
            Ok(reply) => reply,
            Err(Unanswered::Unfit(_)) => return Read::Answered(BTreeMap::new()),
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
    let interface = schema::read_for(host, &link.program, Q::QUERY).await.ok()?;
    let paths = [link.tail.clone()];
    match read_page::<Q>(host, &link.program, &interface, &paths, 1).await {
        Read::Answered(mut answers) => answers.remove(&link.tail),
        Read::Refused | Read::Unstood => None,
    }
}

pub async fn of_paths<Q: Question>(
    host: &Host,
    program: &str,
    paths: &[Path],
) -> BTreeMap<Path, Q::Answer> {
    let Ok(interface) = schema::read_for(host, program, Q::QUERY).await else {
        return BTreeMap::new();
    };
    let pages = paths.chunks(::store::LISTED as usize);
    let pages =
        pages.map(|paths| read_page::<Q>(host, program, &interface, paths, ::store::LISTED));
    let answered = join_all(pages)
        .await
        .into_iter()
        .filter_map(|read| match read {
            Read::Answered(answers) => Some(answers),
            Read::Refused | Read::Unstood => None,
        });
    answered.flatten().collect()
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
