//! Pages under a pointer: with no page open, the search, the Shared and Mine trees and the pages
//! deleted; else the open page with its state and actions, and beside it its history or its discussion
//! (`across.rs`, `blocks.rs`, `here.rs`, `contents.rs`, `history.rs`, `discussion.rs`, `phone.rs`,
//! `removed.rs`, `tree.rs`).
use view::design::{self, SidePane, space};
use view::prelude::*;
use view::{Anchor, Div, Edges, Point, Stateful};

use crate::unsent::Saving;
use crate::{Cx, Kit, Pages, Side, more, words};

pub(crate) mod across;
mod at_work;
pub(crate) mod blocks;
pub(crate) mod contents;
pub(crate) mod discussion;
pub(crate) mod find;
pub(crate) mod follows;
mod fresh;
mod here;
pub(crate) mod history;
mod languages;
mod light;
mod linking;
mod offer;
pub(crate) mod phone;
mod reads;
mod removed;
mod tables;
mod talk_line;
pub(crate) mod tree;
pub(crate) mod unread;

const SIDE_W: f32 = 340.;

fn title_key(page: pages_contract::PageId) -> String {
    format!("pages-{page}-title")
}

fn beside(view: &Pages) -> SidePane {
    SidePane::after(SIDE_W, SIDE_W).wants(view.side_w)
}

/// How wide the side beside the page is asked to be, where one is shown.
fn side_w(view: &Pages) -> Option<f32> {
    match view.side {
        Side::None => None,
        Side::History | Side::Discussion => Some(view.side_w),
    }
}

pub(crate) fn measured<T: PartialEq + Clone + 'static>(
    view: &Pages,
    cx: &App,
    of: impl Fn(f32) -> T + 'static,
) -> T {
    let side = side_w(view).map(|_| beside(view));
    let drawn = f32::from(cx.rem_size()) / design::ROOT as f32;
    cx.measure(move |size| {
        let side = side.map_or(0., |side| side.width(size.width));
        of((f32::from(size.width) - side) / drawn)
    })
}

/// The side of a line of writing a popup stands on. A pane with no room there turns it to the
/// line's other side, and it leaves the line to be read on both.
#[derive(Clone, Copy)]
pub(crate) enum Stands {
    Over,
    Under,
}

pub(crate) fn popup_by(
    stands: Stands,
    (tall, gap): (Pixels, Pixels),
    frame: impl IntoElement,
) -> AnyElement {
    let middle = tall / 2.;
    let clear = middle + gap;
    let slot = div().absolute().left_0();
    let (slot, anchor, above) = match stands {
        Stands::Over => (slot.top(middle), Anchor::BottomLeft, clear),
        Stands::Under => (slot.bottom(middle), Anchor::TopLeft, -clear),
    };
    popup_clear_of(slot, anchor, above, frame)
}

fn popup_clear_of(slot: Div, anchor: Anchor, above: Pixels, frame: impl IntoElement) -> AnyElement {
    slot.child(deferred(
        anchored()
            .anchor(anchor)
            .offset(Point::new(px(0.), -above))
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame),
    ))
    .into_any_element()
}

pub(crate) fn kit(view: &Pages, ladder: design::Ladder, cx: &App) -> Kit {
    Kit {
        theme: *cx.global::<Theme>(),
        ladder,
        margins_hold_faces: across::margins_hold_faces(view, cx),
        tells: view.still_tells(),
    }
}

/// Around the page and every control beside it, so it is told who was writing before the control a
/// press falls on takes the keyboard.
fn press_begins(cx: Cx) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(|view: &mut Pages, _: &MouseDownEvent, _, _| view.open_page.focus.press_begins())
}

pub(crate) fn render(view: &Pages, ladder: design::Ladder, cx: Cx) -> AnyElement {
    let k = &kit(view, ladder, cx);
    let body = match view.doc.is_some() {
        true => blocks::paper(view, cx, k).into_any_element(),
        false => unread::body(view, cx, k),
    };
    let scroll = div()
        .id("pages-scroll")
        .flex_1()
        .min_w_0()
        .h_full()
        .child(body);
    let page = contents::around(view, scroll.into_any_element(), cx, k);
    let page = div().h_full().child(page);
    let main = div()
        .id("pages-main")
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(header(view, cx, k))
        .children(removing(view, cx, k))
        .children(languages::line(view, cx, k))
        .children(view.outside_line(cx, k))
        .children(view.call_line(cx, k))
        .children(nobody(view, cx, k))
        .children(find::bar(view, cx, k))
        .children(note(view, cx, k))
        .child(match side(view, cx, k) {
            Some((divider, aside)) => split(view, page, divider, aside, cx),
            None => div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(page.flex_1().min_w_0()),
        });
    let menu = page_menu(view, cx, k);
    let close =
        cx.listener(|view: &mut Pages, _: &(), window, cx| view.close_page_menu(window, cx));
    let main = modal_overlay(more::OVERLAY, words::PAGE_ACTIONS, main, menu).on_dismiss(close);
    let find =
        cx.listener(|view: &mut Pages, _: &KeyDownEvent, window, cx| view.find_open(window, cx));
    div()
        .id("pages")
        .role(Role::Group)
        .aria_label(words::PAGES)
        .when(view.doc.is_some(), |pages| {
            pages
                .capture_any_mouse_down(press_begins(cx))
                .capture_shortcut(view::Shortcut::FIND, find)
        })
        .size_full()
        .flex()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(design::text::BODY)
        .child(match view.shows_the_list() {
            true => nav(view, cx, k).into_any_element(),
            false => main.into_any_element(),
        })
        .children(view.outside_sheet(cx, k))
        .children(view.aloud(cx))
        .into_any_element()
}

fn nav(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let place = |id: &'static str,
                 label: &'static str,
                 folder: Option<pages_contract::Place>,
                 mine: bool,
                 cx: Cx| {
        let searching = view.searching();
        let hits = (folder.is_some() & searching)
            .then(|| tree::hits(view, format!("{id}-hits"), mine, cx, k));
        let list = (folder.is_some() & !searching)
            .then(|| tree::list(view, format!("{id}-list"), label, mine, false, cx, k))
            .flatten();
        let unlisted = (list.is_none() & !searching).then(|| tree::unlisted(view, id, mine, k));
        let new = folder.clone().filter(|_| !view.only_reads()).map(|folder| {
            let make = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
                view.new_page(folder.clone(), cx)
            });
            design::icon_button(
                ElementId::Name(format!("{id}-new").into()),
                design::icon("plus", k.ladder.icon_row),
                words::new_page_in(label),
                &k.ladder,
                &theme,
                make,
            )
            .enabled(view.making.is_none())
        });
        div()
            .flex()
            .flex_col()
            .child(design::section_head(id, label, &k.ladder, &theme).children(new))
            .children(list)
            .children(hits)
            .children(unlisted)
    };
    let search = search_field(view, cx, k);
    let tree = div()
        .id("pages-tree")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(place(
            "pages-shared",
            &words::WORKSPACE,
            Some(pages_contract::Place::Shared),
            false,
            cx,
        ))
        .when(!view.only_reads(), |tree| {
            tree.child(place("pages-mine", &words::MINE, view.home(), true, cx))
        })
        .children(removed::section(view, cx, k));
    div()
        .id("pages-nav")
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(search)
        .children(note(view, cx, k))
        .child(design::carried_within(view, tree, cx).flex_1())
        .child(design::carried_said(view, cx))
}

fn search_field(view: &Pages, cx: Cx, k: &Kit) -> Div {
    let changed =
        cx.listener(|view: &mut Pages, _: &view::wire::TextChange, _, cx| view.search_changed(cx));
    let field = design::field(
        view::Input::new(crate::search::FIELD, &view.search, words::SEARCH)
            .placeholder(words::SEARCH)
            .on_change(changed),
        &k.ladder,
        &k.theme,
    )
    .lead("search");
    let clear =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.clear_search(window, cx));
    let clear = design::icon_button(
        "pages-search-clear",
        design::icon("x", k.ladder.icon),
        words::CLEAR_SEARCH,
        &k.ladder,
        &k.theme,
        clear,
    );
    let is_typed_in = !view.search.text().is_empty();
    field
        .with_clear(is_typed_in.then_some(clear))
        .into_element()
        .px(space::BLOCK)
        .py(space::MD)
}

fn header(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(doc) = &view.doc else {
        let (title, is_still_read) = unread::title(view);
        let header = design::page_header("pages-head", title, &k.ladder, &theme);
        return match is_still_read {
            true => header.still_read().into_any_element(),
            false => header.into_any_element(),
        };
    };
    let title = view.on_paper().unwrap_or(doc).called();
    let state = doc.saving.said().to_owned();
    let history = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
        view.show_history(cx);
        keys_follow(view, event, window);
    });
    let discussion = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
        view.show_side(Side::Discussion, cx);
        keys_follow(view, event, window);
    });
    let wide = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.wide = !view.wide;
        cx.notify();
    });
    let remove = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        if !view.is_removing() {
            view.open_page.asks_to_remove = !view.open_page.asks_to_remove;
            cx.notify();
        }
    });
    let removable = view.may_remove().then(|| {
        action(
            "pages-remove",
            "trash",
            words::DELETE_PAGE,
            view.open_page.asks_to_remove | view.is_removing(),
            remove,
            k,
        )
    });
    let outside = view.opens_outside().then(|| {
        let shows = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_its_links(cx));
        action(
            more::OUTSIDE,
            more::OUTSIDE_GLYPH,
            shareable_view::ui::CALLED,
            view.shows_its_links(),
            shows,
            k,
        )
    });
    design::page_header("pages-head", title, &k.ladder, &theme)
        .state(match doc.saving {
            Saving::Sending => design::under_way("pages-saving", state, &theme).into_any_element(),
            _ => design::quiet(state, &theme).into_any_element(),
        })
        .when_some(view.call_button(cx, k), |head, call| head.action(call))
        .action(action(
            "pages-wide",
            "maximize",
            words::WIDE,
            view.wide,
            wide,
            k,
        ))
        .action(action(
            "pages-history",
            "rotate-ccw-clock",
            words::HISTORY,
            view.side == Side::History,
            history,
            k,
        ))
        .action(talk_line::button(view, k, discussion).opened(view.side == Side::Discussion))
        .when_some(languages::button(view, cx, k), |head, globe| {
            head.action(globe)
        })
        .when_some(outside, |head, outside| head.action(outside))
        .when_some(removable, |head, removable| head.action(removable))
        .action(more_button(view, cx, k))
        .into_any_element()
}

const ASK_W: view::Rems = design::rem(220.);

fn removing(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let is_on_its_way = view.is_removing();
    let is_shown = view.open_page.asks_to_remove | is_on_its_way;
    if !is_shown | !view.may_remove() {
        return None;
    }
    let cancel = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.open_page.asks_to_remove = false;
        cx.notify();
    });
    let says = design::Says {
        slide: words::SLIDE_TO_DELETE.said(),
        done: words::DELETING.said(),
        glyph: "trash",
    };
    let track = design::slide_to(
        "pages-remove-confirm",
        says,
        (view.open_page.slid, is_on_its_way),
        &k.ladder,
        &k.theme,
        cx,
        |view| &mut view.open_page.slid,
        |view, _, cx| view.remove_page(cx),
    );
    let cancel = design::button(
        "pages-remove-cancel",
        words::CANCEL,
        &k.ladder,
        &k.theme,
        cancel,
    )
    .kind(design::Kind::Quiet)
    .enabled(!is_on_its_way);
    Some(
        div()
            .id("pages-removing")
            .px(space::BLOCK)
            .py(space::SM)
            .flex()
            .gap(space::MD)
            .when(k.ladder.touch, |asks| asks.flex_col())
            .when(!k.ladder.touch, |asks| asks.items_center().flex_wrap())
            .bg(k.theme.warning_soft)
            .child(
                div()
                    .when(!k.ladder.touch, |ask| ask.flex_1().min_w(ASK_W))
                    .child(words::DELETE_ASK),
            )
            .child(design::slide_verbs(track, cancel, &k.ladder))
            .into_any_element(),
    )
}

fn action(
    id: &'static str,
    glyph: &'static str,
    label: Words,
    on: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Kit,
) -> impl IntoElement {
    design::icon_button(
        id,
        design::icon(glyph, k.ladder.icon),
        label,
        &k.ladder,
        &k.theme,
        press,
    )
    .opened(on)
}

fn more_button(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let open = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.open_page_menu(cx));
    let waits = view
        .open_page
        .page_menu
        .is_some_and(|menu| menu.at.is_none());
    let placed = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, window, cx| {
        view.place_page_menu(*bounds, window, cx)
    });
    let shown = view.open_page.page_menu.is_some();
    let answer = view.open_page.answers.of(more::BUTTON, cx);
    let (side, theme) = (k.ladder.icon, &k.theme);
    let button = design::icon_button(
        more::BUTTON,
        design::done_icon("ellipsis", words::COPIED, answer, side, theme),
        words::MORE_ACTIONS,
        &k.ladder,
        theme,
        open,
    )
    .drops(shown);
    div()
        .relative()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(button)
        .when(waits, |slot| {
            slot.child(
                sensor(more::ANCHOR, div().size_full())
                    .absolute()
                    .inset_0()
                    .on_bounds(placed),
            )
        })
        .into_any_element()
}

fn page_menu(view: &Pages, cx: Cx, k: &Kit) -> Option<design::Menu> {
    view.doc.as_ref()?;
    let menu = view.open_page.page_menu?;
    let at = menu.at?;
    let find =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.pick_find(window, cx));
    let copy =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.copy_markdown(window, cx));
    let moved =
        cx.processor(|view: &mut Pages, index: usize, _, cx| view.move_in_page_menu(index, cx));
    let find = design::menu_item(
        more::FIND_ITEM,
        words::FIND_IN_PAGE,
        &k.ladder,
        &k.theme,
        find,
    )
    .icon("search");
    let copy = design::menu_item(
        more::COPY_ITEM,
        words::COPY_MARKDOWN,
        &k.ladder,
        &k.theme,
        copy,
    )
    .icon("copy");
    let place = view.shows_my_place().map(|shown| {
        let turn = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
            view.pick_my_place(window, cx)
        });
        let (label, glyph) = my_place(shown);
        design::menu_item(more::PLACE_ITEM, label, &k.ladder, &k.theme, turn).icon(glyph)
    });
    let day = view.puts_on_a_day().map(|form| {
        let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.close_page_menu(window, cx);
            cx.host().open_link(&form);
        });
        let words = days_view::ui::PUT_IT_ON_A_DAY;
        design::menu_item(more::DAY_ITEM, words, &k.ladder, &k.theme, open).icon("calendar-plus")
    });
    let menu = design::menu(more::MENU, words::PAGE_ACTIONS, at, &k.theme)
        .active(menu.active)
        .on_move(moved)
        .item(find)
        .item(copy);
    let items = day.into_iter().chain(place);
    Some(items.fold(menu, design::Menu::item))
}

fn my_place(shown: bool) -> (Words, &'static str) {
    match shown {
        true => (words::HIDE_MY_PLACE, "eye-off"),
        false => (words::SHOW_MY_PLACE, "eye"),
    }
}

fn nobody(view: &Pages, cx: Cx, k: &Kit) -> Option<Stateful<Div>> {
    let is_theirs_to_write = view.doc.as_ref().is_some_and(|doc| !doc.is_anothers());
    let nobody = view.nobody().filter(|_| is_theirs_to_write)?;
    let said = nobody.before(words::KEEP_WHAT_YOU_WRITE.said());
    nobody.line("pages-nobody", said, &k.ladder, &k.theme, cx)
}

fn note(view: &Pages, cx: Cx, k: &Kit) -> Option<Div> {
    let Some(note) = view.said_last() else {
        let nowhere = (view.visits).led_nowhere(|view| &mut view.visits, &k.ladder, &k.theme, cx);
        return nowhere.or_else(|| removed::line(view, cx, k));
    };
    let dismiss = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.dismisses_what_was_said();
        cx.notify();
    });
    let line = div()
        .px(space::BLOCK)
        .py(space::SM)
        .bg(k.theme.danger_soft)
        .text_color(k.theme.danger);
    let (ladder, theme) = (&k.ladder, &k.theme);
    let id = "pages-note";
    let goes_by_itself = view.said_once().is_some();
    if !goes_by_itself {
        return Some(design::stays_line(id, note, line, ladder, theme, dismiss));
    }
    let goes = cx.listener(|view: &mut Pages, _: &(), _, cx| {
        view.dismisses_what_was_said();
        cx.notify();
    });
    let words = note.clone();
    Some(design::goes_line(
        id, words, note, line, ladder, theme, goes,
    ))
}

fn close_button(
    id: impl Into<ElementId>,
    k: &Kit,
    close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    design::icon_button(
        id,
        design::icon("x", k.ladder.icon_row),
        words::CLOSE,
        &k.ladder,
        &k.theme,
        close,
    )
    .into_any_element()
}

fn split(
    view: &Pages,
    page: Div,
    divider: view::ResizeHandle,
    aside: Stateful<Div>,
    cx: Cx,
) -> Div {
    let side = beside(view);
    let (page, aside) = match cx.measure(move |size| side.docks(size.width)) {
        true => (side.rest(page), side.pane(aside)),
        false => (page.flex_1().min_w_0(), aside.flex_none().w(px(SIDE_W))),
    };
    let panes = div().flex_1().min_h_0().flex();
    panes.child(page).child(divider).child(aside)
}

fn keys_follow(view: &Pages, event: &ClickEvent, window: &mut Window) {
    let close = match view.side {
        Side::None => return,
        Side::History => "pages-history-close",
        Side::Discussion => "pages-discussion-close",
    };
    keys_go_to(event, close, window);
}

fn keys_go_to(event: &ClickEvent, to: &'static str, window: &mut Window) {
    if matches!(event, ClickEvent::Keyboard(_)) {
        window.focus(to);
    }
}

fn side(view: &Pages, cx: Cx, k: &Kit) -> Option<(view::ResizeHandle, Stateful<Div>)> {
    view.doc.as_ref()?;
    let panel = match view.side {
        Side::None => return None,
        Side::History => {
            let close = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
                view.show_history(cx);
                keys_go_to(event, "pages-history", window);
            });
            let button = close_button("pages-history-close", k, close);
            history::panel(view, cx, k, Some(button))
        }
        Side::Discussion => {
            let close = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
                view.show_side(Side::Discussion, cx);
                keys_go_to(event, "pages-discussion", window);
            });
            let button = close_button("pages-discussion-close", k, close);
            discussion::panel(view, cx, k, Some(button))
        }
    };
    let aside = div()
        .id("pages-side")
        .h_full()
        .flex()
        .flex_col()
        .child(panel);
    let divider = design::divider(
        "pages-side-resize",
        words::RESIZE_SIDE,
        |view: &Pages, size| beside(view).held(size),
        &k.theme,
        cx,
        |view: &mut Pages, width| view.side_w = width,
    );
    Some((divider, aside))
}
