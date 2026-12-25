//! What an agent, or everyone at one piece of work, was asked and what came of it: the last frames of
//! the newest conversations as harness tells them (`Gists`), folded into stories, and the ones before
//! them until the ask they are for is read. The links it names are asked of their own programs.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::Open;
use conversations_contract::document::{Mentions, read};
use conversations_contract::message::Block;
use fence_view::Fences;
use harness_contract::{ActivityState, Asking, Gist, PageRequest, Place, Spot, ThreadRow};
use store::standings::Stage;
use view::accounts::Names;
use view::labels::{Labels, Progresses, Standings};
use view::prelude::*;
use working_view::story::{Asked, Stories, Story};
use working_view::{Doing, Hold, Turns};

use crate::places::Opening;
use crate::told::tell;
use crate::ui::subject::Text;
use crate::words::{Called, first_words, quoted};
use crate::work::{Page, Stands, resting};
use crate::{Agents, Look};

const WINDOW: u64 = 40;
pub(crate) const RUNS: usize = 6;
const DRAWN: usize = 12;

/// Words said, read once: their blocks and the links that stand bare in them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Words {
    text: Rc<str>,
    pub blocks: Rc<Vec<Block>>,
    pub bare: Rc<Vec<String>>,
}

impl Words {
    pub(crate) fn of(text: &str) -> Words {
        let blocks = conversations_contract::parse_message(text);
        let read = read(&blocks, &Names::default(), Mentions::NameOnly);
        Words {
            text: text.into(),
            bare: Rc::new(markdown::labels::bare_links(&read)),
            blocks: Rc::new(blocks),
        }
    }

    /// The same text is not read again.
    fn again(held: Option<&Words>, text: &str) -> Words {
        let held = held.filter(|held| &*held.text == text);
        held.cloned().unwrap_or_else(|| Words::of(text))
    }
}

/// What gave a conversation its work: the thing it was asked at, or the words it was asked in a room,
/// by whom.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Given {
    At(String),
    Said { by: u64, words: Words },
}

impl Given {
    /// What is said to a conversation begins with the names it calls.
    fn of(asked: &Asked, held: Option<&Given>) -> Option<Given> {
        let by = asked.by?;
        let at = asked.at.as_ref();
        let at_a_thing = at.filter(|spot| spot.resource.program != chat_contract::PROGRAM);
        if let Some(label) = at_a_thing.and_then(|spot| spot.label.as_ref()) {
            return Some(Given::At(label.title.clone()));
        }
        let mut said = asked.text.trim_start();
        while let Some((_, rest)) = said.strip_prefix("<@").and_then(|to| to.split_once('>')) {
            said = rest.trim_start();
        }
        let held = held.and_then(|held| match held {
            Given::Said { words, .. } => Some(words),
            Given::At(_) => None,
        });
        (!said.is_empty()).then(|| Given::Said {
            by,
            words: Words::again(held, said),
        })
    }

    pub(crate) fn title(&self, called: Called) -> String {
        match self {
            Given::At(title) => title.clone(),
            Given::Said { by, words } => {
                let said = Text::of(words, &Labels::default(), called.names);
                let said = first_words(&said.line(called.names));
                format!("{}: {}", called.name(*by), quoted(&said))
            }
        }
    }
}

/// What a story says and the links of what it made, read again only as it moves.
pub(crate) struct Said {
    until: u64,
    pub asked: Vec<Words>,
    pub answer: Option<Words>,
    links: Vec<String>,
}

impl Said {
    fn of(story: &Story, held: Option<Said>) -> Said {
        let held = held.map(|held| (held.asked, held.answer));
        let (asks, answer) = held.unwrap_or_default();
        let asked = story.asked.iter().enumerate();
        let asked = asked.map(|(at, said)| Words::again(asks.get(at), &said.text));
        Said {
            until: story.until,
            asked: asked.collect(),
            answer: (story.answer()).map(|said| Words::again(answer.as_ref(), said.text)),
            links: story.links(),
        }
    }

    fn bare(&self) -> impl Iterator<Item = &String> {
        let words = self.asked.iter().chain(&self.answer);
        words.flat_map(|words| words.bare.iter())
    }
}

/// How far an ask had got when it was last drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Went {
    pub steps: u64,
    pub live: bool,
}

/// One conversation as far back as it is read, from the frame `from` on.
#[derive(Default)]
pub(crate) struct Run {
    row: Option<ThreadRow>,
    is_read: bool,
    from: u64,
    gists: Vec<Gist>,
    stories: Stories,
    said: BTreeMap<u64, Said>,
    given: Option<Given>,
    /// How many asks it is read back to.
    asks: usize,
    refused: Option<Error>,
    /// Why the frames before `from` could not be read.
    pub lost: Option<Error>,
    follows: Option<Task<()>>,
    earlier: Option<Task<()>>,
}

impl Run {
    fn asking(&self) -> bool {
        let row = self.row.as_ref();
        row.is_some_and(|row| !row.closed && row.asking != Asking::Idle)
    }

    /// The ask of `story` stands before the first frame read.
    pub(crate) fn asks_earlier(&self, story: &Story) -> bool {
        story.asked.is_empty() && self.from > 1
    }

    fn asks_read(&self) -> usize {
        let stories = self.stories.all.iter();
        stories.filter(|story| !story.asked.is_empty()).count()
    }

    /// What gave it its work is read, or was said before `since`.
    fn is_named_since(&self, since: u64) -> bool {
        let began = self.gists.first().map(|gist| gist.time);
        self.given.is_some() || began.is_some_and(|began| began < since)
    }

    /// The frame to read back to, while an ask it should tell is not read, or what gave it its work
    /// since the time it is `named` by.
    fn reads_back_to(&self, named: Option<u64>) -> Option<u64> {
        let read = self.asks_read();
        let is_named = named.is_none_or(|since| self.is_named_since(since));
        let has_all = read >= self.asks && is_named;
        let is_done = self.from <= 1 || has_all || self.lost.is_some();
        if is_done {
            return None;
        }
        let newest_ask = self.row.as_ref().map(|row| row.last_input);
        let newest_ask = newest_ask.filter(|ask| read == 0 && (1..self.from).contains(ask));
        let as_many = WINDOW.max(self.gists.len() as u64);
        Some(newest_ask.unwrap_or_else(|| self.from.saturating_sub(as_many).max(1)))
    }

    fn land(&mut self, tail: Option<Tail>) {
        (self.is_read, self.refused, self.lost) = (true, None, None);
        let Some(Tail { row, from, gists }) = tail else {
            self.row = None;
            return;
        };
        let goes_on = from == self.stories.next;
        if !goes_on {
            self.from = from;
            self.gists.clear();
            self.stories = Stories::default();
        }
        self.stories.fold(&gists);
        self.stories.next = row.frames + 1;
        self.gists.extend(gists);
        self.row = Some(row);
        self.read_words();
    }

    fn reach_back(&mut self, from: u64, gists: Vec<Gist>) {
        let next = self.stories.next;
        self.gists.splice(..0, gists);
        self.stories = Stories::of(&self.gists);
        (self.from, self.stories.next) = (from, next);
        self.read_words();
    }

    fn read_words(&mut self) {
        let mut held = std::mem::take(&mut self.said);
        let stories = self.stories.all.iter();
        let said = stories.map(|story| {
            let said = match held.remove(&story.seq) {
                Some(held) if held.until == story.until => held,
                held => Said::of(story, held),
            };
            (story.seq, said)
        });
        self.said = said.collect();
        let given = self.given.take();
        let asked = self.stories.all.iter().rev();
        let mut asked = asked.flat_map(|story| story.asked.iter().rev());
        self.given = asked.find_map(|asked| Given::of(asked, given.as_ref()));
    }

    /// Its stories, but for one whose ask is not read yet while another follows it. What the
    /// conversation rests for is the newest ask's that has no answer yet.
    fn drawn<'a>(&'a self, rests: Option<&'a Stands>) -> impl Iterator<Item = Drawn<'a>> {
        let stories = &self.stories.all;
        let first = stories.first().filter(|_| stories.len() > 1);
        let cut = first.is_some_and(|story| self.asks_earlier(story));
        let last = stories.len().saturating_sub(1);
        let unanswered = (stories.iter()).rposition(|story| story.answered().is_none());
        let of_a_row = stories.iter().enumerate().skip(usize::from(cut));
        of_a_row.filter_map(move |(at, story)| {
            Some(Drawn {
                run: self,
                row: self.row.as_ref()?,
                story,
                said: self.said.get(&story.seq)?,
                live: self.asking() && at == last,
                rests: rests.filter(|_| Some(at) == unanswered),
            })
        })
    }
}

/// The last frames of a conversation, from the one it was read up to where that is one of them.
#[derive(Clone, PartialEq)]
struct Tail {
    row: ThreadRow,
    from: u64,
    gists: Vec<Gist>,
}

async fn tail(host: Host, thread: u64, next: u64) -> Result<Option<Tail>, Error> {
    let Some(row) = host.query(harness_contract::ask::Thread { thread }).await? else {
        return Ok(None);
    };
    let until = row.frames + 1;
    let from = until.saturating_sub(WINDOW).max(1).max(next);
    let gists = gists(&host, thread, from, until).await?;
    Ok(Some(Tail { row, from, gists }))
}

async fn window(host: &Host, thread: u64, from: u64, until: u64) -> Result<Vec<Gist>, Error> {
    let mut read: Vec<Gist> = Vec::new();
    let mut after = None;
    loop {
        let limit = Some((until - from).saturating_sub(read.len() as u64).max(1));
        let page = PageRequest { after, limit };
        let asked = harness_contract::ask::Gists { thread, from, page };
        let page = host.query(asked).await?;
        let gists = page.items.iter().filter_map(Open::read);
        read.extend(gists.filter(|gist| gist.seq < until));
        let is_whole = read.last().is_some_and(|last| last.seq + 1 == until);
        after = page.next.filter(|_| !is_whole);
        if after.is_none() {
            return Ok(read);
        }
    }
}

async fn gists(host: &Host, thread: u64, from: u64, until: u64) -> Result<Vec<Gist>, Error> {
    let windows = (from..until).step_by(WINDOW as usize);
    let windows = windows.map(|at| window(host, thread, at, until.min(at + WINDOW)));
    let read = futures::future::try_join_all(windows).await?;
    Ok(read.into_iter().flatten().collect())
}

/// What the page that stands tells.
#[derive(Default)]
struct Follows {
    /// The conversations whose asks and answers it tells, the newest first.
    recorded: Vec<u64>,
    /// The ones it says only the last answer of.
    answered: Vec<u64>,
    /// The ones that are called by what gave them their work, and since when that is looked for.
    named: BTreeSet<u64>,
    since: u64,
    /// Those of the ones it tells that rest before they are over, and how.
    resting: BTreeMap<u64, Stands>,
    chain: String,
    /// The link of the piece of work it is about, and how that stands.
    about: Option<String>,
    stands: Option<Stands>,
}

pub(crate) struct State {
    runs: BTreeMap<u64, Run>,
    followed: BTreeSet<u64>,
    /// The conversations whose asks and answers the page tells, the newest first.
    pub recorded: Vec<u64>,
    named: BTreeSet<u64>,
    since: u64,
    resting: BTreeMap<u64, Stands>,
    more: usize,
    turns: Turns,
    pub went: design::Moves<(u64, u64), Went>,
    /// The time its days are counted from.
    pub now: u64,
    tip: u64,
    chain: String,
    /// The link of the piece of work it is about, and how that stands.
    pub about: Option<String>,
    pub stands: Option<Stands>,
    /// The links it shows the standing of.
    stand: BTreeSet<String>,
    pub labels: Labels,
    pub standings: Standings,
    pub progress: Progresses,
    pub fences: Fences,
}

/// One story with the conversation it is from.
#[derive(Clone, Copy)]
pub(crate) struct Drawn<'a> {
    pub run: &'a Run,
    pub row: &'a ThreadRow,
    pub story: &'a Story,
    pub said: &'a Said,
    pub live: bool,
    /// What its conversation waits for, or why it stopped, where that is for this story.
    pub rests: Option<&'a Stands>,
}

impl State {
    pub(crate) fn at(tip: u64, cx: &mut App) -> State {
        State {
            runs: BTreeMap::new(),
            followed: BTreeSet::new(),
            recorded: Vec::new(),
            named: BTreeSet::new(),
            since: 0,
            resting: BTreeMap::new(),
            more: 0,
            turns: Turns::default(),
            went: design::Moves::default(),
            now: 0,
            tip,
            chain: String::new(),
            about: None,
            stands: None,
            stand: BTreeSet::new(),
            labels: Labels::default(),
            standings: Standings::default(),
            progress: Progresses::default(),
            fences: Fences::new(cx),
        }
    }

    fn told(&self) -> impl Iterator<Item = &Run> {
        let recorded = self.recorded.iter();
        recorded.filter_map(|conversation| self.runs.get(conversation))
    }

    fn stories(&self) -> impl Iterator<Item = Drawn<'_>> {
        let recorded = self.recorded.iter();
        let runs = recorded.filter_map(|id| Some((self.runs.get(id)?, self.resting.get(id))));
        runs.flat_map(|(run, rests)| run.drawn(rests))
    }

    /// The stories the page tells, the ones under way first, and whether there are any before them.
    pub(crate) fn drawn(&self) -> (Vec<Drawn<'_>>, bool) {
        let mut drawn: Vec<Drawn> = (self.stories())
            .filter(|drawn| drawn.live || drawn.story.came_to_anything())
            .collect();
        drawn.sort_by_key(|drawn| {
            let place = std::cmp::Reverse((drawn.row.id, drawn.story.seq));
            match drawn.live {
                true => (0, 0, place),
                false => (1, u64::MAX - drawn.story.over(), place),
            }
        });
        let rows = DRAWN + self.more;
        let more = drawn.len() > rows || self.told().any(|run| run.from > 1);
        drawn.truncate(rows);
        (drawn, more)
    }

    /// Where the newest ask was said.
    pub(crate) fn asked_at(&self) -> Option<&Spot> {
        let newest = self.drawn().0.into_iter().next()?;
        newest.story.asked.last()?.at.as_ref()
    }

    /// The asks before the ones it opened on are being read.
    pub(crate) fn reads_earlier(&self) -> bool {
        self.more > 0 && self.told().any(|run| run.earlier.is_some())
    }

    fn is_read(&self, conversation: &u64) -> bool {
        let run = self.runs.get(conversation);
        run.is_some_and(|run| run.is_read)
    }

    pub(crate) fn unread(&self) -> bool {
        !self.recorded.iter().all(|id| self.is_read(id))
    }

    pub(crate) fn refusal(&self, wanted: &[u64]) -> Option<&Error> {
        let mut unread = wanted.iter().filter(|id| !self.is_read(id));
        unread.find_map(|id| self.runs.get(id)?.refused.as_ref())
    }

    pub(crate) fn answer(&self, conversation: u64) -> Option<&Words> {
        let run = self.runs.get(&conversation)?;
        let last = run.stories.all.last()?;
        run.said.get(&last.seq)?.answer.as_ref()
    }

    /// What gave each conversation that is called by it its work.
    pub(crate) fn given(&self) -> BTreeMap<u64, Given> {
        let named = self.named.iter();
        let given = named.filter_map(|id| Some((*id, self.runs.get(id)?.given.clone()?)));
        given.collect()
    }

    /// The things `said` made: its links here, but for the work itself and for what was only said.
    pub(crate) fn made<'a>(&'a self, said: &'a Said) -> impl Iterator<Item = &'a String> {
        let here = self.chain.parse::<ducklink::ChainId>().ok();
        let about = self.about.as_deref();
        let about = about.and_then(|about| ducklink::Link::parse(about).ok());
        said.links.iter().filter(move |link| {
            let Ok(link) = ducklink::Link::parse(link) else {
                return false;
            };
            let is_a_message = link.program == chat_contract::PROGRAM;
            let is_the_work = about.as_ref().is_some_and(|about| {
                about.program == link.program && link.tail.starts_with(about.tail.as_slice())
            });
            here.as_ref() == Some(&link.chain) && !is_a_message && !is_the_work
        })
    }

    fn rest(&mut self, wanted: &BTreeSet<u64>) {
        self.followed.retain(|id| wanted.contains(id));
        for (id, run) in &mut self.runs {
            if !wanted.contains(id) {
                (run.follows, run.earlier) = (None, None);
            }
        }
    }

    fn follow(&mut self, follows: Follows, cx: &mut Context<Self>) {
        let Follows {
            recorded,
            answered,
            named,
            since,
            resting,
            chain,
            about,
            stands,
        } = follows;
        let told = recorded.iter().chain(&answered);
        let wanted: BTreeSet<u64> = told.chain(&named).copied().collect();
        let tells_the_same = self.recorded == recorded && self.about == about;
        let stands_the_same = self.resting == resting && self.stands == stands;
        if !(tells_the_same && stands_the_same) {
            cx.notify();
        }
        (self.recorded, self.about, self.chain) = (recorded, about, chain);
        (self.resting, self.stands) = (resting, stands);
        (self.named, self.since) = (named, since);
        if !self.followed.is_subset(&wanted) {
            self.rest(&wanted);
        }
        for conversation in wanted {
            if self.followed.insert(conversation) {
                self.read(conversation, cx);
            }
        }
        self.moved(cx);
    }

    fn read(&mut self, conversation: u64, cx: &mut Context<Self>) {
        let run = self.runs.entry(conversation).or_default();
        run.follows = Some(cx.keep(
            move |record: &mut Self, reading| {
                let run = record.runs.get(&conversation);
                let next = run.map_or(0, |run| run.stories.next);
                tail(reading.host(), conversation, next)
            },
            move |record, read, cx| record.landed(conversation, read, cx),
        ));
    }

    fn landed(
        &mut self,
        conversation: u64,
        read: Result<Option<Tail>, Error>,
        cx: &mut Context<Self>,
    ) {
        let run = self.runs.entry(conversation).or_default();
        match read {
            Ok(tail) => run.land(tail),
            Err(refusal) => run.refused = Some(refusal),
        }
        cx.notify();
        self.moved(cx);
    }

    fn read_back(&mut self, cx: &mut Context<Self>) {
        for conversation in &self.recorded {
            let run = self.runs.entry(*conversation).or_default();
            run.asks = run.asks.max(1);
        }
        let told: BTreeSet<u64> = self.recorded.iter().chain(&self.named).copied().collect();
        for conversation in told {
            let named = self.named.contains(&conversation).then_some(self.since);
            let run = self.runs.entry(conversation).or_default();
            let from = run.reads_back_to(named).filter(|_| run.earlier.is_none());
            let Some(from) = from else {
                continue;
            };
            let (host, until) = (cx.host(), run.from);
            let earlier = async move { gists(&host, conversation, from, until).await };
            run.earlier = Some(cx.land(earlier, move |record, read, cx| {
                record.reached_back(conversation, from..until, read, cx);
            }));
        }
    }

    fn reached_back(
        &mut self,
        conversation: u64,
        frames: std::ops::Range<u64>,
        read: Result<Vec<Gist>, Error>,
        cx: &mut Context<Self>,
    ) {
        let run = self.runs.entry(conversation).or_default();
        run.earlier = None;
        match read {
            Ok(gists) if run.from == frames.end => run.reach_back(frames.start, gists),
            Ok(_) => {}
            Err(refusal) => run.lost = Some(refusal),
        }
        cx.notify();
        self.moved(cx);
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.read_back(cx);
        let of: fn(&mut Self) -> &mut Turns = |record| &mut record.turns;
        let working = self.working();
        working_view::follow(self, of, Self::doings, working, cx);
        self.age(cx);
        self.name_links(cx);
    }

    /// Asks each program what the page shows of its links.
    fn name_links(&mut self, cx: &mut Context<Self>) {
        let answers = (self.followed.iter()).filter_map(|id| {
            let run = self.runs.get(id)?;
            run.said.get(&run.stories.all.last()?.seq)
        });
        let mut named: BTreeSet<String> = answers.flat_map(Said::bare).cloned().collect();
        let mut stand: BTreeSet<String> = self.about.iter().cloned().collect();
        for Drawn { story, said, .. } in self.drawn().0 {
            named.extend(said.bare().cloned());
            named.extend(story.answer().and_then(|answer| self.room(answer.at?)));
            stand.extend(self.made(said).cloned());
        }
        named.extend(stand.iter().cloned());
        named.extend(
            self.now_said()
                .iter()
                .flat_map(|now| now.bare.iter().cloned()),
        );
        self.stand = stand.clone();
        let labels: fn(&mut Self) -> &mut Labels = |record| &mut record.labels;
        let standings: fn(&mut Self) -> &mut Standings = |record| &mut record.standings;
        let progress: fn(&mut Self) -> &mut Progresses = |record| &mut record.progress;
        let (chain, about) = (&self.chain, self.about.clone());
        let (names, stands) = (named.len() as u64, stand.len() as u64);
        self.labels.show(chain, named, names, cx, labels);
        self.standings.show(chain, stand, stands, cx, standings);
        self.progress.show(chain, about, 1, cx, progress);
    }

    fn room(&self, place: &Place) -> Option<String> {
        let (Place::Channel { channel } | Place::Thread { channel, .. }) = place else {
            return None;
        };
        Opening::room(channel, None).link(&self.chain)
    }

    /// What a room its answers were posted in is called.
    pub(crate) fn room_name(&self, place: &Place) -> Option<&str> {
        self.labels.label(&self.room(place)?)
    }

    /// The line the piece of work says of itself now.
    pub(crate) fn now_said(&self) -> Option<Words> {
        let progress = self.progress.answer(self.about.as_ref()?)?;
        let is_said = !progress.line.trim().is_empty();
        is_said.then(|| Words::of(&progress.line))
    }

    pub(crate) fn holds(&self) -> impl Iterator<Item = Hold> {
        let standings = self.stand.iter();
        let standings = standings.filter_map(|link| self.standings.answer(link));
        let of_things = standings.filter_map(|standing| match &standing.stage {
            Stage::Waiting { on } => Some(Hold::by(on)),
            Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. } => None,
        });
        let of_the_work = self.resting.values().chain(&self.stands);
        let of_the_work = of_the_work.filter_map(|stands| match stands {
            Stands::Held(hold) => Some(hold.clone()),
            _ => None,
        });
        of_things.chain(of_the_work)
    }

    fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.tip = tip;
        self.age(cx);
    }

    /// A time reads otherwise only as the day turns, and only the stories say one.
    fn age(&mut self, cx: &mut Context<Self>) {
        let is_the_day = design::day(self.now) == design::day(self.tip);
        if is_the_day {
            return;
        }
        self.now = self.tip;
        if !self.drawn().0.is_empty() {
            cx.notify();
        }
    }

    pub(crate) fn read_refused(&mut self, cx: &mut Context<Self>) {
        let refused = self.runs.iter().filter(|(_, run)| run.refused.is_some());
        let refused: Vec<u64> = refused.map(|(id, _)| *id).collect();
        for conversation in refused {
            if self.followed.contains(&conversation) {
                self.read(conversation, cx);
            }
        }
        self.runs.values_mut().for_each(|run| run.lost = None);
        self.read_back(cx);
    }

    /// Another page: it opens on as many rows as any does.
    pub(crate) fn turned(&mut self, cx: &mut Context<Self>) {
        self.runs.values_mut().for_each(|run| run.asks = 0);
        if std::mem::take(&mut self.more) > 0 {
            cx.notify();
        }
    }

    fn show_earlier(&mut self, cx: &mut Context<Self>) {
        self.more += DRAWN;
        for conversation in &self.recorded {
            if let Some(run) = self.runs.get_mut(conversation) {
                run.asks = run.asks_read() + 1;
            }
        }
        self.moved(cx);
        cx.notify();
    }

    fn working(&self) -> Vec<u64> {
        let working = self.told().filter(|run| run.asking());
        let working = working.filter_map(|run| run.row.as_ref());
        working.map(|row| row.id).collect()
    }

    fn doings(&self) -> Vec<(String, Option<harness_contract::ToolKind>)> {
        let working = self.working().into_iter();
        let doings = working.map(|asked| self.doing(asked));
        doings.map(|doing| (doing.act(), doing.kind())).collect()
    }

    pub(crate) fn doing(&self, conversation: u64) -> Doing {
        let turn = self.turns.of(conversation);
        let state = match turn {
            Some(_) => ActivityState::Tools,
            None => ActivityState::Preparing,
        };
        Doing::of(&state, turn)
    }
}

impl Agents {
    /// The conversations the page tells, and how those that rest before they are over do. An agent
    /// nobody asked in the last day tells its newest.
    fn recorded(&self, page: &Page) -> (Vec<u64>, BTreeMap<u64, Stands>) {
        let work = self.work();
        let recorded = work.recorded(self.look);
        let newest = match page {
            Page::Agents(agent) if recorded.is_empty() && self.look == Look::Activity => *agent,
            _ => return (recorded, work.resting(self.look)),
        };
        if work.opened.ready().is_none() {
            return (recorded, BTreeMap::new());
        }
        let roll = self.roll();
        let card = roll.roster.ready().and_then(|roster| roster.card(newest));
        let spoken = card.and_then(|card| Some((card, card.newest.as_ref()?.thread.id)));
        let Some((card, newest)) = spoken else {
            return (recorded, BTreeMap::new());
        };
        let rests = resting(card, newest);
        let rests = rests.map(|stands| (newest, stands)).into_iter().collect();
        (vec![newest], rests)
    }

    pub(crate) fn settle_record(&mut self, cx: &mut Context<Self>) {
        let page = self.work_page();
        let mut follows = Follows {
            chain: self.chain.clone(),
            ..Follows::default()
        };
        if let Some(page) = &page {
            (follows.recorded, follows.resting) = self.recorded(page);
        }
        match page {
            None => {}
            Some(Page::Subject(_)) => {
                follows.about = self.subject_named().and_then(|named| named.link);
                follows.stands = self.work().opened_stands().cloned();
            }
            Some(Page::Everyones | Page::Agents(_)) => follows.answered = self.work().finished(),
        }
        (follows.named, follows.since) = self.work().called_by_their_asks();
        tell(&self.record, cx, |record, cx| record.follow(follows, cx));
    }

    /// Tells the work what its conversations are called by, as that is read.
    pub(crate) fn settle_given(&mut self, cx: &mut Context<Self>) {
        let given = self.record().given();
        tell(self.work_shown(), cx, |work, cx| work.is_given(given, cx));
    }

    pub(crate) fn record_ticked(&mut self, cx: &mut Context<Self>) {
        let tip = self.now;
        tell(&self.record, cx, |record, cx| record.ticked(tip, cx));
    }

    pub(crate) fn record_again(&mut self, cx: &mut Context<Self>) {
        tell(&self.record, cx, State::read_refused);
    }

    pub(crate) fn record_earlier(&mut self, cx: &mut Context<Self>) {
        tell(&self.record, cx, State::show_earlier);
    }
}

#[cfg(test)]
mod tests {
    use conversations_contract::{Label, Resource};
    use harness_contract::{Asked as Said, GistTold, Principal, Spot};

    use super::*;

    const EDDY: u64 = 18;

    fn said(text: &str) -> Said {
        Said {
            by: Principal::Account(EDDY),
            name: None,
            at: None,
            text: text.to_owned(),
            answered_at: Vec::new(),
        }
    }

    fn at(program: &str, title: &str, text: &str) -> Said {
        let spot = Spot {
            resource: Resource {
                program: program.to_owned(),
                kind: "any".to_owned(),
                id: "7".to_owned(),
            },
            post: None,
            label: Some(Label {
                path: Vec::new(),
                title: title.to_owned(),
            }),
        };
        Said {
            at: Some(spot),
            ..said(text)
        }
    }

    fn asks(asked: Vec<Said>, from: u64) -> Vec<Gist> {
        let gists = asked.into_iter().zip(from..).map(|(asked, seq)| Gist {
            seq,
            time: seq,
            told: vec![Open::of(&GistTold::Asked(asked))],
        });
        gists.collect()
    }

    fn given(asked: Vec<Said>) -> Option<Given> {
        let mut run = Run::default();
        run.reach_back(1, asks(asked, 1));
        run.given
    }

    fn in_words(text: &str) -> Option<Given> {
        Some(Given::Said {
            by: EDDY,
            words: Words::of(text),
        })
    }

    #[test]
    fn work_is_given_by_the_newest_ask_at_a_thing_or_in_its_own_words() {
        let at_a_task = at("example/task", "Move the ledger", "<@21> go on");
        let ledger = Some(Given::At("Move the ledger".to_owned()));
        assert_eq!(given(vec![said("Is it out?"), at_a_task]), ledger);
        let in_a_room = at(chat_contract::PROGRAM, "general", "<@21> <@39>  Is it out?");
        assert_eq!(given(vec![in_a_room]), in_words("Is it out?"));
        let only_called = vec![said("Is it out?"), said("<@21>")];
        assert_eq!(given(only_called), in_words("Is it out?"));
    }

    #[test]
    fn words_that_were_read_are_not_read_again_as_the_work_goes_on() {
        let read = |run: &Run| {
            let Some(Given::Said { words: given, .. }) = &run.given else {
                panic!("asked in words");
            };
            let first = run.said.values().next().unwrap();
            [given.blocks.clone(), first.asked[0].blocks.clone()]
        };
        let mut run = Run::default();
        run.reach_back(1, asks(vec![said("Is it out?")], 1));
        let before = read(&run);
        run.stories.fold(&asks(vec![said("<@21>")], 2));
        run.read_words();
        for (before, after) in before.iter().zip(&read(&run)) {
            assert!(Rc::ptr_eq(before, after));
        }
    }

    #[test]
    fn the_first_words_end_at_a_sentence_and_not_inside_a_number() {
        let asked = "The timeout is 0.8 s now. Why?\nLook at it.";
        assert_eq!(first_words(asked), "The timeout is 0.8 s now.");
        assert_eq!(first_words("Is v1.2.3 out"), "Is v1.2.3 out");
    }
}
