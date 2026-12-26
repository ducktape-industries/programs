//! The pieces two or more phone screens draw: a page's frame and the line
//! the last write left, the Expo kit's `Row` (a lead glyph, a title over a
//! caption, a chevron), `KeyValue`, `Quiet` and the states a read is in.
//! Each draws what it is handed.
use view::design::space;
use view::{Div, Stateful};

use super::*;

pub(super) fn page(
    id: &'static str,
    title: impl Into<SharedString>,
    view: &Files,
    cx: Cx,
    k: &Kit,
) -> design::Page {
    match note(view, cx, k) {
        Some(note) => bare(id, title, view, cx, k).child(note),
        None => bare(id, title, view, cx, k),
    }
}

pub(super) fn bare(
    id: &'static str,
    title: impl Into<SharedString>,
    view: &Files,
    cx: Cx,
    k: &Kit,
) -> design::Page {
    let page = design::page(id, title, nav(view, cx), &k.ladder, &k.theme);
    match actions_control(view, cx, k) {
        Some(control) => page.trailing(control),
        None => page,
    }
}

pub(super) fn note(view: &Files, cx: &App, k: &Kit) -> Option<AnyElement> {
    let line = |said: String| {
        div()
            .px(space::BLOCK)
            .py(space::MD)
            .bg(k.theme.surface)
            .text_type(k.ladder.secondary)
            .text_color(k.theme.muted)
            .child(said)
    };
    super::super::noted(view, cx, k, line)
}

pub(super) fn scroller(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::BLOCK)
}

pub(super) fn opening_row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    k: &Kit,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    opening_look(id, glyph, title, caption, k)
        .role(Role::Button)
        .focusable()
        .on_click(press)
}

pub(super) fn opening_look(
    id: impl Into<ElementId>,
    glyph: &'static str,
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    k: &Kit,
) -> Stateful<Div> {
    let row = lined(id, glyph, k.theme.muted, title, caption, k)
        .child(design::chevron(&k.ladder, &k.theme));
    design::pressed(row, &k.ladder)
}

pub(super) fn listed_row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    (title, caption): (String, String),
    is_lit: bool,
    k: &Kit,
) -> Stateful<Div> {
    let said = design::heard([title.clone(), caption.clone()]);
    opening_look(id, glyph, title, caption, k)
        .aria_label(said)
        .when(is_lit, |row| row.bg(k.theme.surface))
}

pub(super) fn still_row(
    id: impl Into<ElementId>,
    glyph: &'static str,
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    k: &Kit,
) -> Stateful<Div> {
    lined(id, glyph, k.theme.faint, title, caption, k)
}

fn lined(
    id: impl Into<ElementId>,
    glyph: &'static str,
    tint: Hsla,
    title: impl Into<SharedString>,
    caption: impl Into<SharedString>,
    k: &Kit,
) -> Stateful<Div> {
    design::row(id, &k.ladder, &k.theme)
        .min_h(k.ladder.row_tall)
        .child(design::lead(
            design::icon(glyph, k.ladder.icon_row).text_color(tint),
        ))
        .child(
            design::row_words(design::row_title(title, &k.ladder, &k.theme))
                .child(design::row_caption(caption, &k.ladder, &k.theme)),
        )
}

pub(super) fn key_value(key: &'static str, value: impl IntoElement, k: &Kit) -> Div {
    design::fact(key, value, &k.ladder, &k.theme)
}

pub(super) fn data(text: impl Into<SharedString>, k: &Kit) -> Div {
    div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(k.ladder.code)
        .child(text.into())
}

pub(super) fn path_to_copy(view: &Files, path: &str, cx: Cx, k: &Kit) -> Option<Div> {
    let path = (path != ROOT).then_some(path)?;
    let copies = design::value_to_copy(COPIED_PATH, "path", path, &k.ladder, &k.theme)
        .mono()
        .copies(&view.answers, |view: &mut Files| &mut view.answers, cx);
    let row = div()
        .px(space::BLOCK)
        .text_type(k.ladder.caption)
        .text_color(k.theme.muted);
    Some(row.child(copies))
}

pub(super) fn quiet(id: &'static str, sentence: impl Into<SharedString>, k: &Kit) -> AnyElement {
    div()
        .id(id)
        .p(space::BLOCK)
        .text_type(k.ladder.secondary)
        .text_color(k.theme.muted)
        .child(sentence.into())
        .into_any_element()
}

pub(super) fn waiting(id: &'static str, sentence: &'static str, k: &Kit) -> AnyElement {
    design::waiting(id, sentence, &k.theme)
        .p(space::BLOCK)
        .text_type(k.ladder.secondary)
        .into_any_element()
}

pub(super) fn refused(name: &str, refusal: &Error, cx: Cx, k: &Kit) -> AnyElement {
    let retry = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.read_page(cx));
    design::refused(name, design::sentence(refusal), &k.ladder, &k.theme, retry)
        .m(space::BLOCK)
        .into_any_element()
}

fn actions_control(view: &Files, cx: Cx, k: &Kit) -> Option<AnyElement> {
    if view.offers_nothing(&view.page().path()) {
        return None;
    }
    let open = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.open_actions(cx));
    Some(
        design::icon_button(
            "files/actions",
            design::icon("ellipsis-vertical", k.ladder.icon),
            words::ACTIONS,
            &k.ladder,
            &k.theme,
            open,
        )
        .into_any_element(),
    )
}
