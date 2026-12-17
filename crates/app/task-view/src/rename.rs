//! What the sidebar asks of a task (`host.act_asks`): a rename, written in the task's head over its
//! own title (not the status and number its tab shows) and sent as `Retitle`; answered once on
//! `host.acted`, when the op lands, the task cannot be read, or the person lets it go.
use view::AnyElement;
use view::TextField;
use view::act::Acting;
use view::design::Ladder;
use view::methods::{ActAsk, Submit};
use view::prelude::*;

use crate::Tasks;

/// A rename asked of the opened task: its title's field once its head is read, and its ask.
pub(crate) struct Renaming {
    pub(crate) task: u32,
    pub(crate) field: Option<TextField>,
    acting: Acting,
}

impl Tasks {
    pub(crate) fn act_asked(&mut self, ask: ActAsk, cx: &mut Context<Self>) {
        let acting = Acting::new(cx.host().clone(), ask.ask);
        let (Ok(task), "rename") = (ask.item.parse::<u32>(), ask.action.as_str()) else {
            return acting.refused(format!("Tasks has no {} of {}.", ask.action, ask.item));
        };
        self.open(Some(task), cx);
        self.renaming = Some(Renaming {
            task,
            field: None,
            acting,
        });
        self.settle_rename();
        cx.notify();
    }

    pub(crate) fn settle_rename(&mut self) {
        let waiting = (self.renaming.as_ref()).is_some_and(|renaming| renaming.field.is_none());
        if !waiting {
            return;
        }
        let refused = match &*self.task {
            Loadable::Ready(Some(head)) | Loadable::Reloading(Some(head), _) => {
                let field = TextField::new(head.title.clone());
                if let Some(renaming) = &mut self.renaming {
                    renaming.field = Some(field);
                }
                return;
            }
            Loadable::Ready(None) | Loadable::Reloading(None, _) => {
                format!("No task {}.", self.opened.unwrap_or_default())
            }
            Loadable::Failed(refusal) => design::sentence(refusal),
            _ => return,
        };
        if let Some(renaming) = self.renaming.take() {
            renaming.acting.refused(refused);
        }
    }

    pub(crate) fn retitle(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        let field = renaming.field.as_ref();
        let title = field.map_or_else(String::new, |field| field.text().trim().to_owned());
        if title.is_empty() {
            self.renaming = Some(renaming);
            return;
        }
        let op = ::task::Op::Retitle {
            task: renaming.task,
            title,
        };
        let sent = cx.host().ask::<Submit<::task::Task>>(op);
        let acting = renaming.acting;
        cx.land(sent, move |view, sent, cx| {
            match design::failure(&sent) {
                None => acting.done(),
                Some(said) => acting.refused(said),
            }
            view.reread_task(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn let_rename_go(&mut self, cx: &mut Context<Self>) {
        self.renaming = None;
        cx.notify();
    }
}

pub(crate) fn field(
    field: &TextField,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let submit = cx.listener(|view: &mut Tasks, _: &(), _, cx| view.retitle(cx));
    let save = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.retitle(cx));
    let cancel = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.let_rename_go(cx));
    let input = Input::new("task-rename", field, "Title").on_submit(submit);
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(design::field(input, ladder, theme)),
        )
        .child(design::button("task-rename-save", "Rename", ladder, theme, save).small())
        .child(
            design::button("task-rename-cancel", "Cancel", ladder, theme, cancel)
                .small()
                .kind(design::Kind::Quiet),
        )
        .into_any_element()
}
