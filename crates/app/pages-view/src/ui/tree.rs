//! The pages down the side, drawn: each place's tree with a chevron on a page that holds pages,
//! its rows carried by the design's `CarriedRows`, and while the field searches, each place's hits
//! with the words found marked.
use std::rc::Rc;

use pages_contract::{Hit, PageId};
use view::HighlightStyle;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::places::LevelAt;
use crate::tree::{Found, Line, Pick};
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
    let picks: Rc<[Pick]> = lines.iter().map(|line| line.pick(mine)).collect();
    let (moved, pressed) = (picks.clone(), picks.clone());
    let at = view.tree_at(&picks);
    let list = design::composite(ElementId::Name(id.into()), Role::Tree, named)
        .active(at, picks.len())
        .on_move(cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            if let Some(pick) = moved.get(index) {
                view.pick_in_tree(*pick, cx);
            }
        }))
        .on_press(
            cx.listener(move |view: &mut Pages, press: &design::Press, _, cx| {
                let lifts = matches!(&press.click, ClickEvent::Touch(touch) if touch.long_press);
                if let Some(pick) = pressed.get(press.index).filter(|_| !lifts) {
                    view.press_in_tree(*pick, cx);
                }
            }),
        )
        .first(
            cx.processor(move |view: &mut Pages, event: KeyDownEvent, window, cx| {
                view.tree_key(mine, &event, window, cx)
            }),
        );
    let items = list.items();
    let mut carried = design::CarriedRows::new(view, drawn, k.theme.background, &k.theme);
    for (index, line) in lines.iter().enumerate() {
        let is_picked = view.tree_pick.is_some() & (index == at);
        match line {
            Line::Page(found) => {
                let shown = Shown {
                    found: found.clone(),
                    here: view
                        .doc
                        .as_ref()
                        .is_some_and(|doc| doc.page.id == found.page),
                    open: view.unfolded.contains(&found.page),
                    is_picked,
                    is_active: index == at,
                };
                let (id, k) = (format!("pages-tree-{}", found.page), *k);
                let shown = (shown, k.ladder);
                carried.row(&found.page, &id, shown, cx, move |_, (shown, _), cx| {
                    tree_row(shown, cx, &k)
                });
            }
            Line::More {
                under,
                depth,
                refused,
                is_reading,
            } => {
                let (refused, more) =
                    rest_row(mine, *under, *depth, refused.as_deref(), is_picked, k);
                let more = match is_reading {
                    true => design::spinner_after(more, &k.theme),
                    false => more,
                };
                let more = items.item(index, more, Role::TreeItem);
                carried.child(div().flex().flex_col().children(refused).child(more));
            }
        }
    }
    Some(carried.on(list.build().flex().flex_col(), touch, cx))
}

pub(crate) fn unlisted(view: &Pages, id: &str, mine: bool, k: &Kit) -> Stateful<Div> {
    let level = view.places.level(LevelAt::of(mine, None));
    let is_read = level.map_or(mine, |level| !level.is_loading());
    let named = |part: &str| ElementId::Name(format!("{id}-{part}").into());
    let line = match is_read {
        true => design::quiet(words::NONE_YET, &k.theme).id(named("none")),
        false => design::waiting(named("reading"), words::READING_PAGES, &k.theme),
    };
    line.px(space::BLOCK)
}

pub(crate) fn hits(view: &Pages, id: String, mine: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let hits = view.hits.of(mine);
    let quiet = |said: String| design::quiet(said, &theme).px(space::BLOCK);
    let searching = || {
        let id = ElementId::Name(format!("{id}-reading").into());
        design::waiting(id, words::SEARCHING, &theme).px(space::BLOCK)
    };
    let found = match &hits.found {
        Loadable::Failed(refusal) => {
            let again =
                cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.search_changed(cx));
            let refused = design::refused(&id, design::sentence(refusal), &k.ladder, &theme, again);
            return div().px(space::BLOCK).child(refused).into_any_element();
        }
        loadable => loadable.ready(),
    };
    let Some(found) = found else {
        return searching().into_any_element();
    };
    if found.is_empty() {
        return quiet(words::NO_PAGES_MATCH.to_owned()).into_any_element();
    }
    let refused = (hits.refused.as_ref()).map(|refusal| quiet(design::sentence(refusal)));
    let reading = matches!(hits.found, Loadable::Reloading(..)).then(searching);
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
        .children(reading)
        .children(refused)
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
        design::one_line(div(), &k.ladder)
            .text_color(theme.muted)
            .text_size(design::text::CAPTION)
            .child(StyledText::new(line).with_highlights(marks))
    });
    let title = design::one_line(div(), &k.ladder).child(words::shown_title(&hit.title));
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
    is_picked: bool,
    k: &Kit,
) -> (Option<Div>, Stateful<Div>) {
    let theme = k.theme;
    let id = match (under, mine) {
        (Some(page), _) => format!("pages-tree-more-{page}"),
        (None, true) => "pages-tree-more-mine".to_owned(),
        (None, false) => "pages-tree-more-shared".to_owned(),
    };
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
        .when(is_picked, |more| more.bg(theme.surface))
        .child(words)
        .aria_label(match (refused.is_some(), mine) {
            (false, _) => words.to_owned(),
            (true, true) => words::again_in(words::MINE),
            (true, false) => words::again_in(words::SHARED),
        })
        .aria_level(depth + 1)
        .aria_selected(false)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface));
    (refused, more)
}

/// All a page's row draws: the page found, whether it is the one open here, whether it unfolds, and
/// whether the keys are on it or would come to it first.
#[derive(PartialEq)]
struct Shown {
    found: Found,
    here: bool,
    open: bool,
    is_picked: bool,
    is_active: bool,
}

fn tree_row(shown: &Shown, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let Shown {
        found,
        here,
        open,
        is_picked,
        is_active,
    } = shown;
    let (here, open) = (*here, *open);
    let page = found.page;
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
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.fold(page, cx));
            slot.id(ElementId::Name(format!("pages-tree-fold-{page}").into()))
                .child(design::fold_mark(open, k.ladder.icon_row).text_color(theme.muted))
                .role(Role::Button)
                .aria_label(words::pages_under(&label))
                .aria_expanded(open)
                .cursor_pointer()
                .on_click(toggle)
                .consumes_click()
                .into_any_element()
        }
        false => slot.into_any_element(),
    };
    let opens = cx.listener(move |view: &mut Pages, press: &ClickEvent, _, cx| {
        let lifts = matches!(press, ClickEvent::Touch(touch) if touch.long_press);
        if !lifts {
            view.press_in_tree(Pick::Page(page), cx);
        }
    });
    let row = div()
        .id(ElementId::Name(format!("pages-tree-{page}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .pl(indented(found.depth))
        .pr(space::BLOCK)
        .when(*is_picked, |row| row.bg(theme.surface))
        .when(here, |row| row.bg(theme.accent_soft))
        .when(folds, |row| row.aria_expanded(open))
        .child(fold)
        .child(design::icon("file-text", k.ladder.icon_row).text_color(theme.muted))
        .child(
            design::goes_on(
                super::title_key(page),
                design::one_line(div(), &k.ladder).child(label.clone()),
            )
            .flex_1(),
        )
        .aria_label(label)
        .aria_level(found.depth + 1)
        .aria_selected(here)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface));
    design::item(row, Role::TreeItem, *is_active).on_click(opens)
}
