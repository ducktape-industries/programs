//! Where a person on the keys stands in each list of the Agents view. One entity keeps every
//! place, so a step along a list draws again the parts that hold lists and nothing else. A page
//! opened from a list takes the keys, and coming back gives them to what the person left.
use view::design::{Presses, Rows, Stand};
use view::prelude::*;
use view::{Div, Stateful};

use crate::told::tell;
use crate::ui::{REVOKED, docked, opened};
use crate::usage::{Tab, Table};
use crate::work::Shelf;
use crate::{Agents, Look, Screen};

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
            List::Day => of("day-lines"),
            List::Usage => of("stats-agents"),
            List::Failing => of("stats-failing"),
            List::Prices => of("stats-prices"),
            List::Frames => of("context-frames"),
            List::Ranked(table) => of(&format!("usage-{}", crate::usage::key(table))),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turned {
    Into,
    Back,
    To(&'static str),
}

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
        let Some(turned) = self.turned.take().filter(|_| self.desktop) else {
            return self.goes_back_to_everyones(window);
        };
        self.keys.end();
        let last = self.walked().last().next();
        let is_beside_its_list = last.is_some_and(List::holds_agents) && docked(self, cx);
        let to = match turned {
            Turned::Into if is_beside_its_list => None,
            Turned::Into => way_back(self.active_screen()).map(str::to_owned),
            Turned::To(button) => Some(button.to_owned()),
            Turned::Back => {
                let drawn = self.walked().last().find(|list| self.draws(*list, cx));
                if drawn == Some(List::Everyones) {
                    self.keys.owe(());
                    return self.goes_back_to_everyones(window);
                }
                drawn.map(List::id)
            }
        };
        if let Some(to) = to {
            window.focus(SharedString::from(to));
        }
    }

    fn goes_back_to_everyones(&mut self, window: &mut Window) {
        let draws_it = self.active_screen() == Screen::Work && self.shows_the_front();
        let is_owed = draws_it && self.keys.to().is_some();
        let Some(way) = is_owed.then(|| self.front().way_back()).flatten() else {
            return;
        };
        self.keys.end();
        window.focus_path(way);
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
        let tab = matches!(screen, Screen::Agent(_)).then(|| self.usage().tab);
        match list {
            List::Everyones => screen == Screen::Work,
            List::Mine => groups.is_some_and(|groups| !groups.mine.is_empty()),
            List::Others => groups.is_some_and(|groups| !groups.others.is_empty()),
            List::Revoked => {
                let is_open = opened(self, REVOKED, false);
                is_open && groups.is_some_and(|groups| !groups.revoked.is_empty())
            }
            List::Shelf(shelf) => {
                let of_agent = tab == Some(Tab::Record) && self.look == Look::Work;
                let work = self.work();
                let mut shelves = work.shows.shelves.iter();
                let holds = shelves.any(|shown| shown.shelf == shelf && !shown.rows.is_empty());
                holds && of_agent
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

fn way_back(screen: Screen) -> Option<&'static str> {
    match screen {
        Screen::Agent(_) | Screen::Part(..) => Some("agent-back"),
        Screen::Subject => Some("work-back"),
        Screen::Thread(_) | Screen::Usage(_) => Some("thread-back"),
        Screen::Create => Some("create-back"),
        Screen::Team => Some("team-back"),
        Screen::List | Screen::Stats | Screen::Work => None,
    }
}
