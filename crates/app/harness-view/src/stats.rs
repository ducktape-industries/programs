//! The Stats page as an entity: what it is told of the view (`Read`), the hours it tells and those it
//! measures them against, the prices while they are asked for, the agent opened with what its tokens
//! went to, and the conversations whose model asks go unanswered now with their rooms.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{FinalError, ModelPrice, Place, Wake};
use identity_contract::Standing;
use serde::{Deserialize, Serialize};
use view::design::{Hand, HandOver, Presses, Rows, Stand};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Stateful};

use crate::pieces::{self, Pieces};
use crate::read::Rooms;
use crate::tokens::{
    self, Before, DAYS_OF_A_WEEK, HOUR, ModelNames, Range, Span, Unit, Used, Usual, days, of_day,
    sums, whole,
};
use crate::told::{Told, read_of, tell};
use crate::usage::{self, Tab};
use crate::walked::{List, Walked};
use crate::words::{failing_words, place_label};
use crate::work::{About, MORE, Stands};
use crate::{Agents, Look, Screen};

pub(crate) const ROUTE: &str = "stats";

const PIECES: usize = 5;
const PIECES_UNDER_A_FINGER: usize = 4;

/// A conversation whose model asks go unanswered, with its agent and the room it was opened in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Failing {
    pub agent: u64,
    pub channel: Option<String>,
    pub error: FinalError,
    pub goes_on: bool,
}

impl Failing {
    pub(crate) fn stands(&self) -> Stands {
        let reason = self.error.text.clone();
        match self.goes_on {
            true => Stands::Again(reason),
            false => Stands::Failing(reason),
        }
    }

    pub(crate) fn place(&self) -> Option<Place> {
        Place::at(self.channel.as_deref()?, None).ok()
    }
}

/// One that stopped until someone moves it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stopped {
    pub conversation: u64,
    pub title: String,
    pub why: String,
}

/// All the page is told of what the view read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Read {
    pub chain: String,
    pub agents: BTreeMap<u64, (String, Wearer)>,
    /// What is stopped, once it is read.
    pub stopped: Option<Vec<Stopped>>,
    /// It is a tab beside Work, which says why those stopped: this page only counts them.
    pub beside_work: bool,
}

/// What a press on the page asks of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Wants {
    Usage(u64),
    Conversation(u64),
    Work,
}

/// Whose tokens are unfolded: whoever used the most as the page is first read, until one is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Opened {
    #[default]
    NotYet,
    One(u64),
    Nobody,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    pub range: Range,
    pub priced: bool,
    #[serde(skip)]
    pub read: Read,
    #[serde(skip)]
    rooms: Rooms,
    #[serde(skip)]
    walked: Told<Walked>,
    /// The hour under way, while the page shows.
    #[serde(skip)]
    hour: Option<u64>,
    #[serde(skip)]
    pub used: Reread<Used>,
    #[serde(skip)]
    before: Reread<Before>,
    #[serde(skip)]
    pub prices: Reread<Vec<ModelPrice>>,
    #[serde(skip)]
    a_model_used_has_a_price: Option<bool>,
    #[serde(skip)]
    names: Reread<ModelNames>,
    #[serde(skip)]
    named: BTreeSet<String>,
    #[serde(skip)]
    pub pieces: Reread<Pieces>,
    #[serde(skip)]
    asked: Option<pieces::Asked>,
    #[serde(skip)]
    more: usize,
    #[serde(skip)]
    opened: Opened,
    #[serde(skip)]
    over: Option<Span>,
    #[serde(skip)]
    kept: Option<Span>,
    #[serde(skip)]
    pub columns: HandOver,
    #[serde(skip)]
    pub map: [HandOver; DAYS_OF_A_WEEK],
    #[serde(skip)]
    pub shows_prices: bool,
}

impl EventEmitter<Wants> for State {}

impl State {
    /// What its reader picked, with nothing of what one network answered.
    pub(crate) fn as_picked(&self) -> State {
        State {
            range: self.range,
            priced: self.priced,
            ..State::default()
        }
    }

    pub(crate) fn begins(&mut self, rooms: Rooms, walked: Entity<Walked>) {
        self.rooms = rooms;
        self.walked = Some(walked);
    }

    /// One of the page's lists as one Tab stop, where its reader stands kept with the view's others.
    pub(crate) fn walks(
        &self,
        list: List,
        label: &'static str,
        held: Vec<Presses>,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Rows) {
        let stand = read_of(&self.walked).stand(list);
        let moved = cx.processor(move |stats: &mut Self, stand: Stand, _, cx| {
            tell(&stats.walked, cx, |walked, cx| {
                walked.moved(list, stand, cx)
            });
        });
        list.made(label, &stand, held, moved)
    }

    /// Whether the page, where it is the one that shows, draws this list of it.
    pub(crate) fn draws(&self, list: List) -> bool {
        let used = self.shown();
        match list {
            List::Usage => used.is_some_and(|used| !used.rows.is_empty()),
            List::Failing => {
                let stopped = self.read.stopped.as_ref().filter(|_| used.is_some());
                !self.read.beside_work && stopped.is_some_and(|stopped| !stopped.is_empty())
            }
            List::Prices => {
                let is_priced = self.unit() == Unit::Dollars;
                self.shows_prices && is_priced && used.is_some_and(|used| !used.rows.is_empty())
            }
            _ => false,
        }
    }

    pub(crate) fn told(&mut self, read: Read, cx: &mut Context<Self>) {
        if self.read != read {
            self.read = read;
            self.follow_the_opened(cx);
            cx.notify();
        }
    }

    /// The page reads the hours up to the one under way, and rests while it does not show.
    pub(crate) fn follow(&mut self, hour: Option<u64>, cx: &mut Context<Self>) {
        if self.hour == hour {
            return;
        }
        self.hour = hour;
        match hour {
            Some(_) => self.read(cx),
            None => self.rest(),
        }
    }

    fn rest(&mut self) {
        self.used.rest();
        self.before.rest();
        self.prices.rest();
        self.names.rest();
        self.named = BTreeSet::new();
        self.pieces.rest();
        self.asked = None;
        self.lets_go_of_the_hand();
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.hour.is_none() {
            return;
        }
        self.read_used(cx);
        self.read_before(cx);
        self.read_prices(cx);
        if !self.named.is_empty() {
            self.read_names(cx);
        }
        self.read_pieces(cx);
    }

    fn read_used(&mut self, cx: &mut Context<Self>) {
        let Some(hour) = self.hour else {
            return;
        };
        let (range, span) = (self.range, self.range.span(hour));
        cx.reread_then(
            self,
            |stats| &mut stats.used,
            move |_, reading| tokens::used(reading.host(), range, span),
            Self::read_used,
            Self::landed,
        );
    }

    fn read_before(&mut self, cx: &mut Context<Self>) {
        let Some(hour) = self.hour else {
            return;
        };
        let (range, span) = (self.range, self.range.span(hour));
        cx.reread(
            self,
            |stats| &mut stats.before,
            move |_, reading| tokens::before(reading.host(), range, span),
            Self::read_before,
        );
    }

    fn read_prices(&mut self, cx: &mut Context<Self>) {
        if self.hour.is_none() {
            return;
        }
        cx.reread_then(
            self,
            |stats| &mut stats.prices,
            |_, reading| tokens::prices(reading.host()),
            Self::read_prices,
            Self::landed,
        );
    }

    fn read_names(&mut self, cx: &mut Context<Self>) {
        let providers: Vec<String> = self.named.iter().cloned().collect();
        cx.reread(
            self,
            |stats| &mut stats.names,
            move |_, reading| tokens::model_names(reading.host(), providers),
            Self::read_names,
        );
    }

    pub(crate) fn read_pieces(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.asked.clone() else {
            return;
        };
        cx.reread(
            self,
            |stats| &mut stats.pieces,
            move |stats, reading| pieces::pieces(reading.host(), stats.rooms.clone(), asked),
            Self::read_pieces,
        );
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let read = self.shown().zip(self.prices.ready());
        let one_has = read.map(|(used, prices)| {
            !prices.is_empty() && !whole(&used.rows, used.span, prices).has_no_price()
        });
        self.a_model_used_has_a_price = one_has.or(self.a_model_used_has_a_price);
        if self.opened == Opened::NotYet
            && let Some(agent) = self.whoever_used_the_most()
        {
            self.opened = Opened::One(agent);
        }
        let rows = self.shown().into_iter().flat_map(|used| &used.rows);
        let providers: BTreeSet<String> = rows.filter_map(|row| row.provider.clone()).collect();
        if !providers.is_subset(&self.named) {
            self.named.extend(providers);
            self.read_names(cx);
        }
        self.follow_the_opened(cx);
    }

    /// What the opened agent's tokens went to is asked for the hours that are kept, never for each
    /// hour a hand goes over.
    fn follow_the_opened(&mut self, cx: &mut Context<Self>) {
        let asked = self.asks_of_the_opened(cx.touch());
        if self.asked == asked || self.hour.is_none() {
            return;
        }
        self.asked = asked;
        let Some(asked) = &self.asked else {
            return self.pieces.rest();
        };
        let stood = self.pieces.set_aside().take();
        if stood
            .ready()
            .is_some_and(|pieces| pieces.agent == asked.agent)
        {
            *self.pieces = stood;
        }
        self.read_pieces(cx);
    }

    fn asks_of_the_opened(&self, touch: bool) -> Option<pieces::Asked> {
        let used = self.shown()?;
        let first = match touch {
            true => PIECES_UNDER_A_FINGER,
            false => PIECES,
        };
        Some(pieces::Asked {
            chain: self.read.chain.clone(),
            agent: self.opened()?,
            span: self.held().unwrap_or(used.span),
            latest: used.span.to - HOUR,
            unit: self.unit(),
            prices: self.prices().to_vec(),
            first: first + self.more,
        })
    }

    /// The hours read for the range picked: those of the other are not shown for it.
    pub(crate) fn shown(&self) -> Option<&Used> {
        self.used.ready().filter(|used| used.range == self.range)
    }

    pub(crate) fn is_counted(&self) -> bool {
        if self.shown().is_none() {
            return self.used.failed().is_some();
        }
        self.asked.is_none() || self.are_pieces_told() || self.pieces_refused().is_some()
    }

    fn are_pieces_told(&self) -> bool {
        let told = self.pieces.ready();
        let told = told.map(|pieces| (pieces.agent, pieces.span, pieces.unit));
        let asked = self.asked.as_ref();
        told.is_some() & (told == asked.map(|asked| (asked.agent, asked.span, asked.unit)))
    }

    pub(crate) fn pieces_refused(&self) -> Option<&Error> {
        let refused = self.pieces.failed().or(self.pieces.refused());
        refused.filter(|_| !self.are_pieces_told())
    }

    pub(crate) fn prices(&self) -> &[ModelPrice] {
        let prices = self.prices.ready();
        let prices = prices.filter(|_| self.unit() == Unit::Dollars);
        prices.map(Vec::as_slice).unwrap_or_default()
    }

    /// Whether a model that was used has a price, once that is read, or can be asked for again.
    pub(crate) fn has_a_price(&self) -> Option<bool> {
        let is_refused = self.prices.failed().is_some() || self.used.failed().is_some();
        self.a_model_used_has_a_price.or(is_refused.then_some(true))
    }

    pub(crate) fn unit(&self) -> Unit {
        let is_priced =
            self.prices.ready().is_some() && self.a_model_used_has_a_price != Some(false);
        match self.priced && is_priced {
            true => Unit::Dollars,
            false => Unit::Tokens,
        }
    }

    /// What the range is measured against, and in what. Dollars compare only where every token on
    /// both sides has a price: where one has none, the tokens are compared.
    pub(crate) fn usual(&self) -> Option<Usual> {
        let used = self.shown()?;
        let before = self.before.ready()?;
        if before.range != self.range {
            return None;
        }
        let prices = self.prices();
        let unpriced = whole(&used.rows, used.span, prices).unpriced + before.sum(prices).unpriced;
        let unit = match unpriced {
            0 => self.unit(),
            _ => Unit::Tokens,
        };
        let usual = before.usual(prices, unit);
        usual.or_else(|| before.usual(prices, Unit::Tokens))
    }

    /// What it is measured against is not read yet, so its line is kept free for it.
    pub(crate) fn waits_for_the_usual(&self) -> bool {
        let is_of_the_range = |before: &Before| before.range == self.range;
        !self.before.ready().is_some_and(is_of_the_range) && self.before.failed().is_none()
    }

    pub(crate) fn model(&self, provider: Option<&str>, model: &str) -> String {
        let named = provider.and_then(|provider| {
            let key = (provider.to_owned(), model.to_owned());
            self.names.ready()?.get(&key).cloned()
        });
        named.unwrap_or_else(|| model.to_owned())
    }

    pub(crate) fn opened(&self) -> Option<u64> {
        match self.opened {
            Opened::NotYet | Opened::Nobody => None,
            Opened::One(agent) => Some(agent),
        }
    }

    fn whoever_used_the_most(&self) -> Option<u64> {
        let used = self.shown()?;
        let each = sums(&used.rows, used.span, &[], |row| row.agent);
        let most = each.into_iter().rev().max_by_key(|(_, sum)| sum.tokens());
        most.map(|(agent, _)| agent)
    }

    fn within(&self, picked: Option<Span>) -> Option<Span> {
        let used = self.shown()?.span;
        picked.filter(|picked| used.from <= picked.from && picked.to <= used.to)
    }

    /// The hours that are kept, while the range still reaches them.
    pub(crate) fn held(&self) -> Option<Span> {
        self.within(self.kept)
    }

    /// The hours a hand is over, else those it left kept.
    pub(crate) fn picked(&self) -> Option<Span> {
        self.within(self.over.or(self.kept))
    }

    fn column(&self, at: usize) -> Option<Span> {
        let used = self.shown()?;
        match self.range {
            Range::Day => used.span.hours().nth(at).map(Span::hour),
            Range::Week | Range::Month => days(used.span).get(at).copied(),
        }
    }

    fn cell(&self, day: usize, at: usize) -> Option<Span> {
        let days = days(self.shown()?.span);
        let mut hours = days.get(day)?.hours();
        hours.find(|hour| of_day(*hour) == at).map(Span::hour)
    }

    fn hand(&mut self, hand: Hand, at: Option<Span>, cx: &mut Context<Self>) {
        match hand {
            Hand::Over(_) => self.over = at,
            Hand::Settled(_) => {
                self.over = None;
                self.kept = at;
                self.more = 0;
            }
            Hand::Pressed(_) if self.kept == at => return self.tells_the_whole_range(cx),
            Hand::Pressed(_) => {
                self.kept = at;
                self.more = 0;
            }
        }
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn hand_on_the_columns(&mut self, hand: Hand, cx: &mut Context<Self>) {
        let at = place(hand).and_then(|at| self.column(at));
        self.hand(hand, at, cx);
    }

    pub(crate) fn hand_on_the_map(&mut self, day: usize, hand: Hand, cx: &mut Context<Self>) {
        let at = place(hand).and_then(|at| self.cell(day, at));
        self.hand(hand, at, cx);
    }

    /// Of what a hand is over: a page that is no longer drawn hears no hand leave it.
    fn lets_go_of_the_hand(&mut self) {
        self.over = None;
        self.columns.let_go();
        self.map.iter().for_each(HandOver::let_go);
    }

    /// Back from the hours that are kept to all of the range. The hand that asked for it may still be
    /// over one of them, which is told again only as it goes to another.
    pub(crate) fn tells_the_whole_range(&mut self, cx: &mut Context<Self>) {
        (self.over, self.kept, self.more) = (None, None, 0);
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn ranges(&mut self, range: Range, cx: &mut Context<Self>) {
        if self.range == range {
            return self.tells_the_whole_range(cx);
        }
        self.range = range;
        (self.kept, self.more) = (None, 0);
        self.lets_go_of_the_hand();
        self.used.set_aside();
        self.before.set_aside();
        self.read_used(cx);
        self.read_before(cx);
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn turns_the_price(&mut self, cx: &mut Context<Self>) {
        self.priced = self.unit() == Unit::Tokens;
        self.shows_prices = false;
        if self.prices.failed().is_some() {
            self.read_prices(cx);
        }
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn opens(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.opened = match self.opened() == Some(agent) {
            true => Opened::Nobody,
            false => Opened::One(agent),
        };
        self.more = 0;
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn shows_more(&mut self, cx: &mut Context<Self>) {
        self.more += MORE;
        self.follow_the_opened(cx);
        cx.notify();
    }

    pub(crate) fn unfolds_the_prices(&mut self, cx: &mut Context<Self>) {
        self.shows_prices = !self.shows_prices;
        cx.notify();
    }
}

fn place(hand: Hand) -> Option<usize> {
    match hand {
        Hand::Over(at) => at,
        Hand::Settled(at) | Hand::Pressed(at) => Some(at),
    }
}

pub(crate) async fn failing_now(host: &Host) -> Result<Vec<Failing>, Error> {
    let errors = host
        .query_all(|page| harness_contract::ask::AllFinalErrors { page })
        .await?;
    placed(host, errors).await
}

async fn placed(host: &Host, errors: Vec<FinalError>) -> Result<Vec<Failing>, Error> {
    let conversations: Vec<u64> = errors.iter().map(|error| error.thread).collect();
    let places = match conversations.is_empty() {
        true => Vec::new(),
        false => {
            host.query_all(|page| harness_contract::ask::OpenedAt {
                conversations: conversations.clone(),
                page,
            })
            .await?
        }
    };
    let go_on = conversations.iter().map(|thread| goes_on(host, *thread));
    let go_on = futures::future::try_join_all(go_on).await?;
    Ok(errors
        .into_iter()
        .zip(go_on)
        .filter_map(|(error, goes_on)| {
            let place = places
                .iter()
                .find(|place| place.conversation == error.thread)?;
            Some(Failing {
                agent: place.agent,
                channel: place.channel.clone(),
                error,
                goes_on,
            })
        })
        .collect())
}

pub(crate) async fn goes_on(host: &Host, thread: u64) -> Result<bool, Error> {
    let wakes = host
        .query_all(|page| harness_contract::ask::WokenBy { thread, page })
        .await?;
    let asks_again = |wake: &Wake| {
        matches!(
            wake,
            Wake::Unseen | Wake::Turn | Wake::Flight | Wake::Retry { .. } | Wake::RetryAfter { .. }
        )
    };
    Ok(wakes.iter().any(asks_again))
}

impl Agents {
    fn shows_stats(&self) -> bool {
        self.active_screen() == Screen::Stats
    }

    /// The hours are read once the chain's time is known, and only while they show.
    pub(crate) fn follow_stats(&mut self, cx: &mut Context<Self>) {
        let shows = self.now > 0 && self.shows_stats();
        let hour = shows.then(|| self.now / HOUR * HOUR);
        tell(&self.stats, cx, |stats, cx| stats.follow(hour, cx));
    }

    /// One thing stopped is one, however many of its conversations did.
    fn stopped(&self) -> Option<Vec<Stopped>> {
        let roll = self.roll();
        let cards = roll.roster.ready()?.cards();
        let listed = cards.filter(|card| card.setup.standing != Standing::Revoked);
        let failing = listed.flat_map(|card| &card.failing);
        let failing = failing.filter(|failing| matches!(failing.stands(), Stands::Failing(_)));
        let mut stopped: BTreeMap<About, Stopped> = BTreeMap::new();
        for failing in failing {
            let (conversation, place) = (failing.error.thread, failing.place());
            let about = About::of(place.as_ref(), conversation);
            let at = match &place {
                Some(place) => place_label(failing.agent, place, self.called()),
                None => say!(conversation_conversation_in_text, conversation),
            };
            stopped.entry(about).or_insert_with(|| Stopped {
                conversation,
                title: format!("{} · {at}", self.agent_name(failing.agent)),
                why: failing_words(&failing.error),
            });
        }
        Some(stopped.into_values().collect())
    }

    pub(crate) fn stats_page(&self) -> Option<Entity<State>> {
        self.stats.clone()
    }

    pub(crate) fn settle_stats(&mut self, cx: &mut Context<Self>) {
        if !self.shows_stats() {
            return;
        }
        let read = {
            let roll = self.roll();
            let cards = roll.roster.ready().into_iter().flat_map(|all| all.cards());
            let agents = cards.map(|card| {
                let agent = card.setup.agent;
                (agent, (self.agent_name(agent), self.faces().of(agent)))
            });
            Read {
                chain: self.chain.clone(),
                agents: agents.collect(),
                stopped: self.stopped(),
                beside_work: self.look == Look::Work,
            }
        };
        tell(&self.stats, cx, |stats, cx| stats.told(read, cx));
    }

    pub(crate) fn stats_want(&mut self, wants: &Wants, cx: &mut Context<Self>) {
        match *wants {
            Wants::Usage(agent) => self.stats_open(agent, cx),
            Wants::Conversation(thread) => self.enter(Screen::Thread(thread), cx),
            Wants::Work => self.go(Screen::Work, cx),
        }
    }

    fn stats_open(&mut self, agent: u64, cx: &mut Context<Self>) {
        let span = match self.stats().range {
            Range::Day => usage::Span::Day,
            Range::Week => usage::Span::Week,
            Range::Month => usage::Span::Month,
        };
        self.enter(Screen::Agent(agent), cx);
        self.usage_span(span, cx);
        self.usage_tab(Tab::Metrics, cx);
    }
}
