//! What the open page tells of conversations: how each stands, the way it came, what it made and the
//! hours it ran. The page's own are read as far back as it is drawn, and the ones a row or a name is
//! drawn of only as far as that takes: of the ones it lists, what each is about and how it stands.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use harness_contract::{Asking, Place, Spot};
use resource_trait::Resource;
use store::standings::{Stage, Standing};
use view::design::Hand;
use view::labels::{Labels, Progresses, Standings};
use view::prelude::*;
use working_view::{Doing, Hold, Turns};

use crate::hours::{Hours, Rewound, hour_of, marks};
use crate::places::{Opening, is_a_room};
use crate::run::{Bearing, Depth, Run};
use crate::said::{Lines, lines};
use crate::slot::Slot;
use crate::spoken::{Ask, Given, Post, Spoken, Words};
use crate::steps::{BY_NOW, Kinds, Leg, Steps, by, gists};
use crate::told::tell;
use crate::usage::Tab;
use crate::walked::Turned;
use crate::way::{self, Moment, Walker, What, With, way};
use crate::work::Page;
use crate::{Agents, Look, Screen, log_refused};

pub(crate) const RUNS: usize = 6;
const DRAWN: usize = 12;

/// How a conversation stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum How {
    Works,
    /// On an error, and nothing asks its model again until somebody does.
    Stopped,
    AsksAgain,
    /// For this, since then.
    Waits(Hold, u64),
    Answered(Answered),
    Inactive,
    Rests,
}

impl How {
    fn of(
        standing: Option<&Standing>,
        session: Option<&agents_trait::Work>,
        turns: &Turns,
        last_time: u64,
    ) -> Option<Self> {
        use working_view::{Stands, Stood};
        let row = session.map(|row| [row]);
        let stood = Stood::sessions(standing, row.as_ref().map(|row| row.as_slice()), turns)?;
        match stood.stands {
            Stands::Working { .. } => Some(Self::Works),
            Stands::Held(hold) => Some(Self::Waits(hold, stood.since.unwrap_or(last_time))),
            Stands::Stopped => Some(Self::Inactive),
            Stands::Said { .. } => None,
        }
    }
}

/// When the ask it is told by was answered, how long that took and in how many steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Answered {
    pub at: u64,
    pub took: u64,
    pub steps: Option<u64>,
}

/// What stands under the face.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Says {
    /// The line said of the work.
    Line(Words),
    /// All of its answer, which is what the page is of.
    Answer(Words),
}

/// What the page that stands tells.
#[derive(Clone, Default, PartialEq)]
struct Follows {
    page: Vec<u64>,
    rows: Vec<u64>,
    /// The ones it says only the last answer of.
    answered: Vec<u64>,
    named: BTreeSet<u64>,
    listed: Vec<u64>,
    things: BTreeSet<String>,
    working: Vec<u64>,
    chain: String,
    keeps_rooms: Option<String>,
}

async fn opened_at(host: Host, conversations: Vec<u64>) -> Result<Vec<(u64, String)>, Error> {
    let links = host.query_all(|page| harness_contract::ask::LinksOf {
        conversations: conversations.clone(),
        page,
    });
    links.await
}

impl Follows {
    fn depths(&self) -> BTreeMap<u64, Depth> {
        let named = self.named.iter().map(|id| (*id, Depth::Words));
        let answered = self.answered.iter().map(|id| (*id, Depth::Words));
        let rows = self.rows.iter().map(|id| (*id, Depth::Row));
        let page = self.page.iter().map(|id| (*id, Depth::Page));
        named.chain(answered).chain(rows).chain(page).collect()
    }
}

pub(crate) struct State {
    pub runs: BTreeMap<u64, Run>,
    follows: Follows,
    opened_at: BTreeMap<u64, Option<String>>,
    reads_opened_at: Slot<()>,
    listed: Reread<BTreeMap<u64, agents_trait::Work>>,
    followed: BTreeMap<u64, Depth>,
    people: BTreeSet<u64>,
    pub lines: Option<Lines>,
    about: Option<String>,
    read: way::Read,
    way: Rc<Vec<Moment>>,
    shows: usize,
    reads_further_back: bool,
    pub hours: Option<Hours>,
    pub rewound: Rewound,
    unfolded: BTreeSet<String>,
    /// Whether a moment's words go on past the two lines they stand in shut, once they were laid.
    goes_on: BTreeMap<String, bool>,
    kinds: BTreeMap<(u64, u64, u64), Kinds>,
    turns: Turns,
    pub spoke: design::Moves<u64, String>,
    /// The time its days are counted from.
    pub now: u64,
    tip: u64,
    /// The links it shows the standing of.
    stand: BTreeSet<String>,
    pub labels: Labels,
    pub standings: Standings,
    pub progress: Progresses,
}

impl State {
    pub(crate) fn at(tip: u64) -> State {
        State {
            runs: BTreeMap::new(),
            follows: Follows::default(),
            opened_at: BTreeMap::new(),
            reads_opened_at: Slot::default(),
            listed: Reread::default(),
            followed: BTreeMap::new(),
            people: BTreeSet::new(),
            lines: None,
            about: None,
            read: way::Read::default(),
            way: Rc::default(),
            shows: DRAWN,
            reads_further_back: false,
            hours: None,
            rewound: Rewound::default(),
            unfolded: BTreeSet::new(),
            goes_on: BTreeMap::new(),
            kinds: BTreeMap::new(),
            turns: Turns::default(),
            spoke: design::Moves::default(),
            now: 0,
            tip,
            stand: BTreeSet::new(),
            labels: Labels::default(),
            standings: Standings::default(),
            progress: Progresses::default(),
        }
    }

    pub(crate) fn is_a_person(&self, account: u64) -> bool {
        self.people.contains(&account)
    }

    pub(crate) fn page_lead_first(&self) -> Vec<(u64, &Bearing)> {
        let page = self.follows.page.iter();
        let page = page.filter_map(|id| Some((*id, self.runs.get(id)?.bears()?)));
        let mut page: Vec<(u64, &Bearing)> = page.collect();
        page.sort_by_key(|(id, bearing)| {
            let newest_first = u64::MAX - bearing.row.last_time;
            (!self.is_at_work(*id), newest_first)
        });
        page
    }

    pub(crate) fn lead(&self) -> Option<(u64, &Bearing)> {
        self.page_lead_first().into_iter().next()
    }

    pub(crate) fn page_ids(&self) -> &[u64] {
        &self.follows.page
    }

    pub(crate) fn rows(&self) -> &[u64] {
        &self.follows.rows
    }

    pub(crate) fn draws_its_rows(&self) -> bool {
        let rows = self.rows();
        let is_any_read = rows.iter().any(|id| self.bears(*id).is_some());
        is_any_read && self.refusal(rows).is_none()
    }

    pub(crate) fn reads_its_rows(&self) -> bool {
        let rows = self.rows();
        let is_awaited = !rows.is_empty() && self.refusal(rows).is_none();
        is_awaited && !self.draws_its_rows()
    }

    pub(crate) fn bears(&self, conversation: u64) -> Option<&Bearing> {
        self.runs.get(&conversation)?.bears()
    }

    fn told(&self) -> impl Iterator<Item = (u64, &Run)> {
        let page = self.follows.page.iter();
        page.filter_map(|id| Some((*id, self.runs.get(id)?)))
    }

    pub(crate) fn about(&self) -> Option<&String> {
        self.about.as_ref()
    }

    pub(crate) fn ask(&self, conversation: u64) -> Option<&Ask> {
        let run = self.runs.get(&conversation)?;
        run.ask(|account| self.is_a_person(account))
    }

    fn answered(&self, conversation: u64) -> Option<(&Ask, &Post)> {
        let ask = self.ask(conversation)?;
        Some((ask, self.runs.get(&conversation)?.answer(ask)?))
    }

    pub(crate) fn answer_since_last_asked(&self, conversation: u64) -> Option<&Words> {
        match self.runs.get(&conversation)?.spoken.last()? {
            Spoken::Posted(post) => Some(&post.words),
            Spoken::Asked(_) => None,
        }
    }

    pub(crate) fn how(&self, conversation: u64) -> How {
        let Some(bearing) = self.bears(conversation) else {
            return How::Rests;
        };
        match &bearing.failed {
            _ if self.is_at_work(conversation) => return How::Works,
            Some(_) if bearing.asks_again_by_itself => return How::AsksAgain,
            Some(_) => return How::Stopped,
            None => {}
        }
        let standing = bearing
            .link
            .as_ref()
            .and_then(|link| self.standings.answer(link));
        if let Some(how) = How::of(
            standing,
            bearing.session.as_ref(),
            &self.turns,
            bearing.row.last_time,
        ) {
            return how;
        }
        let Some((ask, answer)) = self.answered(conversation) else {
            return How::Rests;
        };
        let steps = &self.runs[&conversation].steps;
        let leg = steps.leg(conversation, ask.time, answer.time);
        How::Answered(Answered {
            at: answer.time,
            took: answer.time.saturating_sub(ask.time),
            steps: leg.map(|leg| leg.steps),
        })
    }

    pub(crate) fn listed_how(
        &self,
        standing: Option<&Standing>,
        conversation: u64,
        last_time: u64,
    ) -> Option<How> {
        let listed = self
            .listed
            .ready()
            .filter(|_| self.listed.refused().is_none());
        let session = listed.and_then(|rows| rows.get(&conversation));
        How::of(standing, session, &self.turns, last_time)
    }

    pub(crate) fn rewound_to(&self) -> Option<u64> {
        let hours = self.hours.as_ref()?;
        let hour = self.rewound.read(hours)?;
        Some(hours.begins(hour + 1) - 1)
    }

    fn line_by(&self, until: Option<u64>) -> Option<&Moment> {
        let mut way = self.way.iter().rev();
        way.find(|moment| {
            let is_past = until.is_none_or(|until| moment.time <= until);
            is_past && matches!(moment.what, What::Line(_))
        })
    }

    pub(crate) fn said_under_the_face(&self) -> Option<(Says, Option<&Moment>)> {
        self.said_by(self.rewound_to())
    }

    pub(crate) fn said_by(&self, until: Option<u64>) -> Option<(Says, Option<&Moment>)> {
        if let Some(moment) = self.line_by(until) {
            let words = moment.words().next()?.clone();
            return Some((Says::Line(words), Some(moment)));
        }
        if until.is_some() {
            return None;
        }
        let progress = self.about().and_then(|link| self.progress.answer(link));
        let line = progress.map(|progress| progress.line.trim());
        if let Some(line) = line.filter(|line| !line.is_empty()) {
            return Some((Says::Line(Words::of(line)), None));
        }
        let (lead, _) = self.lead()?;
        let How::Answered(answered) = self.how(lead) else {
            return None;
        };
        let answer = self.way.iter().rev().find(|moment| {
            let is_its = moment.conversation == Some(lead) && moment.time == answered.at;
            is_its && matches!(moment.what, What::Posted { .. })
        });
        let words = self.answered(lead)?.1.words.clone();
        Some((Says::Answer(words), answer))
    }

    pub(crate) fn asked_on_top(&self) -> Option<(u64, &Ask)> {
        let (lead, _) = self.lead().filter(|_| self.about.is_none())?;
        Some((lead, self.ask(lead)?))
    }

    pub(crate) fn before_that(&self) -> (Vec<&Moment>, bool) {
        let (floor, until) = (self.unread_before(), self.rewound_to());
        let said = self
            .said_under_the_face()
            .and_then(|(_, moment)| Some(moment?.key.clone()));
        let on_top = self.asked_on_top();
        let on_top = on_top.map(|(conversation, ask)| format!("{conversation}-{}", ask.key));
        let mut before = self.way.iter().rev().filter(|moment| {
            let is_past = until.is_none_or(|until| moment.time <= until);
            let key = Some(&moment.key);
            let is_elsewhere = key == said.as_ref() || key == on_top.as_ref();
            is_past && !is_elsewhere && moment.time >= floor
        });
        let drawn = before.by_ref().take(self.shows).collect();
        let more = before.next().is_some() || floor > 0;
        (drawn, more)
    }

    fn unread_before(&self) -> u64 {
        let said = self.told().filter_map(|(_, run)| run.unread_before());
        let lines = self.lines.as_ref().filter(|lines| lines.goes_on());
        let line = lines.and_then(|lines| lines.rows().last());
        said.chain(line.map(|line| line.time)).max().unwrap_or(0)
    }

    pub(crate) fn reads_earlier(&self) -> bool {
        self.reads_further_back
    }

    pub(crate) fn is_unread(&self) -> bool {
        let is_read = |id: &u64| self.runs.get(id).is_some_and(Run::is_read);
        let lines = self.lines.as_ref();
        let reads_lines = lines.is_some_and(|lines| lines.is_loading());
        !self.follows.page.iter().all(is_read) || reads_lines
    }

    pub(crate) fn is_to_come(&self) -> bool {
        self.told().any(|(_, run)| run.is_to_come())
    }

    pub(crate) fn refusal(&self, wanted: &[u64]) -> Option<&Error> {
        let mut unread = wanted.iter().filter_map(|id| self.runs.get(id));
        unread.find_map(|run| run.refusal().filter(|_| !run.is_told()))
    }

    pub(crate) fn is_to_be_named(&self, conversation: u64) -> bool {
        !(self.runs.get(&conversation)).is_some_and(Run::knows_its_asks)
    }

    pub(crate) fn is_answer_to_come(&self, conversation: u64) -> bool {
        !(self.runs.get(&conversation)).is_some_and(Run::knows_its_answer)
    }

    /// What gave each conversation that is called by it its work.
    pub(crate) fn given(&self) -> BTreeMap<u64, Given> {
        let named = self.follows.named.iter();
        let given = named.filter_map(|id| {
            let run = self.runs.get(id)?;
            let given = run.asked.iter().rev().find_map(|said| match said {
                Spoken::Asked(ask) => Given::of(ask),
                Spoken::Posted(_) => None,
            });
            Some((*id, given?))
        });
        given.collect()
    }

    pub(crate) fn made_between(&self, from: u64, to: u64) -> Vec<String> {
        let mut every: Vec<(u64, &String)> = Vec::new();
        for (_, run) in self.told() {
            let made = run.made.iter().map(|made| (made.time, &made.links));
            let posted = run.spoken.iter().filter_map(|said| match said {
                Spoken::Posted(post) => Some((post.time, &*post.words.bare)),
                Spoken::Asked(_) => None,
            });
            let each = made
                .chain(posted)
                .filter(|(time, _)| (from..=to).contains(time));
            every.extend(each.flat_map(|(time, links)| links.iter().map(move |link| (time, link))));
        }
        every.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
        let mut told = BTreeSet::new();
        let things = every.into_iter().map(|(_, link)| link);
        let things = things.filter(|link| self.is_a_thing(link) && told.insert((*link).clone()));
        things.cloned().collect()
    }

    fn is_a_thing(&self, link: &str) -> bool {
        let Ok(link) = ducklink::Link::parse(link) else {
            return false;
        };
        let is_here = self.follows.chain.parse::<ducklink::ChainId>().ok() == Some(link.chain);
        let of_a_room = self.follows.keeps_rooms.as_ref() == Some(&link.program);
        let is_a_message = of_a_room && !link.tail.is_empty();
        let about = self.about().map(String::as_str);
        let about = about.and_then(|about| ducklink::Link::parse(about).ok());
        let is_the_work = about.is_some_and(|about| {
            about.program == link.program && link.tail.starts_with(&about.tail)
        });
        is_here && !is_a_message && !is_the_work
    }

    pub(crate) fn made_shown(&self) -> Vec<String> {
        let answered = match (self.said_under_the_face(), self.lead()) {
            (Some((Says::Answer(_), _)), Some((lead, _))) => self.answered(lead),
            _ => None,
        };
        match answered {
            Some((ask, answer)) => self.made_between(ask.time, answer.time),
            None => self.made_between(0, BY_NOW),
        }
    }

    pub(crate) fn led_by(&self, moment: &Moment) -> Option<(u64, Leg)> {
        let run = self.runs.get(&moment.conversation?)?;
        moment.led_by(&run.steps)
    }

    pub(crate) fn steps_so_far(&self) -> Option<Leg> {
        let is_silent = self.said_under_the_face().is_none() && self.rewound_to().is_none();
        let (lead, _) = self
            .lead()
            .filter(|(id, _)| self.is_at_work(*id) && is_silent)?;
        let since = self.ask(lead)?.time;
        let leg = self.runs.get(&lead)?.steps.leg(lead, since, BY_NOW)?;
        (leg.steps > 0).then_some(leg)
    }

    pub(crate) fn is_unfolded(&self, moment: &Moment) -> bool {
        self.unfolded.contains(&moment.key)
    }

    pub(crate) fn goes_on(&self, moment: &Moment) -> Option<bool> {
        self.goes_on.get(&moment.key).copied()
    }

    pub(crate) fn kinds(&self, leg: &Leg) -> Option<&Kinds> {
        self.kinds.get(&leg.span())
    }

    fn follow(&mut self, follows: Follows, cx: &mut Context<Self>) {
        if self.follows == follows {
            return;
        }
        let is_another_page = self.follows.page != follows.page;
        let is_another_list = self.follows.listed != follows.listed;
        let wanted = follows.depths();
        self.follows = follows;
        for (id, run) in &mut self.runs {
            let is_let_go = self.followed.contains_key(id) && !wanted.contains_key(id);
            if is_let_go {
                run.rests();
            }
        }
        for (conversation, depth) in &wanted {
            let run = self.runs.entry(*conversation).or_default();
            if self.followed.get(conversation) != Some(depth) {
                run.follows(*conversation, *depth, cx);
            }
        }
        self.followed = wanted;
        if is_another_list {
            self.read_what_they_were_opened_at(cx);
            self.listed = Reread::default();
            self.read_listed(cx);
        }
        if is_another_page {
            (self.hours, self.lines, self.about) = (None, None, None);
            self.read.clear();
            self.begins_another_page();
        }
        self.tell_the_way();
        self.read_what_is_missing(cx);
        cx.notify();
    }

    fn read_listed(&mut self, cx: &mut Context<Self>) {
        if self.follows.listed.is_empty() {
            return;
        }
        let ids = self.follows.listed.clone();
        cx.reread(
            self,
            |record| &mut record.listed,
            move |_, reading| {
                let host = reading.host();
                async move { crate::read::open_sessions(&host, &ids).await }
            },
            Self::read_listed,
        );
    }

    fn read_what_they_were_opened_at(&mut self, cx: &mut Context<Self>) {
        self.reads_opened_at = Slot::default();
        let listed = self.follows.listed.iter().copied();
        let unread: Vec<u64> = listed
            .filter(|id| !self.opened_at.contains_key(id))
            .collect();
        if unread.is_empty() {
            return;
        }
        let read = opened_at(cx.host(), unread.clone());
        self.reads_opened_at.follows = Some(cx.land(read, move |record, read, cx| {
            match &read {
                Ok(links) => {
                    record.opened_at.extend(unread.iter().map(|id| (*id, None)));
                    let links = links.iter().cloned();
                    record
                        .opened_at
                        .extend(links.map(|(id, link)| (id, Some(link))));
                }
                Err(refusal) => {
                    log_refused(&cx.host(), "what the conversations are about", refusal);
                }
            }
            record.reads_opened_at.follows = None;
            record.reads_opened_at.land(read.map(|_| ()));
            record.read_what_is_missing(cx);
            cx.notify();
        }));
    }

    pub(crate) fn is_at_work(&self, conversation: u64) -> bool {
        self.follows.working.contains(&conversation)
    }

    pub(crate) fn thing_of(&self, conversation: u64) -> Option<&String> {
        self.opened_at.get(&conversation)?.as_ref()
    }

    fn begins_another_page(&mut self) {
        (self.shows, self.reads_further_back) = (DRAWN, false);
        self.unfolded.clear();
        self.goes_on.clear();
        self.kinds.clear();
        self.rewound.let_go();
    }

    pub(crate) fn bears_anew(
        &mut self,
        conversation: u64,
        read: Result<Option<Bearing>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(run) = self.runs.get_mut(&conversation) else {
            return;
        };
        let was_there = run.bears().is_some();
        if !run.bearing.land(read) {
            return;
        }
        run.steps.now = run.bears().and_then(|bearing| bearing.by_now);
        if !was_there {
            self.tell_the_way();
        }
        self.read_what_is_missing(cx);
        cx.notify();
    }

    pub(crate) fn retold(&mut self, cx: &mut Context<Self>) {
        self.runs.values_mut().for_each(Run::tells);
        self.tell_the_way();
        self.read_what_is_missing(cx);
        cx.notify();
    }

    fn are_people(&mut self, people: BTreeSet<u64>, cx: &mut Context<Self>) {
        if self.people != people {
            self.people = people;
            self.tell_the_way();
            self.read_what_is_missing(cx);
            cx.notify();
        }
    }

    fn speakers(&self) -> BTreeSet<u64> {
        let runs = self.followed.keys().filter_map(|id| self.runs.get(id));
        let said = runs.flat_map(|run| run.spoken.iter().chain(&run.asked));
        said.flat_map(Spoken::accounts).collect()
    }

    fn tell_the_way(&mut self) {
        let page = self.follows.page.iter();
        let walkers = page.filter_map(|id| {
            let run = self.runs.get(id)?;
            Some(Walker {
                conversation: *id,
                agent: run.bears()?.row.agent,
                spoken: &run.spoken,
            })
        });
        let walkers: Vec<Walker> = walkers.collect();
        let lines = self.lines.as_ref().map_or(&[][..], |lines| lines.rows());
        self.way = way(&walkers, lines, &self.people, &mut self.read);
    }

    fn read_what_is_missing(&mut self, cx: &mut Context<Self>) {
        self.follow_lines(cx);
        self.count_the_hours();
        self.follow_asks(cx);
        self.read_further_back(cx);
        self.read_steps(cx);
        self.read_kinds(cx);
        let of: fn(&mut Self) -> &mut Turns = |record| &mut record.turns;
        let working = self.follows.working.clone();
        working_view::follow(self, of, Self::doings, working, cx);
        self.follow_the_day(cx);
        self.name_links(cx);
    }

    fn follow_lines(&mut self, cx: &mut Context<Self>) {
        let about = self.told().find_map(|(_, run)| run.bears()?.link.clone());
        if self.about != about {
            self.lines = about.clone().map(|link| lines(link, cx));
            self.about = about;
        }
    }

    fn last_hour(&self) -> Option<(u64, bool)> {
        let page = self.page_lead_first();
        let works = page.iter().any(|(id, _)| self.is_at_work(*id));
        if works {
            return Some((hour_of(self.tip), true));
        }
        let moved = page.iter().map(|(_, bearing)| bearing.row.last_time);
        Some((hour_of(moved.max()?), false))
    }

    fn count_the_hours(&mut self) {
        let Some((last, goes_on)) = self.last_hour() else {
            return;
        };
        let runs: Vec<&Run> = self.told().map(|(_, run)| run).collect();
        let is_counted = |run: &&Run| marks(last).all(|time| run.steps.at(time).is_some());
        if !runs.iter().all(is_counted) {
            return;
        }
        let steps: Vec<&Steps> = runs.iter().map(|run| &run.steps).collect();
        let asked = runs.iter().flat_map(|run| &run.asked);
        let people = |account| self.people.contains(&account);
        self.hours = Hours::of(last, goes_on, &steps, asked, people);
    }

    fn follow_asks(&mut self, cx: &mut Context<Self>) {
        let since = self.hours.as_ref().map(|hours| hours.from);
        for (conversation, depth) in self.followed.clone() {
            let Some(run) = self.runs.get_mut(&conversation) else {
                continue;
            };
            let is_the_page = depth == Depth::Page;
            let is_named = self.follows.named.contains(&conversation);
            let is_of_no_thing = run.bears().is_some_and(|bearing| bearing.link.is_none());
            let is_asked = is_the_page || is_named || is_of_no_thing;
            if is_asked {
                let since = since.filter(|_| is_the_page);
                run.follows_asks(conversation, since.unwrap_or(BY_NOW), cx);
            }
        }
    }

    fn read_further_back(&mut self, cx: &mut Context<Self>) {
        let floor = self.unread_before();
        let is_rewound_past = self.rewound_to().is_some_and(|until| until < floor);
        let is_short = self.reads_further_back && self.before_that().0.len() < self.shows;
        self.reads_further_back = is_short && floor > 0;
        let reads_back = floor > 0 && (is_rewound_past || is_short);
        if !reads_back {
            return;
        }
        for conversation in &self.follows.page {
            let run = self.runs.get_mut(conversation);
            let run = run.filter(|run| run.unread_before() == Some(floor));
            if let Some(said) = run.and_then(|run| run.said.as_mut()) {
                match said.refused() {
                    Some(_) => self.reads_further_back = false,
                    None => said.more(cx),
                }
            }
        }
        let lines = self.lines.as_mut().filter(|lines| lines.goes_on());
        let lines =
            lines.filter(|lines| lines.rows().last().is_some_and(|line| line.time == floor));
        if let Some(lines) = lines {
            match lines.refused() {
                Some(_) => self.reads_further_back = false,
                None => lines.more(cx),
            }
        }
    }

    fn times_to_count_at(&self) -> BTreeMap<u64, BTreeSet<u64>> {
        let marks: BTreeSet<u64> = match self.last_hour() {
            Some((last, _)) => marks(last).collect(),
            None => BTreeSet::new(),
        };
        let mut times: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for (conversation, _) in self.told() {
            let mut of_it = marks.clone();
            of_it.extend(self.ask(conversation).map(|ask| ask.time));
            of_it.extend(self.answered(conversation).map(|(_, answer)| answer.time));
            times.insert(conversation, of_it);
        }
        for moment in self.before_that().0 {
            let of_it = moment.conversation.and_then(|id| times.get_mut(&id));
            if let Some(of_it) = of_it {
                of_it.extend(moment.times());
            }
        }
        times
    }

    fn read_steps(&mut self, cx: &mut Context<Self>) {
        for (conversation, times) in self.times_to_count_at() {
            let Some(run) = self.runs.get_mut(&conversation) else {
                continue;
            };
            let missing = run.steps.missing(&times);
            if missing.is_empty() {
                continue;
            }
            let read = by(cx.host(), conversation, missing.clone());
            run.steps.read(cx.land(read, move |record, read, cx| {
                if let Err(refusal) = &read {
                    log_refused(&cx.host(), "a conversation's steps", refusal);
                }
                if let Some(run) = record.runs.get_mut(&conversation) {
                    run.steps.land(&missing, read);
                }
                record.read_what_is_missing(cx);
                cx.notify();
            }));
        }
    }

    fn unfolded_legs(&self) -> Vec<Leg> {
        let before = self.before_that().0.into_iter();
        let unfolded = before.filter(|moment| self.is_unfolded(moment));
        let unfolded = unfolded.filter_map(|moment| Some(self.led_by(moment)?.1));
        unfolded.chain(self.steps_so_far()).collect()
    }

    fn read_kinds(&mut self, cx: &mut Context<Self>) {
        for leg in self.unfolded_legs() {
            let span = leg.span();
            let kinds = self.kinds.entry(span);
            let kinds = kinds.or_insert_with(|| Kinds::after(leg.after));
            let Some(frames) = kinds.missing(leg.to) else {
                continue;
            };
            let read = gists(cx.host(), leg.conversation, frames);
            kinds.read(cx.land(read, move |record, read, cx| {
                if let Some(kinds) = record.kinds.get_mut(&span) {
                    kinds.land(frames.1, read);
                }
                record.read_kinds(cx);
                cx.notify();
            }));
        }
    }

    fn links(&self) -> impl Iterator<Item = &String> {
        let rows = self.follows.rows.iter();
        let rows = rows.filter_map(|id| self.bears(*id)?.link.as_ref());
        let listed = self.follows.listed.iter();
        let listed = listed.filter_map(|id| self.thing_of(*id));
        let drawn = self.about.iter().chain(rows).chain(listed);
        drawn.chain(&self.follows.things)
    }

    /// Asks each program what the page shows of its links.
    fn name_links(&mut self, cx: &mut Context<Self>) {
        let of_things: BTreeSet<String> = self.links().cloned().collect();
        let mut stand = of_things.clone();
        stand.extend(self.made_shown());
        let mut named = stand.clone();
        let answers = self.follows.answered.iter().chain(&self.follows.rows);
        let answers = answers.filter_map(|id| self.answer_since_last_asked(*id));
        let asks = self.follows.page.iter().filter_map(|id| self.ask(*id));
        let answers = answers.chain(asks.map(|ask| &ask.words));
        named.extend(answers.flat_map(|words| words.bare.iter().cloned()));
        if let Some((Says::Line(words) | Says::Answer(words), _)) = self.said_under_the_face() {
            named.extend(words.bare.iter().cloned());
        }
        for moment in self.before_that().0 {
            named.extend(moment.words().flat_map(|words| words.bare.iter().cloned()));
            named.extend(self.room_of(&moment.what));
        }
        self.stand = stand.clone();
        let labels: fn(&mut Self) -> &mut Labels = |record| &mut record.labels;
        let standings: fn(&mut Self) -> &mut Standings = |record| &mut record.standings;
        let progress: fn(&mut Self) -> &mut Progresses = |record| &mut record.progress;
        let chain = &self.follows.chain;
        let (names, stands) = (named.len() as u64, stand.len() as u64);
        let things = of_things.len() as u64;
        self.labels.show(chain, named, names, cx, labels);
        self.standings.show(chain, stand, stands, cx, standings);
        self.progress.show(chain, of_things, things, cx, progress);
    }

    fn room_of(&self, what: &What) -> Option<String> {
        match what {
            What::Posted { at, .. } => self.room(&at.as_ref()?.resource()),
            What::Among {
                with: With::At(at), ..
            } => self.room(at.as_ref()?),
            _ => None,
        }
    }

    fn room(&self, at: &Resource) -> Option<String> {
        let rooms = self.follows.keeps_rooms.as_deref();
        let rooms = rooms.filter(|_| is_a_room(at));
        Opening::room(rooms, &at.id, None)?.link(&self.follows.chain)
    }

    pub(crate) fn room_name(&self, at: &Resource) -> Option<&str> {
        self.labels.label(&self.room(at)?)
    }

    pub(crate) fn holds(&self) -> impl Iterator<Item = Hold> {
        let standings = self.stand.iter();
        let standings = standings.filter_map(|link| self.standings.answer(link));
        let of_things = standings.filter_map(|standing| match &standing.stage {
            Stage::Waiting { on } => Some(Hold::by(on)),
            Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. } => None,
        });
        let drawn = self.follows.page.iter().chain(&self.follows.rows);
        let of_the_work = drawn.filter_map(|id| match self.how(*id) {
            How::Waits(hold, _) => Some(hold),
            _ => None,
        });
        let listed = self
            .listed
            .ready()
            .into_iter()
            .flat_map(|open| open.values());
        let holds = listed.filter_map(|row| row.waits_on.as_ref().map(Hold::by));
        of_things.chain(of_the_work).chain(holds)
    }

    pub(crate) fn last_asked_at(&self) -> Option<&Spot> {
        self.ask(self.lead()?.0)?.at.as_ref()
    }

    pub(crate) fn last_said_to(&self, person: u64) -> Option<&Place> {
        let mut way = self.way.iter().rev();
        way.find_map(|moment| match &moment.what {
            What::Posted { to, at, .. } if *to == Some(person) => at.as_ref(),
            _ => None,
        })
    }

    fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        let turns_the_hour = hour_of(self.tip) != hour_of(tip);
        self.tip = tip;
        match turns_the_hour {
            true => self.read_what_is_missing(cx),
            false => self.follow_the_day(cx),
        }
    }

    fn follow_the_day(&mut self, cx: &mut Context<Self>) {
        if design::day(self.now) == design::day(self.tip) {
            return;
        }
        self.now = self.tip;
        let says_a_time = self.followed.keys().any(|id| self.bears(*id).is_some());
        if says_a_time {
            cx.notify();
        }
    }

    pub(crate) fn read_refused(&mut self, cx: &mut Context<Self>) {
        for (conversation, depth) in &self.followed {
            let run = self.runs.get_mut(conversation);
            if let Some(run) = run.filter(|run| run.refusal().is_some()) {
                run.follows(*conversation, *depth, cx);
            }
        }
        self.runs.values_mut().for_each(|run| run.steps.rest());
        self.kinds.values_mut().for_each(Kinds::rest);
        let lines = self.lines.as_mut();
        if let Some(lines) = lines.filter(|lines| lines.failed().is_some()) {
            lines.reread(cx);
        }
        if self.reads_opened_at.refused.is_some() {
            self.read_what_they_were_opened_at(cx);
        }
        if self
            .listed
            .refused()
            .or_else(|| self.listed.failed())
            .is_some()
        {
            self.listed = Reread::default();
            self.read_listed(cx);
        }
        self.read_what_is_missing(cx);
    }

    fn show_earlier(&mut self, cx: &mut Context<Self>) {
        (self.shows, self.reads_further_back) = (self.before_that().0.len() + DRAWN, true);
        self.read_what_is_missing(cx);
        cx.notify();
    }

    fn unfold(&mut self, moment: String, cx: &mut Context<Self>) {
        if !self.unfolded.remove(&moment) {
            self.unfolded.insert(moment);
        }
        self.read_kinds(cx);
        cx.notify();
    }

    fn is_laid(&mut self, moment: String, goes_on: bool, cx: &mut Context<Self>) {
        if self.goes_on.insert(moment, goes_on) != Some(goes_on) {
            cx.notify();
        }
    }

    fn hand_on_the_hours(&mut self, hand: Hand, cx: &mut Context<Self>) {
        let hours = self.hours.as_ref();
        if hours.is_some_and(|hours| self.rewound.heard(hand, hours)) {
            self.read_what_is_missing(cx);
            cx.notify();
        }
    }

    fn back_to_now(&mut self, cx: &mut Context<Self>) {
        self.rewound.let_go();
        self.read_what_is_missing(cx);
        cx.notify();
    }

    fn doings(&self) -> Vec<(String, Option<harness_contract::ToolKind>)> {
        let working = self.follows.working.iter();
        let doings = working.map(|asked| self.doing(*asked));
        doings.map(|doing| (doing.act(), doing.kind())).collect()
    }

    pub(crate) fn doing(&self, conversation: u64) -> Doing {
        self.turns.doing_at_work(conversation)
    }

    pub(crate) fn runs_a_tool(&self, conversation: u64) -> bool {
        match self.bears(conversation).map(|bearing| bearing.row.asking) {
            Some(Asking::Idle) => {
                let now = self.turns.of(conversation);
                now.is_some_and(|now| now.turn.is_some())
            }
            asking => asking == Some(Asking::Running),
        }
    }
}

impl Agents {
    fn rows_of(&self, agent: u64) -> Vec<u64> {
        let work = self.work();
        let rows = work.recorded(self.look);
        let is_quiet = rows.is_empty() && work.opened.ready().is_some();
        if !is_quiet {
            return rows;
        }
        let roll = self.roll();
        let card = roll.roster.ready().and_then(|roster| roster.card(agent));
        let newest = card.and_then(|card| card.newest.as_ref());
        newest.map(|said| said.thread.id).into_iter().collect()
    }

    pub(crate) fn has_shelves(&self) -> bool {
        self.look == Look::Work && !self.work().shows.shelves.is_empty()
    }

    fn follow_the_agent(&self, agent: u64, follows: &mut Follows) {
        match self.usage().tab {
            Tab::Conversations => {
                let detail = self.detail();
                let threads = detail.data.ready().into_iter();
                let listed = threads.flat_map(|detail| &detail.threads);
                follows.listed = listed.map(|thread| thread.id).collect();
            }
            Tab::Record if self.has_shelves() => {
                let work = self.work();
                (follows.things, follows.working) = work.drawn_things();
                follows.answered = work.finished();
            }
            Tab::Record => follows.rows = self.rows_of(agent),
            Tab::Metrics | Tab::Calls | Tab::Setup => {}
        }
    }

    fn those_at_work(&self, follows: &Follows) -> Vec<u64> {
        let roll = self.roll();
        let shown = follows.page.iter().chain(&follows.rows);
        let shown = shown.chain(&follows.listed).copied();
        shown.filter(|id| roll.is_at_work(*id)).collect()
    }

    pub(crate) fn settle_record(&mut self, cx: &mut Context<Self>) {
        let mut follows = Follows {
            chain: self.chain.clone(),
            keeps_rooms: self.keeps_rooms.program().map(str::to_owned),
            named: self.work().called_by_their_asks(),
            ..Follows::default()
        };
        match (self.work_page(), self.screen) {
            (Some(Page::Subject(_)), _) => follows.page = self.work().recorded(self.look),
            (_, Screen::Thread(conversation) | Screen::Usage(conversation)) => {
                follows.page = vec![conversation];
            }
            (_, Screen::Agent(agent)) if self.has_record(agent) => {
                self.follow_the_agent(agent, &mut follows)
            }
            (Some(Page::Everyones), _) => follows.answered = self.work().finished(),
            (Some(Page::Agents(_)) | None, _) => {}
        }
        let works = self.those_at_work(&follows);
        follows.working.extend(works);
        tell(&self.record, cx, |record, cx| record.follow(follows, cx));
        self.settle_people(cx);
    }

    pub(crate) fn settle_people(&mut self, cx: &mut Context<Self>) {
        let speakers = self.record().speakers().into_iter();
        let names = self.accounts.names();
        let people = speakers.filter(|account| crate::work::is_a_person(*account, names));
        let people = people.collect();
        tell(&self.record, cx, |record, cx| record.are_people(people, cx));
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

    pub(crate) fn unfold_moment(&mut self, moment: String, cx: &mut Context<Self>) {
        tell(&self.record, cx, |record, cx| record.unfold(moment, cx));
    }

    pub(crate) fn moment_is_laid(&mut self, moment: String, goes_on: bool, cx: &mut Context<Self>) {
        tell(&self.record, cx, |record, cx| {
            record.is_laid(moment, goes_on, cx)
        });
    }

    pub(crate) fn hand_on_the_hours(&mut self, hand: Hand, cx: &mut Context<Self>) {
        tell(&self.record, cx, |record, cx| {
            record.hand_on_the_hours(hand, cx)
        });
    }

    pub(crate) fn back_to_now(&mut self, cx: &mut Context<Self>) {
        self.keys.owe(Turned::To(crate::hours::UNDER_HAND.into()));
        tell(&self.record, cx, State::back_to_now);
    }
}
