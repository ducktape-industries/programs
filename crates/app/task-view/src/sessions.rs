//! The sessions of the opened task: each agent conversation held for it or linked to it, a page at a
//! time, how it stands, and what a working one's turn is doing. They move at every step of a turn, so
//! they are drawn apart from the rest of the task.
use agents_trait::Work as Session;
use conversation::frame::Rests;
use view::design::Further;
use view::faces::Faces;
use view::prelude::*;
use view::{Div, Memo, Paged, Stateful};
use working_view::{Doing, Hold, Names, SaysWaits, Turns, Waits};

use crate::facts::{self, Fold, fold_line};
use crate::measures::OpenedLook;
use crate::read::{here_page, linked_page};
use crate::{Tasks, words};

/// The list needs no second page: an incomplete answer cannot establish inactivity.
pub(crate) async fn first_sessions(
    host: Host,
    chain: String,
    task: u32,
) -> Result<Vec<Session>, Error> {
    let bound = here_page(host.clone(), chain.clone(), task, None);
    let linked = linked_page(host, chain, task, None);
    let ((mut here, more_here), (linked, more_linked)) = futures::try_join!(bound, linked)?;
    if more_here.or(more_linked).is_some() {
        return Ok(Vec::new());
    }
    here.extend(linked);
    Ok(here)
}

fn said(hold: Option<&Hold>, since: Option<u64>, faces: &Faces, waits: &Waits) -> String {
    let Some(hold) = hold else {
        return say!(stopped).to_owned();
    };
    if let Some(until) = hold.waiting_until(since) {
        return until;
    }
    let held = hold.said(&mut Names {
        account: &mut |account| words::who(faces, Some(account)),
        waits,
    });
    say!(waiting_held, held)
}

pub(crate) struct Sessions {
    chain: String,
    here: Option<Paged<Session, Sessions>>,
    linked: Option<Paged<Session, Sessions>>,
    turns: Turns,
    waits: Waits,
}

impl SaysWaits for Sessions {
    fn waits(&mut self) -> &mut Waits {
        &mut self.waits
    }
}

impl Sessions {
    fn of(chain: String, task: u32, cx: &mut Context<Self>) -> Self {
        cx.observe_self(|sessions, _, cx| sessions.follow(cx))
            .detach();
        let on = chain.clone();
        let bound = Paged::new(
            move |reading, after| here_page(reading.host(), on.clone(), task, after),
            |sessions: &mut Self| sessions.here.as_mut(),
            cx,
        );
        let on = chain.clone();
        let linked = Paged::new(
            move |reading, after| linked_page(reading.host(), on.clone(), task, after),
            |sessions: &mut Self| sessions.linked.as_mut(),
            cx,
        );
        Self {
            chain,
            here: Some(bound),
            linked: Some(linked),
            turns: Turns::default(),
            waits: Waits::default(),
        }
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let working: Vec<u64> = self.working().collect();
        let turns: fn(&mut Self) -> &mut Turns = |sessions| &mut sessions.turns;
        working_view::follow(self, turns, Self::doings, working, cx);
        let chain = self.chain.clone();
        let owners = working_view::session_owners(self.rows());
        working_view::follow_owners(self, &chain, owners, cx);
        let holds = self
            .rows()
            .into_iter()
            .filter_map(|row| self.waits.session(row, &self.turns)?.hold().cloned())
            .collect();
        working_view::follow_waits(self, &chain, holds, cx);
    }

    /// The conversations read, and whether more follow; none while one of the lists is on its way.
    pub(crate) fn for_the_flow(&self) -> Option<(Vec<u64>, bool)> {
        if self.pages().any(|pages| pages.is_loading()) {
            return None;
        }
        let rows = self.pages().flat_map(|pages| pages.rows());
        let conversations = rows.map(|row| row.conversation).collect();
        Some((conversations, self.goes_on()))
    }

    /// What the owner rests on, with nothing said while that is still to be read.
    pub(crate) fn idle(&self, owner: u64, faces: &Faces) -> Option<Rests> {
        let incomplete = self
            .pages()
            .any(|pages| pages.failed().or_else(|| pages.refused()).is_some() || pages.goes_on());
        if incomplete {
            return None;
        }
        let rows: Vec<&Session> = self.pages().flat_map(|pages| pages.rows()).collect();
        let Some(idle) = self.waits.idle(owner, rows.iter().copied()) else {
            return self.is_learning(owner, &rows).then(Rests::default);
        };
        Some(Rests {
            said: said(idle.hold(), idle.since, faces, &self.waits),
            since: idle.since,
            opens: match idle.hold() {
                Some(Hold::Link(link)) => Some(link.clone()),
                _ => None,
            },
        })
    }

    /// Whether something will be said of the owner that isn't known here yet: what it is at, or how the
    /// thing one of its sessions is held for stands.
    fn is_learning(&self, owner: u64, rows: &[&Session]) -> bool {
        let mut its = rows.iter().copied().filter(|row| row.agent == owner);
        if rows.iter().any(|row| row.is_at_work) {
            return its.any(|row| row.is_at_work);
        }
        its.any(|row| self.waits.is_reading(row))
    }

    fn read_more(&mut self, cx: &mut Context<Self>) {
        for pages in self.here.iter_mut().chain(&mut self.linked) {
            if pages.goes_on() {
                pages.more(cx);
            }
        }
    }

    fn doings(&self) -> Vec<(Doing, Option<u64>, Option<u64>)> {
        self.rows()
            .into_iter()
            .filter(|row| row.is_at_work)
            .map(|row| {
                (
                    self.turns.in_session(row),
                    self.turns.since(row),
                    self.turns.moved(row),
                )
            })
            .collect()
    }

    fn pages(&self) -> impl Iterator<Item = &Paged<Session, Sessions>> {
        self.here.iter().chain(&self.linked)
    }

    fn goes_on(&self) -> bool {
        self.pages().any(|pages| pages.goes_on())
    }

    fn further(&self) -> Further<'_> {
        let is_reading = self.pages().any(|pages| pages.is_reading_more());
        let refused = self.pages().find_map(|pages| match pages.further() {
            Further::Refused(refusal) => Some(refusal),
            Further::Ended | Further::Offered | Further::Reading => None,
        });
        Further::of(self.goes_on(), is_reading, refused)
    }

    fn rows(&self) -> Vec<&Session> {
        let mut rows: Vec<&Session> = Vec::new();
        for row in self.pages().flat_map(|pages| pages.rows()) {
            let held = rows
                .iter()
                .any(|kept| kept.conversation == row.conversation);
            if !held {
                rows.push(row);
            }
        }
        rows.sort_by_key(|row| !row.is_at_work);
        rows
    }

    fn working(&self) -> impl Iterator<Item = u64> {
        let rows = self.rows().into_iter();
        rows.filter(|row| row.is_at_work)
            .map(|row| row.conversation)
    }
}

impl Tasks {
    pub(crate) fn more_sessions(&mut self, cx: &mut Context<Self>) {
        if let Some(sessions) = &self.open.sessions {
            sessions.update(cx, Sessions::read_more);
        }
    }

    pub(crate) fn read_sessions(&mut self, cx: &mut Context<Self>) {
        let read = self.opened.zip(self.chain.clone());
        let read = read.map(|(task, chain)| cx.new(|cx| Sessions::of(chain, task, cx)));
        self.open.sessions = read;
    }
}

const SESSIONS: &str = "sessions";

fn counted(sessions: &Sessions) -> String {
    let every = sessions.rows().len();
    let working = sessions.working().count();
    let said = match sessions.goes_on() {
        true => say!(every_sessions, every),
        false => say!(count_of_sessions, count = every),
    };
    match (every, working) {
        (_, 0) => said,
        (1, _) => say!(sessions_and_one_working, sessions = said),
        (_, working) => say!(sessions_and_count_working, sessions = said, working),
    }
}

pub(crate) fn section(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Memo> {
    let sessions = view.open.sessions.as_ref()?;
    let look = *look;
    let has_any = sessions.tells(|sessions| !sessions.rows().is_empty());
    has_any.then(|| {
        cx.part("task-sessions-of", move |view, _, cx| {
            let sessions = view.open.sessions.clone();
            let drawn = sessions.map(|sessions| drawn(view, &sessions.get(), &look, cx));
            div().id("task-sessions-of").children(drawn)
        })
    })
}

fn drawn(view: &Tasks, sessions: &Sessions, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let is_open = view.open.unfolded.contains(SESSIONS);
    let toggle =
        cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_card(SESSIONS, cx));
    let line = Fold {
        id: "task-sessions",
        icon: "square-terminal",
        said: counted(sessions),
        is_open,
    };
    let held = is_open.then(|| lines(view, sessions, look, cx));
    div()
        .flex()
        .flex_col()
        .child(fold_line(line, look, toggle))
        .child(design::unfolded("task-sessions-held", held))
}

fn lines(view: &Tasks, sessions: &Sessions, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let lines: Vec<_> = (sessions.rows().into_iter())
        .map(|row| line(view, sessions, row, look, cx))
        .collect();
    let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.more_sessions(cx);
    });
    let more = facts::more(
        sessions.further(),
        ("more-sessions", say!(sessions)),
        look,
        more,
    );
    div().flex().flex_col().children(lines).children(more)
}

fn line(
    view: &Tasks,
    sessions: &Sessions,
    row: &Session,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let link = (view.agents.program()).and_then(|agents| {
        working_view::work_link(&sessions.chain, agents, row.agent, row.conversation)
    });
    let address = link.clone();
    let open = cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| {
        if let Some(link) = &link {
            cx.host().open_link_beside(link);
        }
    });
    let mut account = |account| view.who(Some(account));
    let mut names = Names {
        account: &mut account,
        waits: &sessions.waits,
    };
    working_view::session_line(
        format!("session-{}", row.conversation),
        row,
        &sessions.turns,
        &mut names,
        true,
        &look.theme,
        &look.ladder,
    )
    .when_some(address, |line, address| line.resource(address))
    .on_click(open)
}
