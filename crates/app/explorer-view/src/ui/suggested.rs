//! The search field's suggestions on a desktop: a list hung under the field, one row a name with
//! its badge, which the arrows walk and a press opens; Enter in the field opens the first.
use super::*;
use crate::suggest::{Kind, Suggestion};

pub(super) const SUGGESTIONS: &str = "explorer-suggestions";
const BOTH_ONE_PIXEL_EDGES: Pixels = px(2.);

pub(super) fn suggested(view: &Explorer, cx: Cx, theme: &Theme) -> Option<impl IntoElement> {
    let suggestions = view.suggestions();
    if suggestions.is_empty() {
        return None;
    }
    let shown = suggestions.len().min(LATEST);
    let routes = suggestions
        .into_iter()
        .map(|suggestion| suggestion.route)
        .collect();
    let mut list = rows(SUGGESTIONS, words::SUGGESTIONS, view);
    list.scroll = view.suggested.clone();
    let list = list.shown(routes, |view, range, cx, theme| {
        let suggestions = view.suggestions();
        suggestions
            .get(range)
            .unwrap_or_default()
            .iter()
            .map(|suggestion| suggestion_row(suggestion, cx, theme))
            .collect()
    });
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

fn suggestion_row(suggestion: &Suggestion, cx: Cx, theme: &Theme) -> Stateful<Div> {
    let id = format!("explorer-suggestion-{}", suggestion.route.path());
    let name = match suggestion.kind {
        Kind::Account => div().child(suggestion.name.clone()),
        Kind::Program | Kind::View => mono(suggestion.name.clone()),
    };
    let number = match suggestion.route {
        Route::Account(number) => Some(mono(format!("#{number}")).text_color(theme.faint)),
        _ => None,
    };
    row(
        SharedString::from(id.clone()).into(),
        suggestion.name.clone(),
        suggestion.route.clone(),
        cx,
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
