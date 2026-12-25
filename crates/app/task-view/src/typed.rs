//! What a person types of the opened task, from among its details: its title, its brief, a link to add.
//! Each belongs to the task it was typed of, and what was refused waits under that task's own field,
//! whichever task is open as the refusal lands.
use view::design::{Kind, rem, space};
use view::methods::Submit;
use view::prelude::*;
use view::{Div, TextField};

use crate::Tasks;
use crate::measures::OpenedLook;

const BRIEF_TALL: f64 = 160.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    Title,
    Brief,
    Link,
}

impl Field {
    fn id(self) -> &'static str {
        match self {
            Field::Title => "task-rename",
            Field::Brief => "task-brief",
            Field::Link => "task-link",
        }
    }

    fn line(self) -> &'static str {
        match self {
            Field::Title => "task-rename-open",
            Field::Brief => "task-brief-open",
            Field::Link => "task-link-open",
        }
    }

    fn named(self) -> &'static str {
        match self {
            Field::Title => "Title",
            Field::Brief => "What it is for, and what is done when it is done",
            Field::Link => "A link to a page, a file, a code change or a message",
        }
    }

    fn does(self) -> &'static str {
        match self {
            Field::Title => "Rename",
            Field::Brief => "Save",
            Field::Link => "Add",
        }
    }
}

/// A field from its opening until what was typed in it lands.
pub(crate) enum Typing {
    Typed {
        opened_on: String,
        over: Option<u64>,
        text: TextField,
        refused: Option<String>,
    },
    Sent {
        _ends: Task<()>,
    },
}

impl Typing {
    fn is_untried(&self) -> bool {
        matches!(self, Typing::Typed { refused: None, .. })
    }
}

fn op(task: u32, field: Field, over: Option<u64>, text: String) -> ::task_contract::Op {
    use ::task_contract::Op;
    match field {
        Field::Title => Op::Retitle { task, title: text },
        Field::Brief => Op::WriteBrief {
            task,
            brief: text,
            over,
        },
        Field::Link => Op::Link { task, link: text },
    }
}

impl Tasks {
    pub(crate) fn type_in(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = self.open.head().cloned() else {
            return;
        };
        let key = (task.id, field);
        match self.typed.get(&key) {
            Some(Typing::Typed { .. }) => return self.let_typed_go(task.id, field, window, cx),
            Some(Typing::Sent { .. }) => return,
            None => {}
        }
        let brief = self.open.told_brief();
        let (opened_on, over) = match field {
            Field::Title => (task.title.clone(), None),
            Field::Brief => (
                brief.map(|brief| brief.what.clone()).unwrap_or_default(),
                brief.map(|brief| brief.height),
            ),
            Field::Link => (String::new(), None),
        };
        let typed = Typing::Typed {
            text: TextField::new(opened_on.clone()),
            opened_on,
            over,
            refused: None,
        };
        self.typed.insert(key, typed);
        window.focus(field.id());
        cx.notify();
    }

    fn send_typed(&mut self, task: u32, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let key = (task, field);
        let Some(Typing::Typed {
            opened_on,
            over,
            text,
            ..
        }) = self.typed.get(&key)
        else {
            return;
        };
        let (opened_on, over) = (opened_on.clone(), *over);
        let text = text.text().trim().to_owned();
        if text == opened_on.trim() {
            return self.let_typed_go(task, field, window, cx);
        }
        let may_be_cleared = field == Field::Brief;
        let says_nothing = text.is_empty() && !may_be_cleared;
        if says_nothing {
            return;
        }
        let op = op(task, field, over, text.clone());
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let ends = cx.hear(sent, move |view: &mut Tasks, ended, cx| {
            match design::ended(&ended) {
                None => view.typed.remove(&key),
                refused => {
                    let typed = Typing::Typed {
                        opened_on,
                        over,
                        text: TextField::new(text),
                        refused,
                    };
                    view.typed.insert(key, typed)
                }
            };
            cx.notify();
        });
        self.typed.insert(key, Typing::Sent { _ends: ends });
        window.focus(field.line());
        cx.notify();
    }

    fn let_typed_go(
        &mut self,
        task: u32,
        field: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typed.remove(&(task, field));
        window.focus(field.line());
        cx.notify();
    }

    pub(crate) fn refused_typing(&self, task: u32) -> Option<&String> {
        let typed = [Field::Title, Field::Brief, Field::Link].into_iter();
        typed
            .filter_map(|field| self.typed.get(&(task, field)))
            .find_map(|typed| match typed {
                Typing::Typed { refused, .. } => refused.as_ref(),
                Typing::Sent { .. } => None,
            })
    }

    pub(crate) fn let_untried_words_go(&mut self) {
        self.typed.retain(|_, typed| !typed.is_untried());
    }
}

pub(crate) fn field(
    view: &Tasks,
    task: u32,
    field: Field,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let Typing::Typed { text, refused, .. } = view.typed.get(&(task, field))? else {
        return None;
    };
    let id = field.id();
    let send = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.send_typed(task, field, window, cx);
    });
    let cancel = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.let_typed_go(task, field, window, cx);
    });
    let typed = match field {
        Field::Brief => {
            let input = Textarea::new(id, text, field.named());
            let input = design::field(input, ladder, theme);
            div().h(rem(BRIEF_TALL)).flex().flex_col().child(input)
        }
        Field::Title | Field::Link => {
            let submit = cx.listener(move |view: &mut Tasks, _: &(), window, cx| {
                view.send_typed(task, field, window, cx);
            });
            let input = Input::new(id, text, field.named()).on_submit(submit);
            div().child(design::field(input, ladder, theme))
        }
    };
    let send = design::button(format!("{id}-save"), field.does(), ladder, theme, send);
    let cancel = design::button(format!("{id}-cancel"), "Cancel", ladder, theme, cancel);
    let refused = refused.clone().map(|said| {
        div()
            .id(format!("{id}-refused"))
            .text_type(sizes.small)
            .text_color(theme.danger)
            .child(said)
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .py(space::MD)
            .child(typed)
            .children(refused)
            .child(design::form_verbs(
                cancel.kind(Kind::Quiet),
                send.kind(Kind::Primary),
            )),
    )
}
