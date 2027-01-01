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
use crate::create::{Answers, Changers, Draft, proposed_path};
use crate::problem::{At, Problem};

pub(super) fn render(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.draft;
    if view.external.connecting {
        return div()
            .flex()
            .flex_col()
            .gap(space::LG)
            .child(design::heading(
                "create-title",
                say!(connect_external_agent),
                1,
                theme,
            ))
            .child(super::external::connect(view, cx, theme, ladder))
            .into_any_element();
    }
    let back_to = match draft.again {
        true => draft.name.text(),
        false => view.parent_name(),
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
                .child(design::heading("create-title", draft.title(), 1, theme))
                .child(caption(draft.intro(), theme)),
        )
        .children(super::external::offer(view, cx, theme, ladder))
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
                    design::button("create-cancel", say!(cancel), ladder, theme, cancel)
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
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(design::heading(
            "create-sends",
            say!(what_this_sends),
            2,
            theme,
        ))
        .child(caption(say!(you_confirm_them_together_on), theme))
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
}

fn labelled(
    label: &'static str,
    hint: impl Into<SharedString>,
    field: impl IntoElement,
    theme: &Theme,
) -> Div {
    under(label, field, Some(caption(hint, theme)))
}

fn under(label: &'static str, field: impl IntoElement, words: Option<impl IntoElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(div().font_weight(FontWeight::MEDIUM).child(label))
        .child(field)
        .children(words)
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
    under(label, field, Some(said.text_type(text::SECONDARY)))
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
            say!(name),
            say!(chat_shows_it_with_agent),
            input(Input::new("create-name", &draft.name, say!(name)), theme)
                .placeholder(say!(scout)),
            At::Name.says(sent, &draft.name),
            theme,
        ));
    }
    form.child(labelled(
        say!(configuration_file),
        match draft.again {
            true => say!(it_is_read_at_each),
            false => say!(it_is_read_at_each_model),
        },
        input(
            Input::new("create-path", &draft.path, say!(configuration_file)),
            theme,
        )
        .placeholder(proposed_path(&draft.name.text())),
        theme,
    ))
    .when(!draft.again, |form| {
        let answers = answers_with(view, cx, theme, ladder);
        let parts = answers.map(|part| {
            let hint = part.hint.map(|words| caption(words, theme));
            under(part.label, part.held, hint)
        });
        form.children(parts).child(
            div().flex().flex_wrap().gap(space::LG).child(
                marked(
                    "create-max-tokens",
                    say!(max_output_tokens),
                    say!(most_one_answer_writes),
                    input(
                        Input::new(
                            "create-max-tokens",
                            &draft.max_tokens,
                            say!(max_output_tokens),
                        ),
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
        say!(system_prompt),
        say!(each_paragraph_is_its_own),
        design::field_box(
            Textarea::new("create-system", &draft.system, say!(system_prompt))
                .disabled(draft.sending.is_some()),
            ladder,
            theme,
        )
        .min_h(size::CONTROL * 4.)
        .w_full()
        .placeholder(say!(what_this_agent_does_and)),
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
        model: Named::Typed(&draft.vendor, draft.problem.as_ref()),
        thinking: draft.thinking,
        needs_no_account: false,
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
        (Answers::Manager, say!(only_me)),
        (Answers::Anyone, say!(anyone)),
        (Answers::Listed, say!(these_accounts)),
    ];
    let picked = choices
        .iter()
        .position(|(answers, _)| *answers == draft.answers);
    let segmented = design::segmented(
        "create-answers",
        say!(who_it_answers),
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
        say!(who_it_answers),
        say!(its_manager_always),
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
                            say!(account_numbers_and_programs),
                        ),
                        theme,
                    )
                    .placeholder(say!(n7_12_forge)),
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
        (Changers::Manager, say!(only_me)),
        (Changers::Listed, say!(these_accounts)),
    ];
    let picked = choices
        .iter()
        .position(|(changers, _)| Some(*changers) == draft.changers);
    let segmented = design::segmented(
        "create-changers",
        say!(who_may_change_configuration),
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
    let stands = draft.unpicked.as_ref().filter(|_| draft.changers.is_none());
    labelled(
        say!(who_may_change_configuration),
        stands.map_or(say!(its_manager_always).to_owned(), |now| {
            say!(now_now, now)
        }),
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
                            say!(account_numbers_and_programs),
                        ),
                        theme,
                    )
                    .placeholder("7, 12"),
                )
            }),
        theme,
    )
}
