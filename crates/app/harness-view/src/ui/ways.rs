//! The rows a person comes to a conversation by, alike on every list of an agent's: what the work is,
//! how it stands and the last thing said of it. A piece of work of the day is told as its shelf says,
//! and any other conversation by what is read of it alone.
use harness_contract::moved_at;
use store::standings::Stage;
use view::design::{Ladder, Presses, Rows, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};
use working_view::Hold;

use super::conversation::Ink;
use super::said::Text;
use crate::detail::Session;
use crate::record::{How, State};
use crate::spoken::Words;
use crate::waits::held_by;
use crate::walked::List;
use crate::words::{
    age, conversation_label, first_line, last_active, lasted, since_it_moved, when,
};
use crate::work::{self, Stands};
use crate::{Agents, Screen};

const COLUMN: Rems = rem(32.);
const GLYPH: Rems = rem(18.);

/// Where a press on a row leads.
#[derive(Clone, PartialEq)]
enum To {
    Work(String),
    Conversation(u64),
}

/// What a row says beside how it stands: how long ago that was, or its own words.
#[derive(Clone, PartialEq)]
enum Aside {
    Ago(u64),
    LastActive(u64),
    Words(String),
}

impl Aside {
    fn drawn(&self) -> AnyElement {
        match self {
            Aside::Ago(then) => design::aged("ago", *then, age).into_any_element(),
            Aside::LastActive(then) => design::aged("ago", *then, last_active).into_any_element(),
            Aside::Words(words) => words.clone().into_any_element(),
        }
    }

    fn heard(&self, app: &App) -> String {
        let ago = |then| app.timed(move |now| design::ago_in_words(now, then));
        match *self {
            Aside::Ago(then) => ago(then).unwrap_or_default(),
            Aside::LastActive(then) => {
                let ago = ago(then).map(|ago| say!(last_active_when, when = ago));
                ago.unwrap_or_default()
            }
            Aside::Words(ref words) => words.clone(),
        }
    }
}

impl From<String> for Aside {
    fn from(words: String) -> Aside {
        Aside::Words(words)
    }
}

impl From<Option<u64>> for Aside {
    fn from(since: Option<u64>) -> Aside {
        since.map_or_else(|| "".into(), Aside::Ago)
    }
}

impl From<&str> for Aside {
    fn from(words: &str) -> Aside {
        Aside::Words(words.to_owned())
    }
}

/// All that a row is drawn from: it is drawn again only as some of it moves.
#[derive(Clone, PartialEq)]
pub(crate) struct Way {
    to: To,
    icon: &'static str,
    title: String,
    said: String,
    ink: Ink,
    aside: Aside,
    line: String,
    link: Option<String>,
}

struct Told {
    said: String,
    ink: Ink,
    aside: Aside,
}

fn told(said: impl Into<String>, ink: Ink, aside: impl Into<Aside>) -> Told {
    Told {
        said: said.into(),
        ink,
        aside: aside.into(),
    }
}

fn waits(view: &Agents, hold: &Hold, since: impl Into<Aside>) -> Told {
    let is_theirs = view.me.is_some_and(|me| hold.is_on(me));
    if is_theirs {
        return told(say!(waits_for_your_answer), Ink::Warning, since);
    }
    let held = held_by(hold, view.called(), &view.waits());
    told(say!(waits_held, held), Ink::Muted, since)
}

fn on_a_line(view: &Agents, record: &State, words: &Words) -> String {
    let names = view.called().names;
    Text::of(words, &record.labels, names).line(names)
}

fn said_of(record: &State, link: Option<&str>) -> Option<String> {
    let progress = record.progress.answer(link?)?;
    let line = first_line(progress.line.trim());
    (!line.is_empty()).then_some(line)
}

fn icon(view: &Agents, link: Option<&str>, is_in_a_room: bool) -> &'static str {
    let link = link.and_then(|link| ducklink::Link::parse(link).ok());
    match (link, is_in_a_room) {
        (Some(link), _) => view.kinds().icon(&link.program),
        (None, true) => "hash",
        (None, false) => "message-square",
    }
}

fn is_a_room(place: Option<&harness_contract::Place>) -> bool {
    let room = place.and_then(|place| crate::read::room_of(place.clone()));
    room.is_some_and(|room| !rooms_trait::direct::is_direct(&room))
}

impl Way {
    pub(super) fn of_shelf(view: &Agents, row: &work::Row) -> Way {
        let record = view.record();
        let work = view.work();
        let lead = &row.lead;
        let link = work.link(&row.about);
        let (title, _) = super::work::called(view, &row.about, lead);
        let ago = Aside::from(row.since);
        let (Told { said, ink, aside }, why) = match &row.stands {
            Stands::Working => {
                let act = record.doing(lead.conversation).act();
                (told(say!(working_now), Ink::Highlight, act), None)
            }
            Stands::Failing(why) => (told(say!(stopped_on_error), Ink::Danger, ago), Some(why)),
            Stands::Again(why) => {
                let again = told(say!(asking_its_model_again), Ink::Muted, say!(by_itself));
                (again, Some(why))
            }
            Stands::Held(hold) => (waits(view, hold, ago), None),
            Stands::Stopped => (told(say!(stopped), Ink::Muted, ago), None),
            Stands::Said(word, tone) => (told(word.clone(), Ink::of(*tone), ago), None),
            Stands::Answered => {
                let ended = super::work::ended(view, lead.conversation);
                let ended = ended.unwrap_or(super::work::NOT_TOLD_YET);
                (told(ended, Ink::Plain, ago), None)
            }
        };
        let line = said_of(&record, link).or_else(|| why.map(|why| first_line(why)));
        let answer = || {
            Some(on_a_line(
                view,
                &record,
                record.answer_since_last_asked(lead.conversation)?,
            ))
        };
        Way {
            to: To::Work(row.about.key()),
            link: view.link_to_work(&row.about),
            icon: icon(view, link, is_a_room(lead.place.as_ref())),
            title,
            said,
            ink,
            aside,
            line: line.or_else(answer).unwrap_or_default(),
        }
    }

    pub(super) fn of_run(view: &Agents, record: &State, conversation: u64) -> Option<Way> {
        let bearing = record.bears(conversation)?;
        let row = &bearing.row;
        let link = bearing.link.as_deref();
        let at = |time: u64| when(record.now, time, say!(yesterday_in_text));
        let how = record.how(conversation);
        let is_failing = matches!(how, How::Stopped | How::AsksAgain);
        let why = bearing.failed.as_ref().filter(|_| is_failing);
        let why = why.map(|failed| first_line(&failed.text));
        let Told { said, ink, aside } = match how {
            How::Works => told(
                say!(working_now),
                Ink::Highlight,
                record.doing(conversation).act(),
            ),
            How::Stopped => {
                let failed = bearing.failed.as_ref();
                let since = failed.map(|failed| say!(at_time, time = at(failed.time)));
                let since = since.unwrap_or_default();
                told(say!(stopped_on_error), Ink::Danger, since)
            }
            How::AsksAgain => told(say!(asking_its_model_again), Ink::Muted, say!(by_itself)),
            How::Waits(hold, since) => waits(view, &hold, say!(since_since, since = at(since))),
            How::Answered(answered) => {
                let took = lasted(answered.took);
                let aside = say!(at_after_took, at = at(answered.at), took);
                told(say!(answered), Ink::Plain, aside)
            }
            How::Inactive => told(
                say!(stopped),
                Ink::Muted,
                Aside::from(moved_at(row.last_time)),
            ),
            How::Rests => {
                let said = match row.closed {
                    true => say!(closed),
                    false => say!(at_rest),
                };
                let last = moved_at(row.last_time).map(at);
                let since = last.map(|last| since_it_moved(row.closed, last));
                told(said, Ink::Muted, since.unwrap_or_default())
            }
        };
        let place = harness_contract::Place::of_key(&row.place);
        let named = link.and_then(|link| record.labels.label(link));
        let asked = record.ask(conversation).filter(|_| link.is_none());
        let asked = asked.map(|ask| on_a_line(view, record, &ask.words));
        let title = named.map(str::to_owned).or(asked);
        let answer = record.answer_since_last_asked(conversation);
        let line = said_of(record, link).or(why);
        let line = line.or_else(|| Some(on_a_line(view, record, answer?)));
        Some(Way {
            to: To::Conversation(conversation),
            link: crate::links::conversation(&view.chain, row.agent, conversation),
            icon: icon(view, link, is_a_room(place.as_ref())),
            title: title.unwrap_or_else(|| conversation_label(row, view.called())),
            said,
            ink,
            aside,
            line: line.unwrap_or_default(),
        })
    }

    pub(super) fn of_session(view: &Agents, record: &State, session: &Session) -> Way {
        let link = record.thing_of(session.id).map(String::as_str);
        let standing = link.and_then(|link| record.standings.answer(link));
        let at = |time: u64| when(record.now, time, say!(yesterday_in_text));
        let stage = standing.map(|standing| &standing.stage);
        let how = record.listed_how(standing, session.id, session.last_time);
        let working = record.is_at_work(session.id) || how == Some(How::Works);
        let moved = moved_at(session.last_time);
        let ago = Aside::from(moved);
        let failing = session.failing.as_ref();
        let Told { said, ink, aside } = match (failing, stage, how) {
            _ if session.closed => {
                let last = moved.map(Aside::LastActive);
                told(say!(closed), Ink::Muted, last.unwrap_or_else(|| "".into()))
            }
            _ if working => {
                let act = record.doing(session.id).act();
                told(say!(working_now), Ink::Highlight, act)
            }
            (Some(failing), _, _) => {
                let last = say!(last_at_time, time = at(failing.time));
                told(say!(failing), Ink::Danger, last)
            }
            (_, Some(Stage::Over { word, tone }), _) => told(word.clone(), Ink::of(*tone), ago),
            (_, _, Some(How::Waits(hold, since))) => {
                waits(view, &hold, say!(since_since, since = at(since)))
            }
            (_, _, Some(How::Inactive)) => told(say!(stopped), Ink::Muted, ago),
            _ => told(say!(at_rest), Ink::Muted, ago),
        };
        let named = link.and_then(|link| record.labels.label(link));
        let place = harness_contract::Place::of_key(&session.place);
        let why = failing.filter(|_| !session.closed);
        let why = why.map(|failing| first_line(&failing.text));
        let line = why.or_else(|| said_of(record, link));
        Way {
            to: To::Conversation(session.id),
            link: crate::links::conversation(&view.chain, session.agent, session.id),
            icon: icon(view, link, is_a_room(place.as_ref())),
            title: named.map_or_else(|| session.label.clone(), str::to_owned),
            said,
            ink,
            aside,
            line: line.or_else(|| session.topic.clone()).unwrap_or_default(),
        }
    }

    fn id(&self) -> String {
        match &self.to {
            To::Work(key) => format!("work-{key}"),
            To::Conversation(conversation) => format!("thread-{conversation}"),
        }
    }

    fn heard(&self, app: &App) -> String {
        let aside = self.aside.heard(app);
        let stands = match aside.is_empty() {
            true => self.said.clone(),
            false => format!("{}, {aside}", self.said),
        };
        design::heard([self.title.clone(), stands, self.line.clone()])
    }

    fn row(
        self,
        at: usize,
        made: &Rows,
        cx: &Context<Agents>,
        theme: &Theme,
        ladder: &Ladder,
    ) -> Memo {
        let (theme, ladder, made) = (*theme, *ladder, made.clone());
        let lit = made.is_lit(at);
        let shown = (self.clone(), made.kept(at));
        cx.memo(self.id(), shown, move |_, _, cx| {
            let row = self.drawn(lit, &theme, &ladder);
            let row = made.option(at, row, false).aria_label(self.heard(cx));
            row.when_some(self.link.clone(), |row, link| row.resource(link))
        })
    }

    fn drawn(&self, lit: bool, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
        let id = self.id();
        let part = |of: &str| SharedString::from(format!("{id}-{of}"));
        let (title, small) = (ladder.body, ladder.secondary);
        let stands = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(space::SM)
            .text_type(small)
            .child(
                div()
                    .id(part("state"))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.ink.hue(theme))
                    .child(self.said.clone()),
            )
            .child(
                div()
                    .id(part("aside"))
                    .min_w_0()
                    .text_color(theme.muted)
                    .child(self.aside.drawn()),
            );
        let line = (!self.line.is_empty()).then(|| {
            design::caption_lines(div().id(part("line")).min_w_0(), ladder)
                .text_type(small)
                .text_color(theme.muted)
                .child(self.line.clone())
        });
        let words = design::beside(div())
            .pb(space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .id(part("title"))
                    .when(!ladder.narrow, |title| title.line_clamp(2))
                    .text_type(title)
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.title.clone()),
            )
            .child(stands)
            .children(line);
        let glyph = design::icon(self.icon, GLYPH).text_color(theme.muted);
        let surface = theme.surface;
        let row = inset(div().id(SharedString::from(id.clone())), ladder)
            .min_h(ladder.hit)
            .flex_none()
            .pt(space::MD)
            .flex()
            .when(lit, |row| row.bg(surface))
            .hover(move |style| style.bg(surface));
        design::pressed_row(row, ladder)
            .child(div().flex_none().w(COLUMN).pt(space::HAIR).child(glyph))
            .child(words)
    }
}

pub(super) fn listed(
    view: &Agents,
    (list, goes_on): (List, bool),
    label: &'static str,
    ways: Vec<Way>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    if ways.is_empty() {
        return None;
    }
    let presses = ways.iter().map(|way| {
        let to = way.to.clone();
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| match &to {
            To::Work(key) => view.open_work_from_here(key.clone(), cx),
            To::Conversation(conversation) => view.enter(Screen::Thread(*conversation), cx),
        });
        Presses::of(way.id()).press(open)
    });
    let presses = presses.collect();
    let list = view.walks(list, label, presses, cx);
    let (list, made) = design::partly(list, goes_on);
    let rows = ways.into_iter().enumerate();
    let rows: Vec<Memo> = rows
        .map(|(at, way)| way.row(at, &made, cx, theme, ladder))
        .collect();
    Some(list.flex().flex_col().children(rows))
}

pub(super) fn inset<E: Styled>(element: E, ladder: &Ladder) -> E {
    match ladder.touch {
        true => element.px(space::BLOCK),
        false => element,
    }
}
