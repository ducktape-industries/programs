//! A mermaid code block: its drawing framed from the mermaid view first, a switch to its source,
//! its source while the reader edits it, and the source with why where a drawing failed or stopped.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FrameAsked, FrameStopped};

use crate::doc::Row;
use crate::{Cx, Kit, Pages, words};

pub(crate) fn block(view: &Pages, row: &Row, lang: &str, source: Div, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let id = row.id;
    let diagram = view.diagram(id);
    let text = row.field.text();
    let failure = diagram.failure_of(&text).map(str::to_owned);
    let editing = view.focus == Some(id);
    let link = match (&failure, diagram.source_chosen || editing) {
        (None, false) => view.diagram_link(),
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
    let head = div().flex().items_center().child(caption).child(switch);
    let body = match link {
        Some(link) => framed(id, link, text, diagram.height, cx).into_any_element(),
        None => source.into_any_element(),
    };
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

fn framed(id: u64, link: String, given: String, height: Option<f32>, cx: Cx) -> impl IntoElement {
    let told = cx.listener(move |view: &mut Pages, asked: &FrameAsked, _, cx| {
        view.diagram_told(id, asked, cx)
    });
    let bytes = given.as_bytes().to_vec();
    let stopped = cx.listener(move |view: &mut Pages, stopped: &FrameStopped, _, cx| {
        view.diagram_stopped(id, given.clone(), stopped, cx)
    });
    view::embed(format!("pages-diagram-{id}"), link)
        .given(bytes)
        .on_ask(told)
        .on_stopped(stopped)
        .w_full()
        .min_h(px(height.unwrap_or_default()))
}
