//! The pages down the side, drawn: each place's tree with a chevron on a page that holds entries,
//! its rows carried by the design's `CarriedRows`, and while the field searches, each place's hits
//! with the words found marked.
use std::rc::Rc;

use json_render_spec::is_fence;
use pages_contract::{Kind, PageId};
use view::HighlightStyle;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::places::LevelAt;
use crate::search::Marked;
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
        Line::Link { .. } | Line::More { .. } => None,
    };
    let drawn: Rc<[PageId]> = lines.iter().filter_map(page).collect();
    let picks: Rc<[Pick]> = lines.iter().map(|line| line.pick(mine)).collect();
    let (moved, pressed) = (picks.clone(), picks.clone());
    let at = view.tree_at(&picks);
    let list = design::composite(ElementId::Name(id.into()), Role::Tree, named)
        .active(at, picks.len())
        .on_move(cx.processor(move |view: &mut Pages, index: usize, _, cx| {
            if let Some(pick) = moved.get(index) {
                view.pick_in_tree(pick.clone(), cx);
            }
        }))
        .on_press(
            cx.listener(move |view: &mut Pages, press: &design::Press, _, cx| {
                if let Some(pick) = pressed.get(press.index) {
                    view.press_in_tree(pick.clone(), cx);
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
                    link: view.link(found.page),
                    here: view
                        .doc
                        .as_ref()
                        .is_some_and(|doc| doc.page.id == found.page),
                    open: view.unfolded.contains(&found.page),
                    reading: view
                        .places
                        .under
                        .get(&found.page)
                        .is_some_and(|level| level.is_loading()),
                    is_picked,
                    is_active: index == at,
                };
                let (id, k) = (format!("pages-tree-{}", found.page), *k);
                let shown = (shown, k.ladder);
                carried.row(&found.page, &id, shown, cx, move |_, (shown, _), cx| {
                    tree_row(shown, cx, &k)
                });
            }
            Line::Link { link, depth, .. } => {
                let row = link_row(view, link, *depth, is_picked, k);
                carried.child(items.item(index, row, Role::TreeItem));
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
    if is_read {
        let none = design::quiet(words::NONE_YET, &k.theme).id(named("none"));
        return none.px(space::BLOCK);
    }
    let pages = design::coming(named("reading"), words::READING_PAGES, &k.ladder, &k.theme);
    let pages = pages.names(design::Lead::Icon, design::placeholder::PAGE);
    pages.build()
}

pub(crate) fn hits(view: &Pages, id: String, mine: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let hits = view.hits.of(mine);
    let quiet = |said: String| design::quiet(said, &theme).px(space::BLOCK);
    let searching = || {
        let id = ElementId::Name(format!("{id}-reading").into());
        let found = design::coming(id, words::SEARCHING, &k.ladder, &theme);
        found
            .rows(design::Lead::Icon, design::placeholder::ROWS)
            .build()
    };
    let reads_on =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.more_hits(mine, cx));
    if let Some(refusal) = hits.and_then(|hits| hits.failed()) {
        let said = design::sentence(refusal);
        let refused = design::refused(&id, said, &k.ladder, &theme, reads_on);
        return div().px(space::BLOCK).child(refused).into_any_element();
    }
    let Some(hits) = hits.filter(|hits| !hits.is_loading()) else {
        return searching().into_any_element();
    };
    if hits.rows().is_empty() {
        return quiet(words::NO_PAGES_MATCH.to_owned()).into_any_element();
    }
    let rows: Vec<AnyElement> = (hits.rows().iter())
        .map(|found| hit_row(view, found, cx, k))
        .collect();
    let more = format!("{id}-more");
    let names = (more.as_str(), say!(results));
    let more = design::show_more(hits.further(), names, &k.ladder, &theme, reads_on);
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .flex_col()
        .children(rows)
        .children(more)
        .into_any_element()
}

fn hit_row(view: &Pages, found: &Marked, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Marked {
        hit,
        terms,
        is_kept,
    } = found;
    let page = hit.page.id;
    let block = hit.block.as_ref().map(|block| block.id);
    let here = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
    let mark = HighlightStyle {
        background_color: Some(theme.warning_soft),
        ..HighlightStyle::default()
    };
    let is_a_screen = |kind: &Kind| matches!(kind, Kind::Code { lang } if is_fence(lang));
    let read = hit.block.as_ref().filter(|block| !is_a_screen(&block.kind));
    let said = read.map(|block| {
        let (line, found) = ::words::excerpt(&block.text, terms);
        let marks: Vec<_> = found.into_iter().map(|range| (range, mark)).collect();
        design::one_line(div(), &k.ladder)
            .text_color(theme.muted)
            .text_type(design::text::SECONDARY)
            .child(StyledText::new(line).with_highlights(marks))
    });
    let title = design::one_line(div(), &k.ladder).child(words::shown_title(&hit.title));
    let leads = view.link_to_hit(page, block);
    let opens =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.open_hit(page, block, cx));
    let row = div()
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
        .when(*is_kept, |row| kept(row, k))
        .role(Role::Button)
        .focusable()
        .hover(move |style| style.bg(theme.surface))
        .when_some(leads, |row, link| row.resource(link))
        .on_click(opens);
    design::pressed_row(row, &k.ladder).into_any_element()
}

fn kept(row: Stateful<Div>, k: &Kit) -> Stateful<Div> {
    let lock = design::icon("lock", k.ladder.icon_row).text_color(k.theme.muted);
    row.child(lock).aria_description(say!(only_you_can_read_it))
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
            .text_type(design::text::SECONDARY)
            .child(refused.to_owned())
    });
    let words = match (refused.is_some(), under) {
        (true, _) => words::TRY_AGAIN,
        (false, Some(_)) => crate::sentences::show_more,
        (false, None) => words::MORE_PAGES,
    };
    let more = div()
        .id(ElementId::Name(id.into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .pl(worded(depth))
        .pr(space::BLOCK)
        .text_color(theme.muted)
        .text_type(design::text::SECONDARY)
        .when(is_picked, |more| more.bg(theme.surface))
        .child(words)
        .aria_label(match (refused.is_some(), mine) {
            (false, _) => words.to_owned(),
            (true, true) => words::again_in(&words::MINE),
            (true, false) => words::again_in(&words::WORKSPACE),
        })
        .aria_level(depth + 1)
        .aria_selected(false)
        .hover(move |style| style.bg(theme.surface));
    (refused, more)
}

fn fold_slot() -> Div {
    div()
        .flex_none()
        .min_w(SMALLEST_PRESS)
        .min_h(SMALLEST_PRESS)
        .flex()
        .items_center()
        .justify_center()
}

fn link_row(view: &Pages, link: &str, depth: usize, is_picked: bool, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let title = view.labels.title(link);
    let label = title.as_deref().map(words::shown_title);
    let row = div()
        .id(ElementId::Name(format!("pages-tree-link-{link}").into()))
        .min_h(k.ladder.row)
        .flex()
        .items_center()
        .gap(space::SM)
        .pl(indented(depth))
        .pr(space::BLOCK)
        .when(is_picked, |row| row.bg(theme.surface))
        .child(fold_slot())
        .child(design::icon("link", k.ladder.icon_row).text_color(theme.muted))
        .aria_level(depth + 1)
        .aria_selected(false)
        .hover(move |style| style.bg(theme.surface))
        .resource(link.to_owned());
    match label {
        Some(label) => {
            let title = design::one_line(div(), &k.ladder)
                .flex_1()
                .min_w_0()
                .child(label.clone());
            row.aria_label(label).child(title)
        }
        None => row
            .aria_label(words::LINK)
            .child(design::reading("reading", words::LINK, &theme)),
    }
}

/// All a page's row draws: the page found, whether it is the one open here, whether it unfolds, and
/// whether the keys are on it or would come to it first.
#[derive(PartialEq)]
struct Shown {
    found: Found,
    link: Option<String>,
    here: bool,
    open: bool,
    reading: bool,
    is_picked: bool,
    is_active: bool,
}

fn tree_row(shown: &Shown, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let Shown {
        found,
        link,
        here,
        open,
        reading,
        is_picked,
        is_active,
    } = shown;
    let (here, open) = (*here, *open);
    let page = found.page;
    let label = words::shown_title(&found.title);
    let slot = fold_slot();
    let folds = found.has_children;
    let fold = match folds {
        true => {
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.fold(page, cx));
            slot.id(ElementId::Name(format!("pages-tree-fold-{page}").into()))
                .child(design::fold_mark(open, k.ladder.icon_row).text_color(theme.muted))
                .role(Role::Button)
                .aria_label(words::items_under(&label))
                .aria_expanded(open)
                .on_click(toggle)
                .consumes_click()
                .into_any_element()
        }
        false => slot.into_any_element(),
    };
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.press_in_tree(Pick::Page(page), cx)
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
        .when(*reading, |row| {
            row.child(design::reading(
                "reading",
                words::items_under(&label),
                &theme,
            ))
        })
        .when(found.is_kept, |row| kept(row, k))
        .aria_label(label)
        .aria_level(found.depth + 1)
        .aria_selected(here)
        .hover(move |style| style.bg(theme.surface))
        .when_some(link.clone(), |row, link| row.resource(link));
    design::item(row, Role::TreeItem, *is_active).on_click(opens)
}
