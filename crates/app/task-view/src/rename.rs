//! A task's rename: the pencil in its head puts the task's own title (not the status and number its
//! tab shows) in a field under the head and sends what was typed over it as `Retitle`. Each belongs to
//! the task it renames: a refusal waits under that task's field, whichever task is open as it lands.
use view::AnyElement;
use view::TextField;
use view::design::Ladder;
use view::methods::Submit;
use view::prelude::*;

use crate::Tasks;

const FIELD: &str = "task-rename";
pub(crate) const PENCIL: &str = "task-rename-start";

/// A task's rename, from the pencil until its title lands.
pub(crate) enum Renaming {
    Typed {
        /// The title the field opened on.
        opened_on: String,
        title: TextField,
        /// What the last try was refused for.
        refused: Option<String>,
    },
    Sent {
        _ends: Task<()>,
    },
}

impl Renaming {
    fn is_untried(&self) -> bool {
        matches!(self, Renaming::Typed { refused: None, .. })
    }
}

impl Tasks {
    pub(crate) fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.open.head().cloned() else {
            return;
        };
        if self.renames.contains_key(&task.id) {
            return;
        }
        let typed = Renaming::Typed {
            opened_on: task.title.clone(),
            title: TextField::new(task.title.clone()),
            refused: None,
        };
        self.renames.insert(task.id, typed);
        window.focus(FIELD);
        cx.notify();
    }

    pub(crate) fn retitle(&mut self, task: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Renaming::Typed {
            opened_on, title, ..
        }) = self.renames.get(&task)
        else {
            return;
        };
        let opened_on = opened_on.clone();
        let title = title.text().trim().to_owned();
        if title.is_empty() {
            return;
        }
        if title == opened_on.trim() {
            self.let_rename_go(task, window, cx);
            return;
        }
        let op = ::task_contract::Op::Retitle {
            task,
            title: title.clone(),
        };
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let ends = cx.hear(sent, move |view, ended, cx| {
            match design::ended(&ended) {
                None => view.renames.remove(&task),
                refused => {
                    let typed = Renaming::Typed {
                        opened_on,
                        title: TextField::new(title),
                        refused,
                    };
                    view.renames.insert(task, typed)
                }
            };
            cx.notify();
        });
        self.renames.insert(task, Renaming::Sent { _ends: ends });
        window.focus(PENCIL);
        cx.notify();
    }

    pub(crate) fn refused_rename(&self, task: u32) -> Option<&String> {
        match self.renames.get(&task)? {
            Renaming::Typed { refused, .. } => refused.as_ref(),
            Renaming::Sent { .. } => None,
        }
    }

    pub(crate) fn let_rename_go(&mut self, task: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.renames.remove(&task);
        window.focus(PENCIL);
        cx.notify();
    }

    pub(crate) fn let_untried_renames_go(&mut self) {
        self.renames.retain(|_, renaming| !renaming.is_untried());
    }
}

pub(crate) fn field(
    task: u32,
    title: &TextField,
    refused: Option<&String>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let submit =
        cx.listener(move |view: &mut Tasks, _: &(), window, cx| view.retitle(task, window, cx));
    let save = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.retitle(task, window, cx)
    });
    let cancel = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.let_rename_go(task, window, cx)
    });
    let input = Input::new(FIELD, title, "Title").on_submit(submit);
    let refused = refused.map(|said| crate::ui::caption(said.clone(), ladder, theme));
    let field = design::field(input, ladder, theme);
    let save = design::button("task-rename-save", "Rename", ladder, theme, save)
        .kind(design::Kind::Primary);
    let cancel = design::button("task-rename-cancel", "Cancel", ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    let stacks = ladder.touch || ladder.narrow;
    let row = match stacks {
        true => div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(field)
            .child(design::form_verbs(cancel, save)),
        false => div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(div().flex_1().min_w(px(0.)).child(field))
            .child(cancel)
            .child(save),
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row)
        .children(refused)
        .into_any_element()
}
