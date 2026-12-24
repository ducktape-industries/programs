//! The pages down the side, drawn: each place's tree with a chevron on a page that holds pages,
//! its rows carried by the design's `CarriedRows`, and while the field searches, each place's hits
//! with the words found marked.
use std::rc::Rc;

use pages_contract::{Hit, PageId};
use view::HighlightStyle;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::tree::{Found, Line};
use crate::{Cx, Kit, Pages, words};

const SMALLEST_PRESS: Pixels = px(24.);

pub(crate) fn list(
    view: &Pages,
    id: String,
    named: &'static str,
    mine: bool,
    touch: bool,
    cx: Cx,
    k: &Kit,
) -> Option<Stateful<Div>> {
    let lines = view.lines(mine);
    if lines.is_empty() {
        return None;
    }
    let page = |line: &Line| match line {
        Line::Page(found) => Some(found.page),
        Line::More { .. } => None,
    };
    let drawn: Rc<[PageId]> = lines.iter().filter_map(page).collect();
    let mut carried = design::CarriedRows::new(view, drawn, k.theme.background, &k.theme);
    for line in &lines {
        match line {
            Line::Page(found) => carried.row(&found.page, cx, |cx| tree_row(view, found, cx, k)),
            Line::More {
                under,
                depth,
                refused,
            } => carried.child(rest_row(mine, *under, *depth, refused.as_deref(), cx, k)),
        }
    }
    let list = div()
        .id(ElementId::Name(id.into()))
        .role(Role::Tree)
        .aria_label(named)
        .flex()
        .flex_col();
    Some(carried.on(list, touch, cx))
}

pub(crate) fn hits(view: &Pages, id: String, mine: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let hits = view.hits.of(mine);
    let quiet = |said: String| {
        div()
            .px(space::BLOCK)
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(said)
            .into_any_element()
    };
    let found = match &hits.found {
        Loadable::Failed(refusal) => return quiet(refusal.to_string()),
        loadable => loadable.ready(),
    };
    let Some(found) = found else {
        return div().into_any_element();
    };
    if found.is_empty() {
        return quiet(words::NO_PAGES_MATCH.to_owned());
    }
    let terms = ::words::search_terms(&view.hits.asked);
    let rows: Vec<AnyElement> = (found.iter())
        .map(|hit| hit_row(view, hit, &terms, cx, k))
        .collect();
    let more = hits.more.is_some().then(|| {
        let reads_on =
            cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.more_hits(mine, cx));
        div()
            .id(ElementId::Name(format!("{id}-more").into()))
            .min_h(k.ladder.row)
            .flex()
            .items_center()
            .px(space::BLOCK)
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(words::MORE_FOUND)
            .role(Role::Button)
            .focusable()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface))
            .on_click(reads_on)
    });
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .flex_col()
        .children(rows)
        .children(more)
        .into_any_element()
}

fn hit_row(view: &Pages, hit: &Hit, terms: &[String], cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let page = hit.page.id;
    let block = hit.block.as_ref().map(|block| block.id);
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let mark = HighlightStyle {
        background_color: Some(theme.warning_soft),
        ..HighlightStyle::default()
    };
    let said = hit.block.as_ref().map(|block| {
        let (line, found) = crate::search::excerpt(&block.text, terms);
        let marks: Vec<_> = found.into_iter().map(|range| (range, mark)).collect();
        div()
            .truncate()
            .text_color(theme.muted)
            .text_size(design::text::CAPTION)
            .child(StyledText::new(line).with_highlights(marks))
    });
    let title = div().truncate().child(words::shown_title(&hit.title));
    let opens =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open_hit(page, block, cx));
    div()
        .id(ElementId::Name(format!("pages-hit-{page}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .when(here, |row| row.bg(theme.accent_soft))
        .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(title)
                .children(said),
        )
        .role(Role::Button)
        .focusable()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .on_click(opens)
        .into_any_element()
}

fn indented(depth: usize) -> Rems {
    design::rem(4. + 16. * depth as f64)
}

fn worded(depth: usize) -> Rems {
    design::rem(16. + 16. * depth as f64)
}

fn rest_row(
    mine: bool,
    under: Option<PageId>,
    depth: usize,
    refused: Option<&str>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let theme = k.theme;
    let id = match (under, mine) {
        (Some(page), _) => format!("pages-tree-more-{page}"),
        (None, true) => "pages-tree-more-mine".to_owned(),
        (None, false) => "pages-tree-more-shared".to_owned(),
    };
    let reads_on = cx
        .listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.more_pages(mine, under, cx));
    let refused = refused.map(|refused| {
        div()
            .pl(worded(depth))
            .pr(space::BLOCK)
            .text_color(theme.muted)
            .text_size(design::text::SECONDARY)
            .child(refused.to_owned())
    });
    let words = match refused.is_some() {
        true => words::TRY_AGAIN,
        false => words::MORE_PAGES,
    };
    let more = div()
        .id(ElementId::Name(id.into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .pl(worded(depth))
        .pr(space::BLOCK)
        .text_color(theme.muted)
        .text_size(design::text::SECONDARY)
        .child(words)
        .role(Role::Button)
        .focusable()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .on_click(reads_on);
    div()
        .flex()
        .flex_col()
        .children(refused)
        .child(more)
        .into_any_element()
}

fn tree_row(view: &Pages, found: &Found, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let page = found.page;
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let label = match found.title.is_empty() {
        true => words::UNTITLED.to_owned(),
        false => found.title.clone(),
    };
    let slot = div()
        .flex_none()
        .min_w(SMALLEST_PRESS)
        .min_h(SMALLEST_PRESS)
        .flex()
        .items_center()
        .justify_center();
    let folds = found.has_children;
    let fold = match folds {
        true => {
            let open = view.unfolded.contains(&page);
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.fold(page, cx));
            slot.id(ElementId::Name(format!("pages-tree-fold-{page}").into()))
                .child(design::fold_mark(open, k.ladder.icon_row).text_color(theme.muted))
                .role(Role::Button)
                .focusable()
                .aria_label(words::pages_under(&label))
                .aria_expanded(open)
                .cursor_pointer()
                .on_click(toggle)
                .consumes_click()
                .into_any_element()
        }
        false => slot.into_any_element(),
    };
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open(page, cx));
    div()
        .id(ElementId::Name(format!("pages-tree-{page}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .pl(indented(found.depth))
        .pr(space::BLOCK)
        .when(here, |row| row.bg(theme.accent_soft))
        .child(fold)
        .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
        .child(
            design::goes_on(
                super::title_key(page),
                div().truncate().child(label.clone()),
            )
            .flex_1(),
        )
        .role(Role::TreeItem)
        .aria_label(label)
        .aria_level(found.depth + 1)
        .aria_selected(here)
        .focusable()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .on_click(opens)
}
