//! The create and edit form, one page: its fields full width, the model named and its provider a
//! pick from model's accounts, thinking and whom it answers as segments, then its one verb. The
//! title row's caption says what a create sends, confirmed once and kept all or none.
use view::Div;
use view::design::{Ladder, space};
use view::prelude::*;

use super::parts::scroller;
use crate::Agents;
use crate::create::{Answers, Changers, proposed_path};
use crate::problem::{At, Problem};
use crate::ui::create::answers_with;
use crate::ui::setup::answering;

pub(super) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let draft = &view.draft;
    if view.external.connecting {
        let form = crate::ui::external::connect(view, cx, theme, ladder);
        return super::page(
            "create-page",
            say!(connect_external_agent).to_owned(),
            view,
            cx,
            theme,
            ladder,
        )
        .child(scroller("create-scroll").child(form.p(space::BLOCK)))
        .into_any_element();
    }
    let caption = match (draft.again, draft.created) {
        (true, _) => say!(its_prompt_file_and_lists),
        (false, None) => say!(one_confirmation_makes_its_account),
        (false, Some(_)) => say!(one_confirmation_writes_its_file),
    };
    let advance = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.advance(cx));
    let body = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .children(crate::ui::external::offer(view, cx, theme, ladder))
        .child(fields(view, cx, theme, ladder))
        .children(
            draft
                .problem
                .as_ref()
                .and_then(Problem::told)
                .map(|problem| {
                    crate::ui::refusal("create-problem", problem, theme).text_type(ladder.secondary)
                }),
        )
        .child(
            div().flex().flex_col().child(
                design::button("create-next", draft.verb(), ladder, theme, advance)
                    .kind(design::Kind::Primary)
                    .busy(draft.sending.is_some()),
            ),
        );
    super::page("create-page", draft.title(), view, cx, theme, ladder)
        .caption(caption)
        .child(scroller("create-scroll").child(body))
        .into_any_element()
}

fn labelled(label: &'static str, held: impl IntoElement, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(label),
        )
        .child(held)
}

fn fields(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let draft = &view.draft;
    let sent = draft.problem.as_ref();
    let mut form = div().flex().flex_col().gap(space::LG);
    if draft.created.is_none() {
        form = form.child(
            design::field(
                Input::new("create-name", &draft.name, say!(name)).placeholder(say!(scout)),
                ladder,
                theme,
            )
            .label(say!(name))
            .caption(say!(chat_shows_it_with_agent))
            .when_some(At::Name.says(sent, &draft.name), design::Field::problem),
        );
    }
    let proposed = proposed_path(&draft.name.text());
    form.child(
        design::field(
            Input::new("create-path", &draft.path, say!(configuration_file)).placeholder(proposed),
            ladder,
            theme,
        )
        .label(say!(configuration_file))
        .caption(match draft.again {
            true => say!(read_at_each_model_call),
            false => say!(read_at_each_model_call_only),
        }),
    )
    .when(!draft.again, |form| {
        let answers = answers_with(view, cx, theme, ladder);
        form.children(answers.map(|part| answering(part, theme, ladder)))
            .child(
                design::field(
                    Input::new(
                        "create-max-tokens",
                        &draft.max_tokens,
                        say!(max_output_tokens),
                    ),
                    ladder,
                    theme,
                )
                .label(say!(max_output_tokens))
                .when_some(
                    At::MaxTokens.says(sent, &draft.max_tokens),
                    design::Field::problem,
                ),
            )
    })
    .child(
        design::field(
            Textarea::new("create-system", &draft.system, say!(system_prompt))
                .min_h(ladder.control * 3.)
                .disabled(draft.sending.is_some())
                .placeholder(say!(what_this_agent_does_and)),
            ladder,
            theme,
        )
        .label(say!(system_prompt)),
    )
    .child(answers(view, cx, theme, ladder))
    .when(draft.again, |form| {
        form.child(changers(view, cx, theme, ladder))
    })
}

#[allow(clippy::too_many_arguments)]
fn choice<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &'static str,
    choices: &'static [(T, Words)],
    picked: Option<T>,
    listed: Option<impl IntoElement>,
    set: impl Fn(&mut Agents, T) + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let at = choices
        .iter()
        .position(|(choice, _)| Some(*choice) == picked);
    let segmented = design::segmented(
        id,
        label,
        ladder,
        theme,
        at,
        choices.iter().enumerate().map(|(index, (_, words))| {
            (
                ElementId::Name(format!("{id}-{index}").into()),
                SharedString::from(*words),
            )
        }),
        cx.processor(move |view: &mut Agents, index: usize, _, cx| {
            set(view, choices[index].0);
            cx.notify();
        }),
    );
    labelled(
        label,
        div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(segmented)
            .children(listed.map(IntoElement::into_any_element)),
        theme,
        ladder,
    )
}

const ANSWERS: &[(Answers, Words)] = &[
    (Answers::Manager, crate::sentences::only_me),
    (Answers::Anyone, crate::sentences::anyone),
    (Answers::Listed, crate::sentences::listed),
];

const CHANGERS: &[(Changers, Words)] = &[
    (Changers::Manager, crate::sentences::only_me),
    (Changers::Listed, crate::sentences::listed),
];

fn answers(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let draft = &view.draft;
    let listed = (draft.answers == Answers::Listed).then(|| {
        design::field(
            Input::new(
                "create-accounts",
                &draft.listed,
                say!(account_numbers_and_programs),
            )
            .placeholder(say!(n7_12_forge)),
            ladder,
            theme,
        )
        .caption(say!(its_manager_always))
    });
    choice(
        "create-answers",
        say!(who_it_answers),
        ANSWERS,
        Some(draft.answers),
        listed,
        |view, answers| view.draft.answers = answers,
        cx,
        theme,
        ladder,
    )
}

fn changers(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let draft = &view.draft;
    let field = || {
        design::field(
            Input::new(
                "create-changers-listed",
                &draft.changers_listed,
                say!(account_numbers_and_programs),
            )
            .placeholder("7, 12"),
            ladder,
            theme,
        )
        .caption(say!(its_manager_always))
    };
    let under = match draft.changers {
        Some(Changers::Listed) => Some(field().into_any_element()),
        Some(Changers::Manager) => None,
        None => (draft.unpicked.as_ref())
            .map(|now| design::row_caption(say!(now_now, now), ladder, theme).into_any_element()),
    };
    choice(
        "create-changers",
        say!(who_may_change_configuration),
        CHANGERS,
        draft.changers,
        under,
        |view, changers| view.draft.changers = Some(changers),
        cx,
        theme,
        ladder,
    )
}
