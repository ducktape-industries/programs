//! What a person changes of the opened task among its details: whether it is begun, done, cancelled or
//! open again, its title, its brief and its links, and its card on the lock screen. What refused the
//! last change of a task stays under that task's own acts until its next one.
use view::design::{rem, space};
use view::methods::Submit;
use view::prelude::*;
use view::{Div, Stateful};

use crate::facts::lined;
use crate::measures::OpenedLook;
use crate::typed::{self, Field};
use crate::{Head, Tasks, Word};

/// One act on a task, as its line in the details says it.
#[derive(Clone, Copy)]
struct Act {
    id: &'static str,
    icon: &'static str,
    said: &'static str,
    does: Does,
}

#[derive(Clone, Copy, PartialEq)]
enum Does {
    Sets(Word),
    Types(Field),
    Card,
}

const START: Act = Act {
    id: "task-start",
    icon: "play",
    said: "Start",
    does: Does::Sets(Word::Active),
};
const DONE: Act = Act {
    id: "task-done",
    icon: "circle-check",
    said: "Mark done",
    does: Does::Sets(Word::Done),
};
const CANCEL: Act = Act {
    id: "task-cancel",
    icon: "x",
    said: "Cancel task",
    does: Does::Sets(Word::Cancelled),
};
const REOPEN: Act = Act {
    id: "task-reopen",
    icon: "rotate-ccw",
    said: "Open again",
    does: Does::Sets(Word::Todo),
};
const RENAME: Act = Act {
    id: "task-rename-open",
    icon: "pencil",
    said: "Rename",
    does: Does::Types(Field::Title),
};
const WRITE_BRIEF: Act = Act {
    id: "task-brief-open",
    icon: "file-text",
    said: "Write a brief",
    does: Does::Types(Field::Brief),
};
const CHANGE_BRIEF: Act = Act {
    said: "Change the brief",
    ..WRITE_BRIEF
};
const ADD_LINK: Act = Act {
    id: "task-link-open",
    icon: "link",
    said: "Add a link",
    does: Does::Types(Field::Link),
};

fn acts_on(view: &Tasks, task: &Head) -> Vec<Act> {
    let card = view.card_word(task).map(|said| Act {
        id: "task-card",
        icon: "bell",
        said,
        does: Does::Card,
    });
    if view.account().is_none() {
        return card.into_iter().collect();
    }
    let first: &[Act] = match task.status {
        Word::Todo | Word::Waiting => &[START, DONE],
        Word::Active => &[DONE],
        Word::Done | Word::Cancelled => &[REOPEN],
    };
    let brief = match view.open.told_brief() {
        Some(_) => CHANGE_BRIEF,
        None => WRITE_BRIEF,
    };
    let is_over = matches!(task.status, Word::Done | Word::Cancelled);
    let first = first.iter().copied().chain([RENAME, brief, ADD_LINK]);
    first
        .chain(card)
        .chain((!is_over).then_some(CANCEL))
        .collect()
}

impl Tasks {
    fn act(&mut self, task: u32, does: Does, window: &mut Window, cx: &mut Context<Self>) {
        match does {
            Does::Sets(status) => self.put_in(task, status, cx),
            Does::Types(field) => self.type_in(field, window, cx),
            Does::Card => self.press_card(task, cx),
        }
    }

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

fn line(task: u32, act: Act, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.act(task, act.does, window, cx);
    });
    let (ink, mark) = match act.does == Does::Sets(Word::Cancelled) {
        true => (theme.danger, theme.danger),
        false => (theme.foreground, theme.muted),
    };
    let raised = theme.surface;
    let line = lined(look)
        .id(act.id)
        .cursor_pointer()
        .hover(move |style| style.bg(raised))
        .text_color(ink)
        .child(design::icon(act.icon, ladder.icon_row).text_color(mark))
        .child(act.said);
    design::pressed_row(line, ladder)
        .role(Role::Button)
        .aria_label(act.said)
        .focusable()
        .on_click(pressed)
}

pub(crate) fn acts(
    view: &Tasks,
    task: &Head,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let id = task.id;
    let acts = acts_on(view, task);
    if acts.is_empty() {
        return None;
    }
    let acts = acts.into_iter().map(|act| {
        let field = match act.does {
            Does::Types(field) => typed::field(view, id, field, look, cx),
            Does::Sets(_) | Does::Card => None,
        };
        let held = design::unfolded(format!("{}-held", act.id), field);
        div()
            .flex()
            .flex_col()
            .child(line(id, act, look, cx))
            .child(held)
    });
    let acts: Vec<_> = acts.collect();
    let card = view.card_refused.as_ref();
    let card = card.filter(|refused| refused.task == id);
    let card = card.map(|refused| {
        refused_line("task-card-refused", &refused.said, look)
            .role(Role::Alert)
            .aria_live(view::accesskit::Live::Assertive)
    });
    Some(
        div()
            .flex()
            .flex_col()
            .pt(rem(12.))
            .children(acts)
            .children(card)
            .children(refused(view, id, look)),
    )
}

fn refused_line(id: &'static str, said: &str, look: &OpenedLook) -> Stateful<Div> {
    let OpenedLook { sizes, theme, .. } = look;
    div()
        .id(id)
        .pt(space::SM)
        .text_type(sizes.small)
        .text_color(theme.danger)
        .child(said.to_owned())
}

pub(crate) fn refused(view: &Tasks, task: u32, look: &OpenedLook) -> Option<Stateful<Div>> {
    let said = view.refusals.get(&task)?;
    Some(refused_line("task-refused", said, look))
}

pub(crate) fn reopen(
    task: u32,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> impl IntoElement + use<> {
    let OpenedLook { ladder, theme, .. } = look;
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.put_in(task, Word::Todo, cx);
    });
    design::button("task-open-again", REOPEN.said, ladder, theme, pressed)
}
