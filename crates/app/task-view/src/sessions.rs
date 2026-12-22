//! The sessions of the opened task: each agent conversation bound to its seat (harness BoundHere)
//! or linked to it by its harness link (StandingOf), how it stands, and what a working one's turn
//! is doing (WorkingTurns); each read stands, so harness answers again as they move.
use harness_contract::{ActivityState, Asking, BoundConversation, PageRequest, WorkingTurn};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Live};
use working_view::{Doing, Hold, Names, Turns};

use crate::ui::caption;
use crate::{PAGE, Tasks};

#[derive(Default)]
pub(crate) struct Sessions {
    here: Live<Vec<BoundConversation>>,
    linked: Live<Vec<BoundConversation>>,
    turns: Turns,
}

impl Sessions {
    pub(crate) fn count(&self) -> usize {
        self.rows().len()
    }

    fn rows(&self) -> Vec<BoundConversation> {
        let mut rows: Vec<BoundConversation> = self.here.ready().cloned().unwrap_or_default();
        for row in self.linked.ready().into_iter().flatten() {
            let held = rows
                .iter()
                .any(|kept| kept.conversation == row.conversation);
            if !held {
                rows.push(row.clone());
            }
        }
        rows
    }
}

fn doing(turn: Option<&WorkingTurn>) -> Doing {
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
        turn: Option<&WorkingTurn>,
        account: &mut dyn FnMut(u64) -> String,
    ) -> Standing {
        let asking = row.asking != Asking::Idle;
        if asking {
            return Standing::Working(doing(turn).words());
        }
        match &row.waiting {
            Some(wait) => {
                let mut names = Names {
                    account,
                    place: &|_| None,
                };
                let hold = Hold::of(wait).said(&mut names);
                Standing::Waiting(format!("waiting on {hold}"))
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

fn here_ask(task: u32) -> harness_contract::ask::BoundHere {
    harness_contract::ask::BoundHere {
        at: conversations_contract::Address::in_thread(::task_contract::resource(task), None),
        page: PageRequest::first(PAGE),
    }
}

fn linked_ask(conversations: Vec<u64>) -> harness_contract::ask::StandingOf {
    harness_contract::ask::StandingOf {
        conversations,
        page: PageRequest::first(PAGE),
    }
}

fn turns(view: &mut Tasks) -> &mut Turns {
    &mut view.sessions.turns
}

pub(crate) fn stand(view: &mut Tasks, task: u32, cx: &mut Context<Tasks>) {
    cx.live_then(
        view,
        |view| &mut view.sessions.here,
        here_ask(task),
        |page| Some(page.items),
        move |view, cx| read_here(view, task, cx),
        follow_turns,
    );
    let host = cx.host();
    cx.spawn(async move |view, cx| {
        let linked = crate::read::linked_conversations(host, task).await;
        let _ = view.update(cx, |view, cx| view.linked_landed(task, linked, cx));
    })
    .detach();
}

fn read_here(view: &mut Tasks, task: u32, cx: &mut Context<Tasks>) {
    cx.reread_then(
        view,
        |view| &mut *view.sessions.here,
        move |_, cx| {
            let read = cx.host().query(here_ask(task));
            async move { read.await.map(|page| page.items) }
        },
        move |view, cx| read_here(view, task, cx),
        follow_turns,
    );
}

fn read_linked(view: &mut Tasks, linked: Vec<u64>, cx: &mut Context<Tasks>) {
    let again = linked.clone();
    cx.reread_then(
        view,
        |view| &mut *view.sessions.linked,
        move |_, cx| {
            let read = cx.host().query(linked_ask(linked.clone()));
            async move { read.await.map(|page| page.items) }
        },
        move |view, cx| read_linked(view, again.clone(), cx),
        follow_turns,
    );
}

fn follow_turns(view: &mut Tasks, cx: &mut Context<Tasks>) {
    let working: Vec<u64> = (view.sessions.rows().iter())
        .filter(|row| row.asking != Asking::Idle)
        .map(|row| row.conversation)
        .collect();
    working_view::follow(view, turns, doings, working, cx);
}

fn doings(view: &Tasks) -> Vec<Doing> {
    (view.sessions.rows().iter())
        .filter(|row| row.asking != Asking::Idle)
        .map(|row| doing(view.sessions.turns.of(row.conversation)))
        .collect()
}

impl Tasks {
    fn linked_landed(&mut self, task: u32, read: Result<Vec<u64>, Error>, cx: &mut Context<Self>) {
        let linked = match read {
            Ok(linked) => linked,
            Err(refused) => return cx.log_refused("the task's conversation links", &refused),
        };
        let elsewhere = self.opened != Some(task);
        if elsewhere {
            return;
        }
        if linked.is_empty() {
            return;
        }
        let again = linked.clone();
        cx.live_then(
            self,
            |view| &mut view.sessions.linked,
            linked_ask(linked),
            |page| Some(page.items),
            move |view, cx| read_linked(view, again.clone(), cx),
            follow_turns,
        );
    }
}

pub(crate) fn section(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let rows = view.sessions.rows();
    if rows.is_empty() {
        return None;
    }
    let mut list = div().flex().flex_col().gap(design::space::SM);
    for row in rows {
        let name = view.who(Some(row.agent), cx);
        let turn = view.sessions.turns.of(row.conversation).cloned();
        let standing = Standing::of(&row, turn.as_ref(), &mut |account| {
            view.who(Some(account), cx)
        });
        let model = (row.kept.as_ref())
            .map_or_else(|| "no model yet".to_owned(), |kept| kept.model.clone());
        let meta = format!(
            "{} · {model} · last active {}",
            standing.word(),
            design::date(row.last_time)
        );
        let tint = match standing {
            Standing::Working(_) => theme.agent,
            Standing::Waiting(_) | Standing::Resting => theme.muted,
        };
        let link = (view.chain.as_deref())
            .and_then(|chain| working_view::work_link(chain, row.agent, row.conversation));
        let open = cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| {
            if let Some(link) = &link {
                cx.host().open_link_pane(link);
            }
        });
        let said = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .child(div().child(format!("{name} · conversation {}", row.conversation)))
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
            .child(design::avatar(&name, ladder.icon_row, theme))
            .child(said);
        list = list.child(
            design::pressed(block, ladder)
                .role(Role::Button)
                .aria_label(format!("Open {name}'s conversation {}", row.conversation))
                .focusable()
                .on_click(open),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(caption("Sessions", ladder, theme))
            .child(list),
    )
}
