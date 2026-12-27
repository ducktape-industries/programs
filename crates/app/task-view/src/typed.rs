//! What a person types of the opened task, from among its details: its title, its brief, a link to add.
//! Each belongs to the task it was typed of, and what was refused waits under that task's own field,
//! whichever task is open as the refusal lands.
use view::design::{Kind, rem, space};
use view::methods::Submit;
use view::prelude::*;
use view::{Div, Stateful, TextField};

use crate::Tasks;
use crate::measures::OpenedLook;
use crate::out::Out;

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
            Field::Title => says!("Title", "제목"),
            Field::Brief => says!(
                "What it is for, and what is done when it is done",
                "할 일의 목적과 완료 기준"
            ),
            Field::Link => says!(
                "A link to a page, a file, a code change or a message",
                "페이지·파일·변경안·메시지 링크"
            ),
        }
    }

    fn does(self) -> &'static str {
        match self {
            Field::Title => says!("Rename", "제목 바꾸기"),
            Field::Brief => says!("Save", "저장"),
            Field::Link => says!("Add", "추가"),
        }
    }
}

/// A field from its opening until what was sent from it is over.
pub(crate) struct Typing {
    opened_on: String,
    over: Option<u64>,
    text: TextField,
    stands: Stands,
}

enum Stands {
    Typed { refused: Option<String> },
    Sent(Out),
}

impl Typing {
    fn is_untried(&self) -> bool {
        matches!(self.stands, Stands::Typed { refused: None })
    }

    fn is_sent(&self) -> bool {
        matches!(self.stands, Stands::Sent(_))
    }

    fn refused(&self) -> Option<&String> {
        match &self.stands {
            Stands::Typed { refused } => refused.as_ref(),
            Stands::Sent(_) => None,
        }
    }

    fn awaits_a_read(&self) -> bool {
        matches!(&self.stands, Stands::Sent(out) if out.awaits_a_read())
    }

    fn is_read(&self) -> bool {
        matches!(&self.stands, Stands::Sent(out) if out.is_read())
    }

    fn may_be_sent(&self, field: Field) -> bool {
        let may_be_cleared = field == Field::Brief && !self.opened_on.trim().is_empty();
        may_be_cleared || !self.text.text().trim().is_empty()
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
            Some(typed) if typed.is_sent() => return,
            Some(_) => return self.let_typed_go(task.id, field, window, cx),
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
        let typed = Typing {
            text: TextField::new(opened_on.clone()),
            opened_on,
            over,
            stands: Stands::Typed { refused: None },
        };
        self.typed.insert(key, typed);
        window.focus(field.id());
        cx.notify();
    }

    fn send_typed(&mut self, task: u32, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let key = (task, field);
        let typed = self.typed.get(&key).filter(|typed| !typed.is_sent());
        let Some(typed) = typed.filter(|typed| typed.may_be_sent(field)) else {
            return;
        };
        let text = typed.text.text().trim().to_owned();
        if text == typed.opened_on.trim() {
            return self.let_typed_go(task, field, window, cx);
        }
        let op = op(task, field, typed.over, text);
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let ends = cx.hear(sent, move |view: &mut Tasks, ended, cx| {
            let refused = design::ended(&ended);
            if refused.is_none() {
                view.typing_landed(task, field, cx);
            } else if let Some(typed) = view.typed.get_mut(&key) {
                typed.stands = Stands::Typed { refused };
            }
            cx.notify();
        });
        if let Some(typed) = self.typed.get_mut(&key) {
            typed.stands = Stands::Sent(Out::Sent { _ends: ends });
        }
        window.focus(field.line());
        cx.notify();
    }

    fn typing_landed(&mut self, task: u32, field: Field, cx: &mut Context<Self>) {
        if let Some(out) = self.typing_out(task, field) {
            out.lands();
        }
        match field {
            Field::Title => self.read_head_again(task, cx),
            Field::Brief => self.read_brief_again(task, cx),
            Field::Link => {
                self.typed.remove(&(task, field));
            }
        }
    }

    fn typing_out(&mut self, task: u32, field: Field) -> Option<&mut Out> {
        match &mut self.typed.get_mut(&(task, field))?.stands {
            Stands::Sent(out) => Some(out),
            Stands::Typed { .. } => None,
        }
    }

    pub(crate) fn typing_awaits_a_read(&self, task: u32, field: Field) -> bool {
        let typed = self.typed.get(&(task, field));
        typed.is_some_and(Typing::awaits_a_read)
    }

    pub(crate) fn typing_begins_a_read(&mut self, task: u32, field: Field) {
        if let Some(out) = self.typing_out(task, field) {
            out.begins_a_read();
        }
    }

    pub(crate) fn typing_was_read(&mut self, task: u32, field: Field) -> bool {
        let key = (task, field);
        let is_over = self.typed.get(&key).is_some_and(Typing::is_read);
        if is_over {
            self.typed.remove(&key);
        }
        is_over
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
            .find_map(Typing::refused)
    }

    pub(crate) fn is_typed(&self, task: u32, field: Field) -> bool {
        self.typed.contains_key(&(task, field))
    }

    pub(crate) fn is_sending(&self, task: u32, field: Field) -> bool {
        self.typed.get(&(task, field)).is_some_and(Typing::is_sent)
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
) -> Option<Stateful<Div>> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let typing = view.typed.get(&(task, field))?;
    let (text, is_sent) = (&typing.text, typing.is_sent());
    let id = field.id();
    let send = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.send_typed(task, field, window, cx);
    });
    let cancel = cx.listener(move |view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.let_typed_go(task, field, window, cx);
    });
    let typed = match field {
        Field::Brief => {
            let input = Textarea::new(id, text, field.named()).disabled(is_sent);
            let input = design::field_box(input, ladder, theme);
            div().child(input.w_full().h(rem(BRIEF_TALL)))
        }
        Field::Title | Field::Link => {
            let submit = cx.listener(move |view: &mut Tasks, _: &(), window, cx| {
                view.send_typed(task, field, window, cx);
            });
            let input = Input::new(id, text, field.named())
                .disabled(is_sent)
                .on_submit(submit);
            div().child(design::field(input, ladder, theme))
        }
    };
    let send = design::button(format!("{id}-save"), field.does(), ladder, theme, send);
    let cancel = design::button(
        format!("{id}-cancel"),
        says!("Cancel", "취소"),
        ladder,
        theme,
        cancel,
    );
    let refused = typing.refused().cloned().map(|said| {
        div()
            .id(format!("{id}-refused"))
            .text_type(sizes.small)
            .text_color(theme.danger)
            .child(said)
    });
    Some(
        div()
            .id(format!("{id}-form"))
            .motion(design::comes_once_open())
            .flex()
            .flex_col()
            .gap(space::SM)
            .py(space::MD)
            .child(typed)
            .children(refused)
            .child(design::form_verbs(
                cancel.kind(Kind::Quiet).enabled(!is_sent),
                send.kind(Kind::Primary)
                    .enabled(typing.may_be_sent(field))
                    .busy(is_sent),
            )),
    )
}
