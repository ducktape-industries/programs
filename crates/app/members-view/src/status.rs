//! The selected profile's custom status and its edit transaction.
use crate::Members;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct State {
    number: Option<u64>,
    value: Reread<Option<identity_contract::Status>>,
    editor: Option<Editor>,
    writing: Option<Task<()>>,
}

struct Editor {
    text: TextField,
    problem: Option<String>,
}

impl Members {
    pub(crate) fn read_status(&mut self, cx: &mut Context<Self>) {
        let number = self.selected();
        if self.status.number != number {
            self.status = State {
                number,
                ..State::default()
            };
        }
        let Some(number) = number else { return };
        cx.reread(
            self,
            |view| &mut view.status.value,
            move |_, reading| {
                reading
                    .host()
                    .query(identity_contract::ask::Status { account: number })
            },
            Self::read_status,
        );
    }

    fn edit_status(&mut self, cx: &mut Context<Self>) {
        let text = self
            .status
            .value
            .ready()
            .and_then(|status| status.as_ref())
            .map(|status| status.text.clone())
            .unwrap_or_default();
        self.status.editor = Some(Editor {
            text: TextField::new(text),
            problem: None,
        });
        cx.notify();
    }

    fn cancel_status(&mut self, cx: &mut Context<Self>) {
        if self.status.writing.is_some() {
            return;
        }
        self.status.editor = None;
        cx.notify();
    }

    fn submit_status(&mut self, clear: bool, cx: &mut Context<Self>) {
        if self.status.writing.is_some() {
            return;
        }
        let Some(number) = self.status.number else {
            return;
        };
        let text = if clear {
            None
        } else {
            self.status
                .editor
                .as_ref()
                .map(|editor| editor.text.text().to_string())
        };
        let op = identity_contract::Op::SetStatus {
            account: number,
            text,
        };
        if let Some(editor) = &mut self.status.editor {
            editor.problem = None;
        }
        let task = cx.land(
            cx.host().ask::<Submit<identity_contract::Contract>>(op),
            move |view, answer, cx| {
                if view.status.number != Some(number) {
                    return;
                }
                view.status.writing = None;
                match design::failure(&answer) {
                    None => {
                        view.status.editor = None;
                    }
                    Some(problem) => {
                        if let Some(editor) = &mut view.status.editor {
                            editor.problem = Some(problem);
                        }
                    }
                }
                view.read_status(cx);
                cx.notify();
            },
        );
        self.status.writing = Some(task);
        cx.notify();
    }
}

pub(crate) fn section(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &design::Ladder,
    theme: &Theme,
) -> AnyElement {
    let mut section = match ladder.touch {
        true => div()
            .id("members-status")
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::LG)
            .child(div().text_color(theme.muted).child("Custom status")),
        false => design::section(theme)
            .id("members-status")
            .child(design::row_title("Custom status", ladder, theme)),
    };
    let status = view.status.value.ready().and_then(|status| status.as_ref());
    match &*view.status.value {
        Loadable::Failed(error) => {
            let retry =
                cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.read_status(cx));
            return section
                .child(design::quiet(design::sentence(error), theme))
                .child(design::button(
                    "members-status-retry",
                    "Retry status",
                    ladder,
                    theme,
                    retry,
                ))
                .into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return section
                .child(design::waiting(
                    "members-status-reading",
                    "Reading status",
                    theme,
                ))
                .into_any_element();
        }
        _ => {}
    }
    if let Some(status) = status {
        section = section
            .child(div().id("members-status-text").child(status.text.clone()))
            .child(
                div()
                    .id("members-status-setter")
                    .text_size(design::text::CAPTION)
                    .text_color(theme.muted)
                    .child(setter(status, view.names())),
            );
    } else {
        section = section.child(design::quiet("No status set", theme));
    }
    let busy = view.status.writing.is_some();
    match &view.status.editor {
        None => {
            let edit =
                cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.edit_status(cx));
            section = section.child(
                div().flex().child(
                    design::button("members-status-edit", "Edit status", ladder, theme, edit)
                        .kind(design::Kind::Outline),
                ),
            );
        }
        Some(editor) => {
            let enter =
                cx.listener(|view: &mut Members, _: &(), _, cx| view.submit_status(false, cx));
            let input = Input::new("members-status-input", &editor.text, "Custom status")
                .disabled(busy)
                .on_submit(enter);
            section = section.child(
                design::field(input, ladder, theme)
                    .label("Custom status")
                    .when_some(editor.problem.clone(), |field, problem| {
                        field.problem(problem)
                    }),
            );
            let save = cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| {
                view.submit_status(false, cx)
            });
            let clear = cx
                .listener(|view: &mut Members, _: &ClickEvent, _, cx| view.submit_status(true, cx));
            let cancel =
                cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.cancel_status(cx));
            section = section.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(design::space::SM)
                    .child(
                        design::button("members-status-save", "Save status", ladder, theme, save)
                            .enabled(!busy)
                            .busy(busy),
                    )
                    .child(
                        design::button(
                            "members-status-clear",
                            "Clear status",
                            ladder,
                            theme,
                            clear,
                        )
                        .enabled(!busy),
                    )
                    .child(
                        design::button("members-status-cancel", "Cancel", ladder, theme, cancel)
                            .enabled(!busy),
                    ),
            );
        }
    }
    section.into_any_element()
}

fn setter(status: &identity_contract::Status, names: &view::accounts::Names) -> String {
    let parties: Vec<String> = status
        .set_by
        .iter()
        .map(|party| match party {
            identity_contract::Party::Account(number) => crate::name_or_number(names, *number),
            identity_contract::Party::Program(program) => program.clone(),
        })
        .collect();
    match parties.is_empty() {
        true => "Set by network authority".into(),
        false => format!("Set by {}", parties.join(", ")),
    }
}
