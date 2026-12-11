//! A mermaid code block: its drawing first, laid out by `diagrams.rs` and scrolled sideways when
//! wider than the block, a switch to its source, its source while edited, and why a source drew nothing.
use rusty_mermaid_core::TextAnchor;
use view::design::{self, space};
use view::prelude::*;

use crate::diagrams::{Drawing, Label, Piece, Shown};
use crate::doc::Row;
use crate::{Cx, Kit, Pages, words};

pub(crate) fn block(
    view: &Pages,
    row: &Row,
    lang: &str,
    source: view::Div,
    cx: Cx,
    k: &Kit,
) -> view::Div {
    let theme = k.theme;
    let id = row.id;
    let diagram = view.diagram(id, &row.field.text());
    let editing = view.focus == Some(id);
    let failure = match &diagram.shown {
        Some(Shown::Failed(why)) => Some(why.clone()),
        _ => None,
    };
    let body = match (&diagram.shown, diagram.source_chosen || editing) {
        (Some(Shown::Drawn(drawing)), false) => drawn(id, drawing).into_any_element(),
        (Some(Shown::Measuring), false) => div().into_any_element(),
        _ => source.into_any_element(),
    };
    let toggle = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.toggle_diagram_source(id, cx)
    });
    let (icon, label) = match diagram.source_chosen {
        true => ("workflow", words::SHOW_DIAGRAM),
        false => ("code", words::SHOW_SOURCE),
    };
    let caption = div()
        .flex_1()
        .text_size(design::text::CAPTION)
        .text_color(theme.muted)
        .child(lang.to_owned());
    let switch = design::icon_button(
        format!("pages-diagram-{id}-switch"),
        design::icon(icon, k.ladder.icon_row),
        label,
        &k.ladder,
        &theme,
        toggle,
    );
    let head = div().flex().items_center().child(caption).child(switch);
    let why = failure.map(|why| {
        div()
            .id(ElementId::Name(format!("pages-diagram-{id}-failed").into()))
            .text_size(design::text::CAPTION)
            .text_color(theme.danger)
            .child(format!("{}: {why}", words::DIAGRAM_FAILED))
    });
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::SM)
        .bg(theme.surface)
        .p(space::MD)
        .rounded_md()
        .child(head)
        .child(body)
        .children(why)
}

fn drawn(id: u64, drawing: &Drawing) -> impl IntoElement {
    let at_true_size = div()
        .relative()
        .flex_none()
        .w(px(drawing.width))
        .h(px(drawing.height))
        .children(drawing.pieces.iter().map(piece));
    div()
        .id(ElementId::Name(format!("pages-diagram-{id}").into()))
        .w_full()
        .flex()
        .overflow_x_scroll()
        .child(at_true_size)
}

fn piece(piece: &Piece) -> AnyElement {
    match piece {
        Piece::Shape(boxed) => canvas()
            .draw(boxed.commands.clone())
            .absolute()
            .left(px(boxed.origin[0]))
            .top(px(boxed.origin[1]))
            .w(px(boxed.size[0]))
            .h(px(boxed.size[1]))
            .into_any_element(),
        Piece::Label(label) => label_at(label),
    }
}

fn label_at(label: &Label) -> AnyElement {
    let lines = div()
        .flex_none()
        .flex()
        .flex_col()
        .whitespace_nowrap()
        .text_size(px(label.size))
        .font_weight(view::FontWeight(label.weight))
        .text_color(label.color)
        .children(label.lines.iter().map(|line| div().child(line.clone())));
    let anchored = div()
        .absolute()
        .left(px(label.at[0]))
        .top(px(label.at[1]))
        .w(px(0.))
        .h(px(0.))
        .flex()
        .items_center();
    let anchored = match label.anchor {
        TextAnchor::Start => anchored.justify_start().child(lines.items_start()),
        TextAnchor::Middle => anchored.justify_center().child(lines.items_center()),
        TextAnchor::End => anchored.justify_end().child(lines.items_end()),
    };
    anchored.into_any_element()
}
