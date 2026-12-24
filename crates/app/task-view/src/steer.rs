//! What a person changes of the opened task among its details: who does it, and whether it is begun,
//! done, cancelled or open again. What refused the last change of a task stays under that task's own
//! controls until its next one.
use view::Div;
use view::design::{Kind, Ladder};
use view::methods::Submit;
use view::prelude::*;

use crate::whom::{self, Of};
use crate::{Head, Tasks, Word};

/// One step a person takes a task: its button's id, its words and the status it sets.
type Step = (&'static str, &'static str, Word);

const START: Step = ("task-start", "Start", Word::Active);
const DONE: Step = ("task-done", "Mark done", Word::Done);
const CANCEL: Step = ("task-cancel", "Cancel task", Word::Cancelled);
const REOPEN: Step = ("task-reopen", "Open again", Word::Todo);

fn steps(status: Word) -> &'static [Step] {
    match status {
        Word::Todo | Word::Waiting => &[START, DONE, CANCEL],
        Word::Active => &[DONE, CANCEL],
        Word::Done | Word::Cancelled => &[REOPEN],
    }
}

impl Tasks {
    fn put_in(&mut self, task: u32, status: Word, cx: &mut Context<Self>) {
        let status = status.into();
        self.change(task, ::task_contract::Op::SetStatus { task, status }, cx);
    }

    pub(crate) fn give(&mut self, owner: Option<u64>, cx: &mut Context<Self>) {
        let opened = self.open.head().filter(|task| task.owner != owner);
        if let Some(task) = opened.map(|task| task.id) {
            self.change(task, ::task_contract::Op::Assign { task, owner }, cx);
        }
    }

    fn change(&mut self, task: u32, op: ::task_contract::Op, cx: &mut Context<Self>) {
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        cx.hear(sent, move |view, ended, cx| {
            match design::ended(&ended) {
                Some(refused) => view.refusals.insert(task, refused),
                None => view.refusals.remove(&task),
            };
            cx.notify();
        })
        .detach();
    }
}

fn step(
    task: u32,
    (id, said, status): Step,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.put_in(task, status, cx);
    });
    let button = design::button(id, said, ladder, theme, pressed).small();
    let button = match status {
        Word::Cancelled => button.kind(Kind::Quiet),
        Word::Active | Word::Waiting | Word::Todo | Word::Done => button,
    };
    button.into_any_element()
}

pub(crate) fn controls(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    view.account?;
    let id = task.id;
    let steps = steps(task.status).iter();
    let steps = steps.map(|one| step(id, *one, ladder, theme, cx));
    let steps = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(steps.collect::<Vec<_>>());
    let refused = view.refusals.get(&id).map(|said| {
        crate::ui::caption(said.clone(), ladder, theme)
            .id("task-refused")
            .text_color(theme.danger)
    });
    let who = whom::control(view, Of::Opened, task.owner, ladder, theme, cx);
    let controls = div()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(who.max_w(px(design::width::SIDE as f32)))
        .child(steps)
        .children(refused);
    Some(controls)
}
