//! Where a person on the keys stands in each list of the Agents view. One entity keeps every
//! place, so a step along a list draws again those parts alone. A page opened from a list takes the
//! keys, and coming back gives them to what the person left, once the page that holds it is read.
use std::cell::Ref;

use harness_contract::AgentSetup;
use view::design::{Presses, Rows, Stand};
use view::prelude::*;
use view::{Div, Stateful};

use crate::front::Way;
use crate::told::tell;
use crate::ui::{REVOKED, docked, opened};
use crate::usage::{Tab, Table};
use crate::work::Shelf;
use crate::{Agents, Screen};

/// A list walked by the arrows, one Tab stop. Everyone's page is none: `Front` keeps which of its
/// presses the person left it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum List {
    Everyones,
    Mine,
    Others,
    Revoked,
    Shelf(Shelf),
    Conversations,
    Ways,
    Day,
    Usage,
    Failing,
    Prices,
    Frames,
    Ranked(Table),
    Columns(&'static str),
    Calls,
    Providers,
    Models,
}

impl List {
    pub(crate) fn id(self) -> String {
        let of = |name: &str| format!("{name}-rows");
        match self {
            List::Everyones => "front".to_owned(),
            List::Mine => of("agents-mine"),
            List::Others => of("agents-others"),
            List::Revoked => of(REVOKED),
            List::Shelf(shelf) => of(crate::ui::work::shelf_id(shelf)),
            List::Conversations => of("agent-conversations"),
            List::Ways => of("agent-ways"),
            List::Day => of("day-lines"),
            List::Usage => of("stats-agents"),
            List::Failing => of("stats-failing"),
            List::Prices => of("stats-prices"),
            List::Frames => of("context-frames"),
            List::Ranked(table) => of(&format!("usage-{}", table.word())),
            List::Columns(chart) => of(&format!("usage-{chart}")),
            List::Calls => of("usage-calls"),
            List::Providers => of("providers"),
            List::Models => of("models"),
        }
    }

    /// The list as one Tab stop, whichever entity draws it.
    pub(crate) fn made(
        self,
        label: impl Into<SharedString>,
        stand: &Stand,
        held: Vec<Presses>,
        moved: impl Fn(Stand, &mut Window, &mut App) + 'static,
    ) -> (Stateful<Div>, Rows) {
        let id = SharedString::from(self.id());
        match self {
            List::Columns(_) => design::columns(id, label, stand, held, moved),
            List::Calls | List::Usage | List::Prices => design::rows(id, label, stand, held, moved),
            _ => design::options(id, label, stand, held, moved),
        }
    }

    fn holds_agents(self) -> bool {
        matches!(self, List::Mine | List::Others | List::Revoked)
    }
}

/// What a person's press did to the page, for the keys to follow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Turned {
    Into,
    Back,
    /// Back from the form an agent is made or edited in.
    OutOfTheForm,
    To(SharedString),
}

/// Why the keys have nowhere to go: the page is still read, or it draws nothing they could stand on.
enum Without {
    Yet,
    End,
}

type Goes = Result<Way, Without>;

/// Where the person stands in each list, the one they stood in last at the end.
#[derive(Default)]
pub(crate) struct Walked {
    stands: Vec<(List, Stand)>,
}

impl Walked {
    pub(crate) fn stand(&self, list: List) -> Stand {
        let stood = self.stands.iter().find(|(of, _)| *of == list);
        stood.map(|(_, stand)| stand.clone()).unwrap_or_default()
    }

    pub(crate) fn moved(&mut self, list: List, stand: Stand, cx: &mut Context<Self>) {
        self.stands.retain(|(of, _)| *of != list);
        self.stands.push((list, stand));
        cx.notify();
    }

    fn last(&self) -> impl Iterator<Item = List> + '_ {
        self.stands.iter().rev().map(|(list, _)| *list)
    }
}

impl Agents {
    pub(crate) fn walks(
        &self,
        list: List,
        label: impl Into<SharedString>,
        held: Vec<Presses>,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Rows) {
        let stand = self.walked().stand(list);
        let moved = cx.processor(move |view: &mut Self, stand: Stand, _, cx| {
            tell(&view.walked, cx, |walked, cx| walked.moved(list, stand, cx));
        });
        list.made(label, &stand, held, moved)
    }

    pub(crate) fn follow_the_turn(&mut self, window: &mut Window, cx: &App) {
        let Some(turned) = self.keys.to() else {
            return;
        };
        let goes = match (self.desktop, turned) {
            (false, _) => Err(Without::End),
            (true, Turned::Into) => self.way_in(cx),
            (true, Turned::Back) => self.list_left(cx),
            (true, Turned::OutOfTheForm) => self.way_to_the_form(),
            (true, Turned::To(button)) => Ok(vec![button.to_string()]),
        };
        match goes {
            Err(Without::Yet) => return,
            Err(Without::End) => {}
            Ok(way) => window.focus_path(way),
        }
        self.keys.end();
    }

    fn way_in(&self, cx: &App) -> Goes {
        let last = self.walked().last().next();
        let is_an_agent = matches!(self.active_screen(), Screen::Agent(_));
        let is_of_the_list = is_an_agent && last.is_some_and(List::holds_agents);
        let is_beside_its_list = is_of_the_list && docked(self, cx);
        let back = way_back(self.active_screen()).filter(|_| !is_beside_its_list);
        back.map(|back| vec![back.to_owned()]).ok_or(Without::End)
    }

    fn list_left(&self, cx: &App) -> Goes {
        if self.reads_its_lists() {
            return Err(Without::Yet);
        }
        let drawn = self.walked().last().find(|list| self.draws(*list, cx));
        match drawn.ok_or(Without::End)? {
            List::Everyones if !self.shows_the_front() => Err(Without::Yet),
            List::Everyones => self.front().way_back().ok_or(Without::Yet),
            list => Ok(vec![list.id()]),
        }
    }

    fn way_to_the_form(&self) -> Goes {
        if self.reads_its_head() {
            return Err(Without::Yet);
        }
        let button = self.opens_the_form().ok_or(Without::End)?;
        Ok(vec![button.to_owned()])
    }

    fn reads_its_head(&self) -> bool {
        let roster = is_to_come(&self.roll().roster);
        match self.active_screen().agent() {
            Some(agent) => is_to_come(&self.detail().data) || (self.has_record(agent) && roster),
            None => roster,
        }
    }

    fn reads_its_lists(&self) -> bool {
        let reads_them = match self.active_screen() {
            Screen::Agent(agent) if self.has_record(agent) => match self.usage().tab {
                Tab::Record => is_to_come(&self.work().opened) || self.record().reads_its_rows(),
                Tab::Calls => is_to_come(&self.usage().calls),
                Tab::Metrics | Tab::Conversations | Tab::Setup => false,
            },
            Screen::Stats => is_to_come(&self.stats().used),
            _ => false,
        };
        reads_them || self.reads_its_head()
    }

    pub(crate) fn agent_shown(&self) -> Option<Ref<'_, AgentSetup>> {
        self.active_screen().agent()?;
        self.roll().roster.ready()?;
        let read = Ref::filter_map(self.detail(), |read| read.data.ready()?.setup.as_ref());
        read.ok()
    }

    fn draws(&self, list: List, cx: &App) -> bool {
        let screen = self.active_screen();
        let (roll, stats) = (self.roll(), self.stats());
        let roster = roll.roster.ready().filter(|_| {
            let is_home = matches!(screen, Screen::Stats | Screen::Work);
            is_home || docked(self, cx)
        });
        let groups = roster.map(|roster| &roster.groups);
        let is_stats = screen == Screen::Stats;
        let is_an_agents = matches!(screen, Screen::Agent(_)) && self.agent_shown().is_some();
        let tab = is_an_agents.then(|| self.usage().tab);
        match list {
            List::Everyones => screen == Screen::Work,
            List::Mine => roster.is_some_and(|roster| {
                !roster.groups.mine.is_empty() || !roll.unlisted(roster).is_empty()
            }),
            List::Others => groups.is_some_and(|groups| !groups.others.is_empty()),
            List::Revoked => {
                let is_open = opened(self, REVOKED, false);
                is_open && groups.is_some_and(|groups| !groups.revoked.is_empty())
            }
            List::Shelf(shelf) => {
                let of_agent = tab == Some(Tab::Record) && self.has_shelves();
                let work = self.work();
                let mut shelves = work.shows.shelves.iter();
                let holds = shelves.any(|shown| shown.shelf == shelf && !shown.rows.is_empty());
                holds && of_agent
            }
            List::Ways => {
                let of_agent = tab == Some(Tab::Record) && !self.has_shelves();
                of_agent && self.record().draws_its_rows()
            }
            List::Conversations => {
                let detail = self.detail();
                let listed = detail.data.ready();
                let has_rows = listed.is_some_and(|detail| !detail.threads.is_empty());
                has_rows && tab == Some(Tab::Conversations)
            }
            List::Day => {
                let day = self.day();
                let of_many = day.day.as_ref().filter(|day| day.is_of_many());
                let has_rows = of_many.is_some_and(|day| !day.rows.is_empty());
                has_rows && tab == Some(Tab::Record)
            }
            List::Usage | List::Failing | List::Prices => is_stats && stats.draws(list),
            List::Calls => {
                let usage = self.usage();
                let of = match screen {
                    Screen::Agent(agent) if tab == Some(Tab::Calls) => usage.listed(agent),
                    _ => None,
                };
                let mut listed = of
                    .into_iter()
                    .flat_map(|calls| calls.shown(usage.filter.as_ref()));
                listed.next().is_some()
            }
            List::Frames | List::Ranked(_) | List::Columns(_) | List::Providers | List::Models => {
                false
            }
        }
    }
}

fn is_to_come<T>(slot: &Loadable<T>) -> bool {
    slot.is_idle() || slot.is_loading()
}

fn way_back(screen: Screen) -> Option<&'static str> {
    match screen {
        Screen::Agent(_) | Screen::Part(..) => Some("agent-back"),
        Screen::Subject | Screen::Thread(_) => Some("conversation-back"),
        Screen::Usage(_) => Some("used-back"),
        Screen::Create => Some("create-back"),
        Screen::Team => Some("team-back"),
        Screen::List | Screen::Stats | Screen::Work => None,
    }
}
