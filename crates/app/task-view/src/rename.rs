//! A task's rename: the pencil in its head puts the task's own title (not the status and number its
//! tab shows) in a field and sends it as `Retitle`; a refusal stays under the field, and Cancel or
//! opening another task lets it go.
use view::AnyElement;
use view::TextField;
use view::design::Ladder;
use view::methods::Submit;
use view::prelude::*;

use crate::Tasks;

/// A rename of the opened task: its title's field and what the last try was refused for.
pub(crate) struct Renaming {
    pub(crate) task: u32,
    pub(crate) field: TextField,
    pub(crate) refused: Option<String>,
}

impl Tasks {
    pub(crate) fn start_rename(&mut self, cx: &mut Context<Self>) {
        let head = match &*self.task {
            Loadable::Ready(Some(head)) | Loadable::Reloading(Some(head), _) => head,
            _ => return,
        };
        self.renaming = Some(Renaming {
            task: head.id,
            field: TextField::new(head.title.clone()),
            refused: None,
        });
        cx.notify();
    }

    pub(crate) fn retitle(&mut self, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.take() else {
            return;
        };
        let title = renaming.field.text().trim().to_owned();
        if title.is_empty() {
            self.renaming = Some(renaming);
            return;
        }
        let task = renaming.task;
        let op = ::task_contract::Op::Retitle {
            task,
            title: title.clone(),
        };
        let sent = cx.host().ask::<Submit<::task_contract::Contract>>(op);
        cx.land(sent, move |view, sent, cx| {
            if let Some(said) = design::failure(&sent) {
                view.renaming = Some(Renaming {
                    task,
                    field: TextField::new(title),
                    refused: Some(said),
                });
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
    renaming: &Renaming,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let submit = cx.listener(|view: &mut Tasks, _: &(), _, cx| view.retitle(cx));
    let save = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.retitle(cx));
    let cancel = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.let_rename_go(cx));
    let input = Input::new("task-rename", &renaming.field, "Title").on_submit(submit);
    let refused = (renaming.refused.clone()).map(|said| crate::ui::caption(said, ladder, theme));
    let row = div()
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
        );
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row)
        .children(refused)
        .into_any_element()
}
