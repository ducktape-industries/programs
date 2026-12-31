//! What each program says of its own duck:// links a view shows: their labels (`store::labels`), how
//! the things they name stand (`store::standings`), how far along they are (`store::progress`), what
//! they say at a glance (`store::glance`) and which thing each belongs to (`store::things`). A program
//! labels its things; its view names itself and the screens it offers (`screens`), so a link to the app
//! or to one of those reads by that name, and no program is asked for it. What nothing names reads as
//! where it leads, which is this file's own and never a label.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use borsh_json::Interface;
use futures::future::{join, join_all};
use serde::de::DeserializeOwned;

use crate::asks::{Asks, Blocks, Given, Landed, is_stale};
use crate::each::paged;
use crate::schema::{self, Unanswered, Unread};
use crate::screens::Screens;
use crate::{App, Context, Host, Task};

type Path = Vec<String>;

pub type Of<V, Q = Named> = fn(&mut V) -> &mut Links<Q>;

pub type Labels = Links<Named>;

pub type Standings = Links<Stands>;

pub type Progresses = Links<Goes>;

pub type Glances = Links<Says>;

pub type Things = Links<Belongs>;

/// One question every program answers of its own links, a page at a time.
pub trait Question: 'static {
    type Answer: Clone + PartialEq + DeserializeOwned + 'static;

    const QUERY: &'static str;

    /// Whether it asks what a link is called: the program's view says that of itself and of its
    /// screens, so its screens are read beside the answers, and none is heard of an empty path.
    const IS_A_NAME: bool = false;
}

/// What a link reads as: `link_previews`.
pub enum Named {}

impl Question for Named {
    type Answer = String;

    const QUERY: &'static str = ::store::labels::QUERY;

    const IS_A_NAME: bool = true;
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

/// The thing a link belongs to, as a line of a list shows it to the reader: `link_things`.
pub enum Belongs {}

impl Question for Belongs {
    type Answer = ::store::things::Thing;

    const QUERY: &'static str = ::store::things::QUERY;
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

/// What a program was heard to say of a path: nothing of it, too, or that it only refused so far.
#[derive(Clone, PartialEq)]
enum Heard<T> {
    Said(Option<T>),
    Refused,
}

/// The links asked of one program, by the path each leads to there.
type Asked = BTreeMap<Path, Vec<String>>;

type Known = (Rc<Interface>, Given);

/// The screens of a program's view, none where it has no view.
type Offered = (Option<Rc<Screens>>, Given);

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

    fn of(asked: &Asked, limit: usize, held: Vec<Page>) -> Vec<Page> {
        let paths = asked.keys().cloned().collect();
        paged(&paths, limit, held, |page| &page.paths, Page::unread)
    }
}

/// What a read goes over: the program's interface and screens as last read, and every page of its links.
struct Held {
    interface: Option<Known>,
    offered: Option<Offered>,
    pages: Vec<Page>,
}

/// The pages a read that is over read, each by its place, with the answers it was given.
type Pages<T> = Vec<(usize, Option<Given>, Read<T>)>;

/// What a read that is over gave.
struct Round<T> {
    interface: Option<Known>,
    /// Whether the screens were wanted and could not be read. They are asked for again at the
    /// program's next block, and the names last read stay until then.
    misses_its_screens: bool,
    offered: Option<Offered>,
    pages: Pages<T>,
}

impl<T> Round<T> {
    fn is_answered(&self) -> bool {
        let mut pages = self.pages.iter();
        let is_answered = pages.all(|(_, _, read)| matches!(read, Read::Answered(_)));
        is_answered & !self.misses_its_screens
    }

    fn is_unstood(&self) -> bool {
        let mut pages = self.pages.iter();
        let is_unstood = pages.any(|(_, _, read)| matches!(read, Read::Unstood));
        is_unstood | self.misses_its_screens
    }
}

struct Source<T> {
    asked: Asked,
    heard: BTreeMap<Path, Heard<T>>,
    asks: Asks,
    interface: Option<Known>,
    offered: Option<Offered>,
    screens: Option<Rc<Screens>>,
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
            offered: None,
            screens: None,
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
            offered: self.offered.clone(),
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
                    Some(answers) => Heard::Said(answers.remove(path)),
                    None => before.cloned().unwrap_or(Heard::Refused),
                };
                if before != Some(&now) {
                    self.heard.insert(path.clone(), now);
                    moved.extend(self.asked.get(path).into_iter().flatten().cloned());
                }
            }
        }
        let screens = round.offered.as_ref().map(|(screens, _)| screens.clone());
        self.offered = round.offered;
        match screens {
            Some(screens) if screens != self.screens => {
                self.screens = screens;
                self.asked.values().flatten().cloned().collect()
            }
            _ => moved,
        }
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

    /// What a link's card is titled: its label, else what the program's view calls the screen, else the
    /// file its path ends in, else the app that opens it. None while its label is on its way.
    pub fn title<'a>(&'a self, link: &'a str) -> Option<Cow<'a, str>> {
        (!self.is_coming(link)).then(|| self.called(link))
    }

    /// What a card says under its title: the app that opens the link and where in it, without what the
    /// title says already, else what that app is for.
    pub fn under(&self, link: &str) -> String {
        match self.led(link) {
            Some(led) => led.under(&self.called(link)),
            None => link.to_owned(),
        }
    }

    pub fn shown(&self, link: &str) -> String {
        match self.label(link) {
            Some(label) => label.to_owned(),
            None => self.place(link),
        }
    }

    /// Where a link leads: the screen it opens by its name, else the app and where in it.
    pub fn place(&self, link: &str) -> String {
        match self.led(link) {
            Some(led) => led.place(),
            None => link.to_owned(),
        }
    }

    fn called<'a>(&'a self, link: &'a str) -> Cow<'a, str> {
        match (self.label(link), self.led(link)) {
            (Some(label), _) => Cow::Borrowed(label),
            (None, Some(led)) => Cow::Owned(led.called()),
            (None, None) => Cow::Borrowed(link),
        }
    }

    fn led(&self, link: &str) -> Option<Led<'_>> {
        let led = Led::on(&self.chain, link)?;
        let source = self.sources.get(&led.link.program);
        let screens = source.filter(|_| !led.is_elsewhere);
        Some(Led {
            screens: screens.and_then(|source| source.screens.as_deref()),
            ..led
        })
    }
}

/// Where a link leads, read on `chain`: what a link reads as until its program has named it.
pub fn place(chain: &str, link: &str) -> String {
    match Led::on(chain, link) {
        Some(led) => led.place(),
        None => link.to_owned(),
    }
}

/// The first step of a path that spells an address outside the network, one slash in place of two.
const OF_THE_WEB: &str = "https:";

/// Where a link leads, by what the view of its program calls itself and its screens, or by the program's
/// own name where no view was read: another network's never is. A link whose path spells an address of the
/// web leads there, whichever program keeps it.
struct Led<'a> {
    link: ducklink::Link,
    is_elsewhere: bool,
    screens: Option<&'a Screens>,
}

impl Led<'_> {
    fn on(chain: &str, link: &str) -> Option<Self> {
        let link = ducklink::Link::parse(link).ok()?;
        let here = chain.parse::<ducklink::ChainId>();
        Some(Led {
            is_elsewhere: here.is_ok_and(|here| here != link.chain),
            screens: None,
            link,
        })
    }

    fn app(&self) -> String {
        match self.screens {
            Some(screens) => screens.name().to_owned(),
            None => crate::design::program_called(&self.link.program),
        }
    }

    fn screen(&self) -> Option<&str> {
        self.screens?.place(&self.link.tail)
    }

    fn called(&self) -> String {
        let last = self.link.tail.last().map(String::as_str);
        let file = last.filter(|part| is_a_files_name(part));
        let named = self.screen().or(file).map(str::to_owned);
        let address = || self.address().map(|address| self.within(address));
        named.or_else(address).unwrap_or_else(|| self.app())
    }

    /// The address outside the network that a path spells: a site and where in it.
    fn address(&self) -> Option<&[String]> {
        let (first, address) = self.link.tail.split_first()?;
        (first == OF_THE_WEB && !address.is_empty()).then_some(address)
    }

    fn place(&self) -> String {
        match (self.screen(), self.address()) {
            (Some(screen), _) => self.said([screen]),
            (None, Some(address)) => self.said([&self.within(address)]),
            (None, None) => self.said([&self.app(), &self.within(&self.link.tail)]),
        }
    }

    fn under(&self, title: &str) -> String {
        if let Some(address) = self.address() {
            return match self.within(unsaid(address, title)).as_str() {
                "" => self.said([&address[0]]),
                within => self.said([within]),
            };
        }
        let app = self.app();
        let within = match self.screen() {
            Some(_) => String::new(),
            None => self.within(unsaid(&self.link.tail, title)),
        };
        let said = match title == app {
            true => self.said([&within]),
            false => self.said([&app, &within]),
        };
        let about = self.screens.and_then(Screens::about);
        match (said.is_empty(), about) {
            (false, _) => said,
            (true, Some(about)) => about.to_owned(),
            (true, None) => app,
        }
    }

    /// The path as a person reads it: without an id something made up, and nothing where it only repeats
    /// the app's name.
    fn within(&self, path: &[String]) -> String {
        let told = path.iter().map(String::as_str);
        let is_made_up = |part: &str| crate::design::is_made_up(part.trim_start_matches('#'));
        let told = told.filter(|part| !is_made_up(part));
        let told = told.collect::<Vec<_>>().join("/");
        let is_the_app = match self.screens {
            Some(screens) => told.eq_ignore_ascii_case(screens.name_in_english()),
            None => told.eq_ignore_ascii_case(crate::design::program_name(&self.link.program)),
        };
        match is_the_app {
            true => String::new(),
            false => told,
        }
    }

    /// The parts that say something, after the network they are on where that is another.
    fn said<const N: usize>(&self, parts: [&str; N]) -> String {
        let network = self.is_elsewhere.then_some(&*self.link.chain.label);
        let parts = network.into_iter().chain(parts);
        let said: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
        said.join(" · ")
    }
}

/// Whether a part of a path is the name of a file, which people know the file by.
fn is_a_files_name(part: &str) -> bool {
    let named = part.rsplit_once('.');
    named.is_some_and(|(name, kind)| {
        let is_kind = kind.bytes().all(|byte| byte.is_ascii_alphanumeric());
        !name.is_empty() & !kind.is_empty() & is_kind
    })
}

/// A link's path without the end of it that is its title, or that its title says before a ` · `.
fn unsaid<'a>(path: &'a [String], title: &str) -> &'a [String] {
    let is_said = |from: &usize| {
        let after = title.strip_prefix(&path[*from..].join("/"));
        after.is_some_and(|after| after.is_empty() | after.starts_with(" · "))
    };
    let said_from = (0..path.len()).find(is_said);
    &path[..said_from.unwrap_or(path.len())]
}

impl<Q: Question> Links<Q> {
    pub fn answer(&self, link: &str) -> Option<&Q::Answer> {
        self.said(link).flatten()
    }

    /// What its program said of `link`, nothing too. None while no question about it was answered.
    pub fn said(&self, link: &str) -> Option<Option<&Q::Answer>> {
        match self.of_link(link)? {
            Heard::Said(answer) => Some(answer),
            Heard::Refused => None,
        }
    }

    /// `said`, with nothing said too where its program only refused so far.
    pub fn heard(&self, link: &str) -> Option<Option<&Q::Answer>> {
        match self.of_link(link)? {
            Heard::Said(answer) => Some(answer),
            Heard::Refused => Some(None),
        }
    }

    fn of_link(&self, link: &str) -> Option<Heard<&Q::Answer>> {
        let on_chain = self.chain.parse::<ducklink::ChainId>().ok()?;
        let link = ducklink::Link::parse(link).ok();
        let Some(link) = link.filter(|link| link.chain == on_chain) else {
            return Some(Heard::Said(None));
        };
        let heard = self.sources.get(&link.program)?.heard.get(&link.tail)?;
        Some(match heard {
            Heard::Said(answer) => Heard::Said(answer.as_ref()),
            Heard::Refused => Heard::Refused,
        })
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
            if !round.is_answered() && asks.waits_for_a_node() {
                continue;
            }
            asks.landed(match round.interface.is_some() {
                true => Landed::Each,
                false => Landed::Refused,
            });
            let unstood = round.is_unstood();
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

async fn read<Q: Question>(asks: &Asks, target: &str, held: Held, limit: u64) -> Round<Q::Answer> {
    let Held {
        interface,
        offered,
        pages,
    } = held;
    let offered = async {
        match Q::IS_A_NAME {
            true => read_screens(asks, target, offered).await,
            false => None,
        }
    };
    let answers = read_pages::<Q>(asks, target, (interface, pages), limit);
    let (offered, (interface, pages)) = join(offered, answers).await;
    Round {
        interface,
        misses_its_screens: Q::IS_A_NAME & offered.is_none(),
        offered,
        pages,
    }
}

/// The screens of the program's view as they stand, else read; none where they could not be.
async fn read_screens(asks: &Asks, target: &str, held: Option<Offered>) -> Option<Offered> {
    let stand = held.filter(|(_, given)| asks.stands(given));
    if stand.is_some() {
        return stand;
    }
    let given = Given::default();
    let host = asks.reading_into(&given).host();
    let screens = schema::screens(&host, target).await.ok()?;
    Some((screens.map(Rc::new), given))
}

/// Reads the interface unless it stands, and with it the pages that do not.
async fn read_pages<Q: Question>(
    asks: &Asks,
    target: &str,
    (interface, pages): (Option<Known>, Vec<Page>),
    limit: u64,
) -> (Option<Known>, Pages<Q::Answer>) {
    let known = interface.filter(|(_, given)| asks.stands(given));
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
            return (None, (0..pages.len()).map(of_a_page).collect());
        }
    };
    let stands = |page: &Page| {
        let given = page.given.as_ref().filter(|_| is_known);
        given.is_some_and(|given| asks.stands(given))
    };
    let pages = pages.into_iter().enumerate();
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
    (Some((interface, given)), pages)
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
        let is_heard = |path: &Path| !(Q::IS_A_NAME & path.is_empty());
        answers.extend(
            items
                .into_iter()
                .filter(|(path, _)| is_heard(path))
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

/// What a link of the network the host is on reads as in a line of words, for a reader that keeps no
/// `Labels`: what those would say of it (`Links::shown`).
pub async fn shown(host: &Host, link: &ducklink::Link) -> String {
    if let Some(label) = of_link::<Named>(host, link).await {
        return label;
    }
    let screens = schema::screens(host, &link.program).await;
    let screens = screens.ok().flatten();
    let led = Led {
        link: link.clone(),
        is_elsewhere: false,
        screens: screens.as_ref(),
    };
    led.place()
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

#[cfg(test)]
pub(crate) mod tests;
