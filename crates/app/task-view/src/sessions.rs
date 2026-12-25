//! The sessions of the opened task: each agent conversation bound to its seat (harness BoundHere)
//! or linked to it by its harness link (StandingOf), a page at a time, how it stands, and what a
//! working one's turn is doing (TurnsNow).
use harness_contract::{ActivityState, Asking, BoundConversation, TurnNow, moved_at};
use view::design::{Further, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};
use working_view::{Doing, Hold, Names, SaysWaits, Turns, Waits};

use crate::Tasks;
use crate::facts::{self, Fold, fold_line};
use crate::measures::OpenedLook;
use crate::read::{here_page, linked_page};

const FACE: f64 = 28.;

#[derive(Default)]
pub(crate) struct Sessions {
    here: Option<Paged<BoundConversation, Tasks>>,
    linked: Option<Paged<BoundConversation, Tasks>>,
    turns: Turns,
    waits: Waits,
}

impl SaysWaits for Tasks {
    fn waits(&mut self) -> &mut Waits {
        &mut self.open.sessions.waits
    }
}

impl Sessions {
    pub(crate) fn a_wait_moved(&mut self, height: u64, time: u64) -> bool {
        self.waits.ticked(height, time)
    }

    fn pages(&self) -> impl Iterator<Item = &Paged<BoundConversation, Tasks>> {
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
                Standing::Waiting(format!("waiting {held}"))
            }
            None => Standing::Resting,
        }
    }

    fn words(&self) -> String {
        match self {
            Standing::Working(words) | Standing::Waiting(words) => design::capital(words),
            Standing::Resting => "Resting".into(),
        }
    }
}

pub(crate) fn read(view: &mut Tasks, cx: &mut Context<Tasks>) {
    let (Some(task), Some(chain)) = (view.opened, view.chain.clone()) else {
        return;
    };
    view.open.sessions.here = Some(Paged::new(
        move |reading, after| here_page(reading.host(), task, after),
        |view: &mut Tasks| view.open.sessions.here.as_mut(),
        cx,
    ));
    view.open.sessions.linked = Some(Paged::new(
        move |reading, after| linked_page(reading.host(), chain.clone(), task, after),
        |view: &mut Tasks| view.open.sessions.linked.as_mut(),
        cx,
    ));
}

fn read_more(view: &mut Tasks, cx: &mut Context<Tasks>) {
    let Sessions { here, linked, .. } = &mut view.open.sessions;
    for pages in here.iter_mut().chain(linked) {
        if pages.goes_on() {
            pages.more(cx);
        }
    }
}

fn turns(view: &mut Tasks) -> &mut Turns {
    &mut view.open.sessions.turns
}

fn doings(view: &Tasks) -> Vec<Doing> {
    let sessions = &view.open.sessions;
    let working = sessions.working();
    working
        .map(|conversation| doing(sessions.turns.of(conversation)))
        .collect()
}

pub(crate) fn follow(view: &mut Tasks, cx: &mut Context<Tasks>) {
    let Some(chain) = view.chain.clone() else {
        return;
    };
    let working: Vec<u64> = view.open.sessions.working().collect();
    let rows = view.open.sessions.rows().into_iter();
    let holds = rows
        .filter(|row| !is_working(row))
        .filter_map(|row| Some(Hold::of(row.waiting.as_ref()?, &chain)))
        .collect();
    working_view::follow(view, turns, doings, working, cx);
    working_view::follow_waits(view, &chain, holds, cx);
}

const SESSIONS: &str = "sessions";

fn counted(sessions: &Sessions) -> String {
    let every = sessions.rows().len();
    let working = sessions.working().count();
    let said = match sessions.goes_on() {
        true => format!("{every}+ sessions"),
        false => design::plural(every as u64, "session", "sessions"),
    };
    match (every, working) {
        (_, 0) => said,
        (1, _) => format!("{said}, working now"),
        (_, working) => format!("{said}, {working} working now"),
    }
}

pub(crate) fn section(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let sessions = &view.open.sessions;
    if sessions.rows().is_empty() {
        return None;
    }
    let is_open = view.open.unfolded.contains(SESSIONS);
    let toggle =
        cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_card(SESSIONS, cx));
    let line = Fold {
        id: "task-sessions",
        icon: "square-terminal",
        said: counted(sessions),
        is_open,
    };
    let held = is_open.then(|| lines(view, look, cx));
    Some(
        div()
            .flex()
            .flex_col()
            .child(fold_line(line, look, toggle))
            .child(design::unfolded("task-sessions-held", held)),
    )
}

fn lines(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let sessions = &view.open.sessions;
    let lines: Vec<_> = (sessions.rows().into_iter())
        .map(|row| line(view, row, look, cx))
        .collect();
    let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| read_more(view, cx));
    let more = facts::more(
        sessions.further(),
        ("more-sessions", "sessions"),
        look,
        more,
    );
    div().flex().flex_col().children(lines).children(more)
}

fn line(
    view: &Tasks,
    row: &BoundConversation,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let sessions = &view.open.sessions;
    let turn = sessions.turns.of(row.conversation);
    let mut account = |account| view.who(Some(account));
    let standing = Standing::of(row, turn, &mut account, &sessions.waits);
    let name = view.who(Some(row.agent));
    let model = row.kept.as_ref().map(|kept| kept.model.clone());
    let facts = [
        Some(format!("Session {}", row.conversation)),
        model,
        moved_at(row.last_time).map(|last| format!("last active {}", design::date(last))),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    let heard = design::heard([name.clone(), standing.words(), facts.join(", ")]);
    let tint = match standing {
        Standing::Working(_) => theme.agent,
        Standing::Waiting(_) | Standing::Resting => theme.muted,
    };
    let link = (view.chain.as_deref())
        .and_then(|chain| working_view::work_link(chain, row.agent, row.conversation));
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
        .cursor_pointer()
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
        assert_eq!(Standing::Resting.words(), "Resting");
    }
}
