//! The create form: the ops a new agent takes, each with how far it got, the configuration
//! file it writes (where, the model and its provider from the providers model holds accounts for,
//! thinking, max output, the system prompt) and who it answers. Editing is the same form.
use view::design;
use view::design::Ladder;
use view::design::{size, space, text};
use view::prelude::*;
use view::{Div, FontWeight};

use super::model_pick::{Asked, Ids, Named, Part, Picked, parts};
use super::{back, caption, refusal};
use crate::Agents;
use crate::create::{Answers, CREATE_INTRO, Changers, Draft, EDIT_INTRO, proposed_path};
use crate::problem::{At, Problem};

pub(super) fn render(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.draft;
    let name = draft.name.text();
    let (back_to, title, intro) = match draft.again {
        true => (name.clone(), format!("Edit {name}"), EDIT_INTRO),
        false => (
            view.parent_name(),
            "Create an agent".to_owned(),
            CREATE_INTRO,
        ),
    };
    let sending = draft.sending.is_some();
    let advance = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.advance(cx));
    let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.cancel_draft(cx));
    let form = div()
        .flex_1()
        .min_w(px(320.))
        .max_w(px(560.))
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(design::heading("create-title", title, 1, theme))
                .child(caption(intro, theme)),
        )
        .child(fields(view, cx, theme, ladder))
        .children(
            draft
                .problem
                .as_ref()
                .and_then(Problem::told)
                .map(|problem| refusal("create-problem", problem, theme)),
        )
        .child(
            div()
                .flex()
                .gap(space::SM)
                .child(
                    design::button("create-next", draft.verb(), ladder, theme, advance)
                        .kind(design::Kind::Primary)
                        .busy(sending),
                )
                .child(
                    design::button("create-cancel", "Cancel", ladder, theme, cancel)
                        .kind(design::Kind::Quiet),
                ),
        );
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(
            div()
                .flex()
                .child(back("create-back", back_to, cx, theme, ladder)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(40.))
                .child(form)
                .when(!draft.again, |page| {
                    page.child(steps(draft, theme).w(px(260.)))
                }),
        )
        .into_any_element()
}

fn steps(draft: &Draft, theme: &Theme) -> view::Div {
    let created = draft
        .created
        .map(|agent| format!("Account {agent} created"));
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(design::heading("create-sends", "What this sends", 2, theme))
        .child(caption(
            "You confirm them together on one card, and they land together or not at all.",
            theme,
        ))
        .children(draft.steps().into_iter().enumerate().map(|(index, what)| {
            let mark = (index + 1).to_string();
            div()
                .id(SharedString::from(format!("create-step-{}", index + 1)))
                .flex()
                .items_center()
                .gap(space::SM)
                .child(div().w(size::AVATAR).text_color(theme.muted).child(mark))
                .child(what)
        }))
        .children(created.map(|created| caption(created, theme)))
}

fn labelled(
    label: &'static str,
    hint: &'static str,
    field: impl IntoElement,
    theme: &Theme,
) -> Div {
    under(label, field, caption(hint, theme))
}

fn under(label: &'static str, field: impl IntoElement, words: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(div().font_weight(FontWeight::MEDIUM).child(label))
        .child(field)
        .child(words)
}

fn marked(
    id: &'static str,
    label: &'static str,
    hint: &'static str,
    field: Input,
    says: Option<&'static str>,
    theme: &Theme,
) -> Div {
    let Some(wrong) = says else {
        return labelled(label, hint, field, theme);
    };
    let field = field
        .border_color(theme.danger)
        .invalid(view::accesskit::Invalid::True)
        .description(wrong);
    let said = refusal(format!("{id}-problem"), wrong.to_owned(), theme);
    under(label, field, said.text_size(text::CAPTION))
}

pub(super) fn input(field: Input, theme: &Theme) -> Input {
    field
        .h(size::CONTROL)
        .w_full()
        .px(space::SM)
        .border_1()
        .border_color(theme.faint)
        .bg(theme.background)
        .text_color(theme.foreground)
}

fn fields(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let draft = &view.draft;
    let sent = draft.problem.as_ref();
    let named = draft.created.is_some();
    let mut form = div().flex().flex_col().gap(space::LG);
    if !named {
        form = form.child(marked(
            "create-name",
            "Name",
            "Chat shows it with the agent badge.",
            input(Input::new("create-name", &draft.name, "Name"), theme).placeholder("Scout"),
            At::Name.says(sent, &draft.name),
            theme,
        ));
    }
    form.child(labelled(
        "Configuration file",
        "Harness reads it at each model call. Only you may change it.",
        input(
            Input::new("create-path", &draft.path, "Configuration file"),
            theme,
        )
        .placeholder(proposed_path(&draft.name.text())),
        theme,
    ))
    .when(!draft.again, |form| {
        let answers = answers_with(view, cx, theme, ladder);
        form.children(answers.map(|part| labelled(part.label, part.hint, part.held, theme)))
            .child(
                div().flex().flex_wrap().gap(space::LG).child(
                    marked(
                        "create-max-tokens",
                        "Max output tokens",
                        "The most one answer writes.",
                        input(
                            Input::new("create-max-tokens", &draft.max_tokens, "Max output tokens"),
                            theme,
                        ),
                        At::MaxTokens.says(sent, &draft.max_tokens),
                        theme,
                    )
                    .w(px(200.)),
                ),
            )
    })
    .child(labelled(
        "System prompt",
        "Each paragraph is its own system block; harness adds its ducktape manual after them.",
        design::field_box(
            Textarea::new("create-system", &draft.system, "System prompt")
                .disabled(draft.sending.is_some()),
            ladder,
            theme,
        )
        .min_h(size::CONTROL * 4.)
        .w_full()
        .placeholder("What this agent does, and how"),
        theme,
    ))
    .child(answers(draft, cx, theme, ladder))
    .when(draft.again, |form| {
        form.child(changers(draft, cx, theme, ladder))
    })
}

pub(crate) fn answers_with(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> [Part; 3] {
    let draft = &view.draft;
    let asked = Asked {
        ids: Ids {
            provider: "create-provider",
            model: "create-model",
            thinking: "create-thinking",
        },
        provider: draft.provider.as_deref(),
        model: Named::Typed(&draft.vendor),
        thinking: draft.thinking,
    };
    let set = |view: &mut Agents, picked: Picked, cx: &mut Context<Agents>| {
        view.pick_for_draft(picked, cx);
    };
    parts(view, &asked, set, cx, theme, ladder)
}

fn answers(
    draft: &Draft,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let choices = [
        (Answers::Manager, "Only me"),
        (Answers::Anyone, "Anyone"),
        (Answers::Listed, "These accounts…"),
    ];
    let picked = choices
        .iter()
        .position(|(answers, _)| *answers == draft.answers);
    let segmented = design::segmented(
        "create-answers",
        "Who it answers",
        ladder,
        theme,
        picked,
        choices.iter().enumerate().map(|(index, (_, label))| {
            (
                ElementId::Name(format!("create-answers-{index}").into()),
                SharedString::from(*label),
            )
        }),
        cx.processor(move |view: &mut Agents, index: usize, _, cx| {
            view.draft.answers = choices[index].0;
            cx.notify();
        }),
    );
    labelled(
        "Who it answers",
        "Its manager always.",
        div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(div().flex().child(segmented))
            .when(draft.answers == Answers::Listed, |field| {
                field.child(
                    input(
                        Input::new(
                            "create-accounts",
                            &draft.listed,
                            "Account numbers and programs",
                        ),
                        theme,
                    )
                    .placeholder("7, 12, forge"),
                )
            }),
        theme,
    )
}

fn changers(
    draft: &Draft,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let choices = [
        (Changers::Manager, "Only me"),
        (Changers::Listed, "These accounts…"),
    ];
    let picked = choices
        .iter()
        .position(|(changers, _)| Some(*changers) == draft.changers);
    let segmented = design::segmented(
        "create-changers",
        "Who may change the configuration",
        ladder,
        theme,
        picked,
        choices.iter().enumerate().map(|(index, (_, label))| {
            (
                ElementId::Name(format!("create-changers-{index}").into()),
                SharedString::from(*label),
            )
        }),
        cx.processor(move |view: &mut Agents, index: usize, _, cx| {
            view.draft.changers = Some(choices[index].0);
            cx.notify();
        }),
    );
    labelled(
        "Who may change the configuration",
        "Its manager always.",
        div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(div().flex().child(segmented))
            .when(draft.changers == Some(Changers::Listed), |field| {
                field.child(
                    input(
                        Input::new(
                            "create-changers-listed",
                            &draft.changers_listed,
                            "Account numbers and programs",
                        ),
                        theme,
                    )
                    .placeholder("7, 12"),
                )
            }),
        theme,
    )
}
