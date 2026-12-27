//! The sessions of the opened task: each agent conversation bound to its seat (harness BoundHere)
//! or linked to it by its harness link (StandingOf), a page at a time, how it stands, and what a
//! working one's turn is doing (TurnsNow). They move at every step of a turn, so they are drawn apart
//! from the rest of the task.
use harness_contract::{ActivityState, Asking, BoundConversation, TurnNow, moved_at};
use view::design::{Further, rem, space};
use view::methods::Head as Tip;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Paged, Stateful};
use working_view::{Doing, Hold, Names, SaysWaits, Turns, Waits};

use crate::Tasks;
use crate::facts::{self, Fold, fold_line};
use crate::measures::OpenedLook;
use crate::read::{here_page, linked_page};

const FACE: f64 = 28.;

pub(crate) struct Sessions {
    chain: String,
    here: Option<Paged<BoundConversation, Sessions>>,
    linked: Option<Paged<BoundConversation, Sessions>>,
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
        let bound = Paged::new(
            move |reading, after| here_page(reading.host(), task, after),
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
        let resting = self.rows().into_iter().filter(|row| !is_working(row));
        let holds = resting
            .filter_map(|row| Some(Hold::of(row.waiting.as_ref()?, &self.chain)))
            .collect();
        let turns: fn(&mut Self) -> &mut Turns = |sessions| &mut sessions.turns;
        working_view::follow(self, turns, Self::doings, working, cx);
        let chain = self.chain.clone();
        working_view::follow_waits(self, &chain, holds, cx);
    }

    pub(crate) fn ticked(&mut self, tip: &Tip, cx: &mut Context<Self>) {
        if self.waits.ticked(tip.height, tip.time) {
            cx.notify();
        }
    }

    fn read_more(&mut self, cx: &mut Context<Self>) {
        for pages in self.here.iter_mut().chain(&mut self.linked) {
            if pages.goes_on() {
                pages.more(cx);
            }
        }
    }

    fn doings(&self) -> Vec<Doing> {
        let working = self.working();
        working
            .map(|conversation| doing(self.turns.of(conversation)))
            .collect()
    }

    fn pages(&self) -> impl Iterator<Item = &Paged<BoundConversation, Sessions>> {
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

    fn rows(&self) -> Vec<&BoundConversation> {
        let mut rows: Vec<&BoundConversation> = Vec::new();
        for row in self.pages().flat_map(|pages| pages.rows()) {
            let held = rows
                .iter()
                .any(|kept| kept.conversation == row.conversation);
            if !held {
                rows.push(row);
            }
        }
        rows
    }

    fn working(&self) -> impl Iterator<Item = u64> {
        let rows = self.rows().into_iter();
        rows.filter(|row| is_working(row))
            .map(|row| row.conversation)
    }
}

fn is_working(row: &BoundConversation) -> bool {
    row.asking != Asking::Idle
}

fn doing(turn: Option<&TurnNow>) -> Doing {
    let state = match turn {
        Some(_) => ActivityState::Tools,
        None => ActivityState::Preparing,
    };
    Doing::of(&state, turn)
}

enum Standing {
    Working(String),
    Waiting(String),
    Resting,
}

impl Standing {
    fn of(
        row: &BoundConversation,
        turn: Option<&TurnNow>,
        account: &mut dyn FnMut(u64) -> String,
        waits: &Waits,
    ) -> Standing {
        if is_working(row) {
            return Standing::Working(doing(turn).words());
        }
        match &row.waiting {
            Some(wait) => {
                let mut names = Names {
                    account,
                    place: &|_| None,
                    waits,
                };
                let held = Hold::of(wait, waits.chain()).said(&mut names);
                Standing::Waiting(says!(
                    format!("waiting {held}"),
                    format!("{held} 기다리는 중")
                ))
            }
            None => Standing::Resting,
        }
    }

    fn words(&self) -> String {
        match self {
            Standing::Working(words) | Standing::Waiting(words) => design::capital(words),
            Standing::Resting => says!("Resting", "쉬는 중").into(),
        }
    }
}

impl Tasks {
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
        true => says!(format!("{every}+ sessions"), format!("세션 {every}개 이상")),
        false => says!(
            design::plural(every as u64, "session", "sessions"),
            format!("세션 {every}개")
        ),
    };
    match (every, working) {
        (_, 0) => said,
        (1, _) => says!(
            format!("{said}, working now"),
            format!("{said}, 지금 작업 중")
        ),
        (_, working) => says!(
            format!("{said}, {working} working now"),
            format!("{said}, {working}개 작업 중")
        ),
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
        if let Some(sessions) = &view.open.sessions {
            sessions.update(cx, Sessions::read_more);
        }
    });
    let more = facts::more(
        sessions.further(),
        ("more-sessions", says!("sessions", "세션")),
        look,
        more,
    );
    div().flex().flex_col().children(lines).children(more)
}

fn line(
    view: &Tasks,
    sessions: &Sessions,
    row: &BoundConversation,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let turn = sessions.turns.of(row.conversation);
    let mut account = |account| view.who(Some(account));
    let standing = Standing::of(row, turn, &mut account, &sessions.waits);
    let name = view.who(Some(row.agent));
    let model = row.kept.as_ref().map(|kept| kept.model.clone());
    let facts = [
        Some(says!(
            format!("Session {}", row.conversation),
            format!("세션 {}", row.conversation)
        )),
        model,
        moved_at(row.last_time).map(|last| {
            says!(
                format!("last active {}", design::date(last)),
                format!("마지막 활동: {}", design::date(last))
            )
        }),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    let heard = design::heard([name.clone(), standing.words(), facts.join(", ")]);
    let tint = match standing {
        Standing::Working(_) => theme.agent,
        Standing::Waiting(_) | Standing::Resting => theme.muted,
    };
    let link = working_view::work_link(&sessions.chain, row.agent, row.conversation);
    let address = link.clone();
    let open = cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| {
        if let Some(link) = &link {
            cx.host().open_link_beside(link);
        }
    });
    let said = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_type(sizes.said)
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .child(
            div()
                .text_type(sizes.line)
                .text_color(tint)
                .child(standing.words()),
        )
        .child(
            div()
                .text_type(sizes.small)
                .text_color(theme.muted)
                .child(facts.join(", ")),
        );
    let line = facts::lined(look)
        .id(format!("session-{}", row.conversation))
        .items_start()
        .py(space::SM)
        .child(design::face(view.face(row.agent), rem(FACE), theme))
        .child(said)
        .child(design::chevron(ladder, theme));
    design::pressed_row(line, ladder)
        .when_some(address, |line, address| line.resource(address))
        .role(Role::Link)
        .aria_label(heard)
        .focusable()
        .on_click(open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_says_what_it_does_and_one_at_rest_says_so() {
        assert_eq!(Standing::Working("thinking".into()).words(), "Thinking");
        assert_eq!(Standing::Resting.words(), says!("Resting", "쉬는 중"));
    }
}
