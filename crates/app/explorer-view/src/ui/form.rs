//! The open form that changes a program, as a dialog over the page its button stands on, under a
//! finger and under a pointer alike.
use view::Div;
use view::design::{Ladder, space};
use view::prelude::*;

use crate::acting::{Asked, Form, FormField, Problem, Takes};
use crate::{Cx, Explorer};

type Look<'a> = (&'a Ladder, &'a Theme);

pub(super) fn sheet(view: &Explorer, cx: Cx, (ladder, theme): Look<'_>) -> Option<AnyElement> {
    let form = view.form.as_ref()?.get();
    let network = view.network.ready()?;
    let look = (ladder, theme);
    let line = |words: String| div().text_type(ladder.secondary).child(words);
    let notes = form.notes(network).into_iter();
    let notes = notes.map(|note| line(note).text_color(theme.muted));
    let whole = form
        .problem
        .as_ref()
        .filter(|problem| problem.at.is_none())
        .map(|problem| {
            design::alerted(line(problem.sentence.clone()).id("explorer-form-problem"))
                .text_color(theme.danger)
        });
    let dismiss = cx.listener(|view: &mut Explorer, _: &(), _, cx| view.close_form(cx));
    let body = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .children(fields(&form, view.tip(), cx, look))
        .children(notes)
        .children(whole)
        .child(buttons(view, &form, cx, look));
    let title = form.title();
    Some(
        design::changing_sheet("explorer-form-sheet", title.clone(), ladder, theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .id("explorer-form")
                    .flex()
                    .flex_col()
                    .child(design::sheet_title(
                        "explorer-form-head",
                        title,
                        ladder,
                        theme,
                    ))
                    .child(body),
            )
            .into_any_element(),
    )
}

fn fields(form: &Form, tip: u64, cx: Cx, look: Look<'_>) -> Vec<AnyElement> {
    form.asks()
        .into_iter()
        .map(|asked| match asked {
            Asked::Field(field) => labelled(form, field, tip, look),
            Asked::Kind => program_or_view(form, cx, look),
        })
        .collect()
}

fn labelled(form: &Form, field: FormField, tip: u64, (ladder, theme): Look<'_>) -> AnyElement {
    let input =
        Input::new(field.id(), form.text(field), field.label()).required(field.is_required());
    let input = match field.takes() {
        Takes::Number => input.virtual_keyboard(VirtualKeyboard::Numeric),
        Takes::Id | Takes::Hex => input,
    };
    let problem = Problem::of(form.problem.as_ref(), field).map(str::to_owned);
    design::field(input, ladder, theme)
        .label(field.label())
        .caption(form.caption(field, tip))
        .when_some(problem, design::Field::problem)
        .when(form.takes_nothing(field), design::Field::shut)
        .mono()
        .into_any_element()
}

fn program_or_view(form: &Form, cx: Cx, (ladder, theme): Look<'_>) -> AnyElement {
    let pick =
        cx.processor(|view: &mut Explorer, index: usize, _, cx| view.add_view(index == 1, cx));
    design::segmented(
        "explorer-form-kind",
        say!(what_it_adds),
        ladder,
        theme,
        Some(usize::from(form.view)),
        [
            (
                ElementId::from("explorer-form-program"),
                SharedString::from(say!(program)),
            ),
            (
                ElementId::from("explorer-form-view"),
                SharedString::from(say!(view)),
            ),
        ],
        pick,
    )
    .into_any_element()
}

fn buttons(view: &Explorer, form: &Form, cx: Cx, (ladder, theme): Look<'_>) -> Div {
    let send = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.submit_form(cx));
    let close = cx.listener(|view: &mut Explorer, _: &ClickEvent, _, cx| view.close_form(cx));
    design::form_verbs(
        design::button("explorer-form-close", say!(close), ladder, theme, close)
            .kind(design::Kind::Quiet),
        design::button("explorer-form-submit", form.verb(), ladder, theme, send)
            .kind(design::Kind::Primary)
            .enabled(!view.is_changing())
            .busy(view.is_submitting()),
    )
}
