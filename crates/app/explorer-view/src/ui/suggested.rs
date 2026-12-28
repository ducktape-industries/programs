//! The search field's suggestions on a desktop: a list hung under the field, one row a name with
//! its badge; the field's arrows walk it, Enter opens the row they are on, a press opens its own.
use super::*;
use crate::suggest::{Kind, SUGGESTIONS, Suggestion};
use view::wire::KeyClaim;
use view::wire::keyboard::{Key, Named};

const BOTH_ONE_PIXEL_EDGES: Pixels = px(2.);

pub(super) fn arrows(view: &Explorer) -> Vec<KeyClaim> {
    if view.suggestions().is_empty() {
        return Vec::new();
    }
    [Named::ArrowUp, Named::ArrowDown]
        .map(|key| KeyClaim {
            key: Key::Named(key),
            modifiers: Default::default(),
            command: false,
        })
        .into()
}

pub(super) fn suggested(view: &Explorer, cx: Cx, theme: &Theme) -> Option<impl IntoElement> {
    let suggestions = view.suggestions();
    if suggestions.is_empty() {
        return None;
    }
    let shown = suggestions.len().min(LATEST);
    let mut list = rows(SUGGESTIONS, say!(suggestions_heading), view);
    list.scroll = view.suggested.clone();
    let list = list.goes_on(view.found.goes_on()).ranged(
        suggestions.len(),
        |view, index| {
            let mut suggestions = view.suggestions().into_iter();
            suggestions.nth(index).map(|suggestion| suggestion.route)
        },
        |view, range| view.show_suggestions(range),
        |view, range, _, theme| {
            let suggestions = view.suggestions();
            suggestions
                .get(range)
                .unwrap_or_default()
                .iter()
                .map(|suggestion| suggestion_row(suggestion, theme))
                .collect()
        },
    );
    Some(deferred(
        div()
            .id("explorer-suggestions-frame")
            .absolute()
            .top(BAR_H)
            .left_0()
            .right_0()
            .h(ROW_H * shown as f32 + BOTH_ONE_PIXEL_EDGES)
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_lg()
            .occlude()
            .child(list.build(cx)),
    ))
}

fn suggestion_row(suggestion: &Suggestion, theme: &Theme) -> Stateful<Div> {
    let id = format!("explorer-suggestion-{}", suggestion.route.path());
    let name = match suggestion.kind {
        Kind::Account => div().child(suggestion.name.clone()),
        Kind::Program | Kind::View => mono(suggestion.name.clone()),
    };
    let number = match suggestion.route {
        Route::Account(number) => Some(mono(format!("#{number}")).text_color(theme.muted)),
        _ => None,
    };
    row(
        SharedString::from(id.clone()).into(),
        suggestion.name.clone(),
        words::suggested(suggestion.kind).to_owned(),
        theme,
    )
    .child(name.flex_1().min_w_0().truncate())
    .children(number)
    .child(design::badge(
        SharedString::from(format!("{id}-kind")),
        words::suggested(suggestion.kind),
        &design::POINTER,
        theme.muted,
        theme.surface,
    ))
}
