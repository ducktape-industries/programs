//! The sessions of the opened task: each agent conversation bound to its seat (harness BoundHere)
//! or linked to it by its harness link (StandingOf), how it stands, and what a working one's turn
//! is doing (TurnsNow).
use harness_contract::{ActivityState, Asking, BoundConversation, PageRequest, TurnNow};
use view::Div;
use view::design::Ladder;
use view::prelude::*;
use working_view::{Doing, Hold, Names, SaysWaits, Turns, Waits};

use crate::ui::caption;
use crate::{PAGE, Tasks};

#[derive(Default)]
pub(crate) struct Sessions {
    here: Reread<Vec<BoundConversation>>,
    linked: Reread<Vec<BoundConversation>>,
    turns: Turns,
    waits: Waits,
}

impl SaysWaits for Tasks {
    fn waits(&mut self) -> &mut Waits {
        &mut self.sessions.waits
    }
}

impl Sessions {
    pub(crate) fn count(&self) -> usize {
        self.rows().len()
    }

    pub(crate) fn a_wait_moved(&mut self, height: u64, time: u64) -> bool {
        self.waits.ticked(height, time)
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
        let asking = row.asking != Asking::Idle;
        if asking {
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
    read_here(view, task, cx);
    read_linked(view, task, cx);
}

fn read_here(view: &mut Tasks, task: u32, cx: &mut Context<Tasks>) {
    cx.reread_then(
        view,
        |view| &mut view.sessions.here,
        move |_, reading| {
            let read = reading.host().query(here_ask(task));
            async move { read.await.map(|page| page.items) }
        },
        move |view, cx| read_here(view, task, cx),
        follow_turns,
    );
}

fn read_linked(view: &mut Tasks, task: u32, cx: &mut Context<Tasks>) {
    cx.reread_then(
        view,
        |view| &mut view.sessions.linked,
        move |_, reading| {
            let host = reading.host();
            async move {
                let linked = crate::read::linked_conversations(host.clone(), task).await?;
                if linked.is_empty() {
                    return Ok(Vec::new());
                }
                host.query(linked_ask(linked)).await.map(|page| page.items)
            }
        },
        move |view, cx| read_linked(view, task, cx),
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

fn follow_holds(view: &mut Tasks, rows: &[BoundConversation], cx: &mut Context<Tasks>) {
    let chain = view.chain.clone().unwrap_or_default();
    let holds = (rows.iter())
        .filter(|row| row.asking == Asking::Idle)
        .filter_map(|row| Some(Hold::of(row.waiting.as_ref()?, &chain)))
        .collect();
    working_view::follow_waits(view, &chain, holds, cx);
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
    follow_holds(view, &rows, cx);
    let waits = std::mem::take(&mut view.sessions.waits);
    let standings: Vec<Standing> = (rows.iter())
        .map(|row| {
            let turn = view.sessions.turns.of(row.conversation).cloned();
            let mut account = |account| view.who(Some(account), cx);
            Standing::of(row, turn.as_ref(), &mut account, &waits)
        })
        .collect();
    view.sessions.waits = waits;
    let mut list = div().flex().flex_col().gap(design::space::SM);
    for (row, standing) in rows.into_iter().zip(standings) {
        let name = view.who(Some(row.agent), cx);
        let wearer = view.face(row.agent, cx);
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
            .child(design::face(wearer, ladder.icon_row, theme))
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
