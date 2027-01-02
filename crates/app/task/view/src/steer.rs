//! What a person changes of the opened task among its details: whether it is begun, done, cancelled or
//! open again, its title, its brief and its links, and its card on the lock screen. What refused the
//! last change of a task stays under that task's own acts until its next one. One change of a task is
//! on its way at a time: its line says so, and the others wait.
use view::design::{rem, space};
use view::methods::Submit;
use view::prelude::*;
use view::{Div, Stateful};

use crate::facts::lined;
use crate::measures::OpenedLook;
use crate::out::Out;
use crate::typed::{self, Field};
use crate::{Head, Tasks, Word};

/// What a change on its way puts a task in, or that it gives it to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Change {
    Status(Word),
    Owner,
}

pub(crate) struct Changing {
    change: Change,
    out: Out,
}

/// One act on a task, as its line in the details says it.
#[derive(Clone, Copy)]
struct Act {
    id: &'static str,
    icon: &'static str,
    said: Words,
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
    said: crate::sentences::start,
    does: Does::Sets(Word::Active),
};
const DONE: Act = Act {
    id: "task-done",
    icon: "circle-check",
    said: crate::sentences::mark_done,
    does: Does::Sets(Word::Done),
};
const CANCEL: Act = Act {
    id: "task-cancel",
    icon: "x",
    said: crate::sentences::cancel_task,
    does: Does::Sets(Word::Cancelled),
};
const REOPEN: Act = Act {
    id: "task-reopen",
    icon: "rotate-ccw",
    said: crate::sentences::open_again,
    does: Does::Sets(Word::Todo),
};
const RENAME: Act = Act {
    id: "task-rename-open",
    icon: "pencil",
    said: crate::sentences::rename,
    does: Does::Types(Field::Title),
};
const WRITE_BRIEF: Act = Act {
    id: "task-brief-open",
    icon: "file-text",
    said: crate::sentences::write_brief,
    does: Does::Types(Field::Brief),
};
const CHANGE_BRIEF: Act = Act {
    said: crate::sentences::change_brief,
    ..WRITE_BRIEF
};
const ADD_LINK: Act = Act {
    id: "task-link-open",
    icon: "link",
    said: crate::sentences::add_link,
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
        Word::Todo | Word::Waiting => &[DONE, START],
        Word::Active => &[DONE],
        Word::Done | Word::Cancelled => &[REOPEN],
    };
    let brief = match view.open.brief.ready() {
        Some(Some(_)) => Some(CHANGE_BRIEF),
        Some(None) => Some(WRITE_BRIEF),
        None => view.is_typed(task.id, Field::Brief).then_some(CHANGE_BRIEF),
    };
    let is_over = matches!(task.status, Word::Done | Word::Cancelled);
    let typed = [Some(RENAME), brief, Some(ADD_LINK)].into_iter().flatten();
    let finishes = |act: &Act| matches!(act.does, Does::Sets(Word::Done | Word::Cancelled));
    (first.iter().copied())
        .chain(typed)
        .chain(card)
        .chain((!is_over).then_some(CANCEL))
        .filter(|act| task.open_until.is_none() || !finishes(act))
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
        let op = ::task_contract::Op::SetStatus {
            task,
            status: status.into(),
        };
        self.change(task, Change::Status(status), op, cx);
    }

    pub(crate) fn give(&mut self, owner: Option<u64>, cx: &mut Context<Self>) {
        let opened = self.open.head().filter(|task| task.owner != owner);
        if let Some(task) = opened.map(|task| task.id) {
            let op = ::task_contract::Op::Assign { task, owner };
            self.change(task, Change::Owner, op, cx);
        }
    }

    pub(crate) fn changing(&self, task: u32) -> Option<Change> {
        self.changing.get(&task).map(|changing| changing.change)
    }

    fn change(
        &mut self,
        task: u32,
        change: Change,
        op: ::task_contract::Op,
        cx: &mut Context<Self>,
    ) {
        if self.changing.contains_key(&task) {
            return;
        }
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let ends = cx.hear(sent, move |view: &mut Tasks, ended, cx| {
            match design::ended(&ended) {
                Some(refused) => {
                    view.changing.remove(&task);
                    view.refusals.insert(task, refused);
                }
                None => view.change_landed(task, cx),
            }
            cx.notify();
        });
        self.refusals.remove(&task);
        let changing = Changing {
            change,
            out: Out::Sent { _ends: ends },
        };
        self.changing.insert(task, changing);
        cx.notify();
    }

    fn change_landed(&mut self, task: u32, cx: &mut Context<Self>) {
        if let Some(changing) = self.changing.get_mut(&task) {
            changing.out.lands();
        }
        self.read_head_again(task, cx);
    }

    pub(crate) fn change_awaits_a_read(&self, task: u32) -> bool {
        let changing = self.changing.get(&task);
        changing.is_some_and(|changing| changing.out.awaits_a_read())
    }

    pub(crate) fn change_begins_a_read(&mut self, task: u32) {
        if let Some(changing) = self.changing.get_mut(&task) {
            changing.out.begins_a_read();
        }
    }

    pub(crate) fn change_was_read(&mut self, task: u32) -> bool {
        let changing = self.changing.get(&task);
        let is_over = changing.is_some_and(|changing| changing.out.is_read());
        if is_over {
            self.changing.remove(&task);
        }
        is_over
    }
}

fn line(
    view: &Tasks,
    task: u32,
    act: Act,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let change = view.changing(task);
    let is_under_way = matches!(act.does, Does::Sets(word) if change == Some(Change::Status(word)));
    let waits = match act.does {
        Does::Sets(_) => change.is_some(),
        Does::Types(field) => view.is_sending(task, field),
        Does::Card => false,
    };
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.act(task, act.does, window, cx);
    });
    let (ink, mark) = match act.does {
        _ if waits && !is_under_way => (theme.faint, theme.faint),
        Does::Sets(Word::Cancelled) => (theme.danger, theme.danger),
        _ => (theme.foreground, theme.muted),
    };
    let raised = theme.surface;
    let under_way = is_under_way.then(|| design::spinner_toned("busy", act.said, ink));
    let line = lined(look)
        .id(act.id)
        .role(Role::Button)
        .aria_label(act.said)
        .focusable()
        .text_color(ink)
        .child(design::icon(act.icon, ladder.icon_row).text_color(mark))
        .child(act.said);
    match waits {
        true => line
            .aria_disabled(true)
            .aria_busy(is_under_way)
            .children(under_way),
        false => design::pressed_row(line, ladder)
            .hover(move |style| style.bg(raised))
            .on_click(pressed),
    }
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
            .child(line(view, id, act, look, cx))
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
    view: &Tasks,
    task: u32,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> impl IntoElement + use<> {
    let OpenedLook { ladder, theme, .. } = look;
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.put_in(task, Word::Todo, cx);
    });
    let change = view.changing(task);
    let is_under_way = change == Some(Change::Status(Word::Todo));
    design::button("task-open-again", REOPEN.said, ladder, theme, pressed)
        .enabled(change.is_none() || is_under_way)
        .busy(is_under_way)
}
