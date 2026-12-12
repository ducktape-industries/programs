//! A mermaid code block: its drawing first, laid out by `diagrams.rs` and drawn at the scale it picks
//! for the room layout gives it, zoomed by two buttons or a pinch and scrolled sideways past that room,
//! a switch to its source, its source while edited, and why a source drew nothing.
use rusty_mermaid_core::TextAnchor;
use view::design::{self, space};
use view::prelude::*;

use crate::diagrams::{self, Drawing, Label, Piece, Shown, Zoom};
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
    let (body, zoom) = match (&diagram.shown, diagram.source_chosen || editing) {
        (Some(Shown::Drawn(drawing)), false) => (
            drawn(id, drawing, diagram.zoom, cx).into_any_element(),
            diagram.zoom,
        ),
        (Some(Shown::Measuring), false) => (div().into_any_element(), None),
        _ => (source.into_any_element(), None),
    };
    let zooms = match zoom {
        Some(zoom) if zoom.zooms() => Some(zoom_buttons(id, zoom, cx, k)),
        _ => None,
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
    let head = div()
        .flex()
        .items_center()
        .child(caption)
        .children(zooms)
        .child(switch);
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

fn zoom_buttons(id: u64, zoom: Zoom, cx: Cx, k: &Kit) -> view::Div {
    let shrink = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.zoom_diagram(id, 1. / diagrams::STEP, cx)
    });
    let grow = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.zoom_diagram(id, diagrams::STEP, cx)
    });
    let shrink = design::icon_button(
        format!("pages-diagram-{id}-shrink"),
        design::icon("zoom-out", k.ladder.icon_row),
        words::ZOOM_OUT,
        &k.ladder,
        &k.theme,
        shrink,
    )
    .enabled(zoom.shrinks());
    let grow = design::icon_button(
        format!("pages-diagram-{id}-grow"),
        design::icon("zoom-in", k.ladder.icon_row),
        words::ZOOM_IN,
        &k.ladder,
        &k.theme,
        grow,
    )
    .enabled(zoom.grows());
    div().flex().items_center().child(shrink).child(grow)
}

fn drawn(id: u64, drawing: &Drawing, zoom: Option<Zoom>, cx: Cx) -> impl IntoElement {
    let heard = cx.listener(move |view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.heard_diagram_room(id, f32::from(bounds.size.width), cx)
    });
    let pinched = cx.listener(move |view: &mut Pages, pinch: &PinchEvent, _, cx| {
        view.zoom_diagram(id, 1. + pinch.delta, cx)
    });
    let scaled = zoom.map(|zoom| {
        let scale = zoom.scale;
        div()
            .id(ElementId::Name(
                format!("pages-diagram-{id}-drawing").into(),
            ))
            .relative()
            .flex_none()
            .w(px(drawing.width * scale))
            .h(px(drawing.height * scale))
            .children(drawing.pieces.iter().map(|drawn| piece(drawn, scale)))
    });
    let room = div()
        .id(ElementId::Name(format!("pages-diagram-{id}").into()))
        .w_full()
        .flex()
        .overflow_x_scroll()
        .on_pinch(pinched)
        .children(scaled);
    sensor(
        ElementId::Name(format!("pages-diagram-{id}-room").into()),
        room,
    )
    .w_full()
    .on_bounds(heard)
}

fn piece(piece: &Piece, scale: f32) -> AnyElement {
    match piece {
        Piece::Shape(boxed) => canvas()
            .draw(boxed.commands(scale))
            .absolute()
            .left(px(boxed.origin[0] * scale))
            .top(px(boxed.origin[1] * scale))
            .w(px(boxed.size[0] * scale))
            .h(px(boxed.size[1] * scale))
            .into_any_element(),
        Piece::Label(label) => label_at(label, scale),
    }
}

fn label_at(label: &Label, scale: f32) -> AnyElement {
    let lines = div()
        .flex_none()
        .flex()
        .flex_col()
        .whitespace_nowrap()
        .text_size(px(label.size * scale))
        .font_weight(view::FontWeight(label.weight))
        .text_color(label.color)
        .children(label.lines.iter().map(|line| div().child(line.clone())));
    let anchored = div()
        .absolute()
        .left(px(label.at[0] * scale))
        .top(px(label.at[1] * scale))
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
