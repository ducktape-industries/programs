//! The sessions of the opened task: each agent conversation bound to its seat (harness BoundHere)
//! or linked to it by its harness link (StandingOf), a page at a time, how it stands, and what a
//! working one's turn is doing (TurnsNow).
use harness_contract::{ActivityState, Asking, BoundConversation, TurnNow, moved_at};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Paged};
use working_view::{Doing, Hold, Names, SaysWaits, Turns, Waits};

use crate::Tasks;
use crate::read::{here_page, linked_page};
use crate::ui::{caption, count};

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
    pub(crate) fn is_empty(&self) -> bool {
        self.rows().is_empty()
    }

    pub(crate) fn counted(&self) -> String {
        count(self.rows().len(), self.goes_on())
    }

    pub(crate) fn a_wait_moved(&mut self, height: u64, time: u64) -> bool {
        self.waits.ticked(height, time)
    }

    fn pages(&self) -> impl Iterator<Item = &Paged<BoundConversation, Tasks>> {
        self.here.iter().chain(&self.linked)
    }

    fn goes_on(&self) -> bool {
        self.pages().any(|pages| pages.goes_on())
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

    fn word(&self) -> &'static str {
        match self {
            Standing::Working(_) => "working",
            Standing::Waiting(_) => "waiting",
            Standing::Resting => "resting",
        }
    }

    fn words(&self) -> String {
        match self {
            Standing::Working(words) | Standing::Waiting(words) => words.clone(),
            Standing::Resting => "resting".into(),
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

pub(crate) fn section(
    view: &Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let sessions = &view.open.sessions;
    let mut list = div().flex().flex_col().gap(design::space::SM);
    for row in sessions.rows() {
        let turn = sessions.turns.of(row.conversation);
        let mut account = |account| view.who(Some(account));
        let standing = Standing::of(row, turn, &mut account, &sessions.waits);
        let name = view.who(Some(row.agent));
        let wearer = view.face(row.agent);
        let model = (row.kept.as_ref())
            .map_or_else(|| "no model yet".to_owned(), |kept| kept.model.clone());
        let last = moved_at(row.last_time);
        let last = last.map(|last| format!(" · last active {}", design::date(last)));
        let meta = format!("{} · {model}{}", standing.word(), last.unwrap_or_default());
        let tint = match standing {
            Standing::Working(_) => theme.agent,
            Standing::Waiting(_) | Standing::Resting => theme.muted,
        };
        let link = (view.chain.as_deref())
            .and_then(|chain| working_view::work_link(chain, row.agent, row.conversation));
        let open = cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| {
            if let Some(link) = &link {
                cx.host().open_link_beside(link);
            }
        });
        let named = format!("{name} · conversation {}", row.conversation);
        let heard = design::heard([named.clone(), standing.words(), meta.clone()]);
        let said = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .child(div().child(named))
            .child(div().text_color(tint).child(standing.words()))
            .child(caption(meta, ladder, theme));
        let raised = theme.surface_raised;
        let block = div()
            .id(format!("session-{}", row.conversation))
            .flex()
            .items_start()
            .gap(design::space::SM)
            .p(design::space::XS)
            .cursor_pointer()
            .hover(move |style| style.bg(raised))
            .child(design::face(wearer, ladder.icon_row, theme))
            .child(said);
        list = list.child(
            design::pressed_row(block, ladder)
                .role(Role::Button)
                .aria_label(heard)
                .focusable()
                .on_click(open),
        );
    }
    let more = sessions.goes_on().then(|| {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| read_more(view, cx));
        design::button("more-sessions", "More", ladder, theme, more).small()
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(crate::detail::titled("Sessions", 2, ladder, theme))
        .child(list)
        .children(more)
}
