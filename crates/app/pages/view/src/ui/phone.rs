//! Pages under a finger: the pages and their search as the root screen, a page over it with Back, the
//! toolbar over the keyboard while a block is being written in, and in sheets the page's discussions,
//! its history and the menu its title opens.
use pages_contract::BlockId;
use shareable_view::ui;
use view::design::{self, Nav, space};
use view::faces::Wearer;
use view::prelude::*;
use view::wire::Mark;

use crate::block::{Kind, Shape};
use crate::doc::{Doc, Way};
use crate::{Cx, Kit, Pages, Side, more, words};

const DETENTS: [f32; 2] = [0.5, 1.0];

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) fn render(view: &Pages, ladder: design::Ladder, cx: Cx) -> AnyElement {
    let k = &super::kit(view, ladder, cx);
    let screen = match (&view.doc, view.shows_the_list()) {
        (Some(doc), _) => page(view, doc, cx, k),
        (None, false) => unread(view, cx, k),
        (None, true) => places(view, cx, k),
    };
    let dismiss = cx.listener(|view: &mut Pages, _: &(), _, cx| {
        let side = view.side;
        view.show_side(side, cx)
    });
    let sheet = match (&view.doc, view.side) {
        (Some(_), Side::History) => Some(
            design::sheet("pages-history-sheet", words::HISTORY, &k.ladder, &k.theme)
                .detents(DETENTS)
                .on_dismiss(dismiss)
                .child(super::history::panel(view, cx, k, None).h_full())
                .into_any_element(),
        ),
        (Some(_), Side::Discussion) => Some(
            design::sheet(
                "pages-discussion-sheet",
                words::DISCUSSION,
                &k.ladder,
                &k.theme,
            )
            .detents(DETENTS)
            .on_dismiss(dismiss)
            .child(super::discussion::panel(view, cx, k, None).h_full())
            .into_any_element(),
        ),
        _ => None,
    };
    let pops = !view.shows_the_list() && view.visits.pops(1);
    let back = pops.then(|| cx.listener(|view: &mut Pages, _: &BackEvent, _, cx| view.close(cx)));
    let find =
        cx.listener(|view: &mut Pages, _: &KeyDownEvent, window, cx| view.find_open(window, cx));
    div()
        .id("pages")
        .role(Role::Group)
        .aria_label(words::PAGES)
        .when(view.doc.is_some(), |pages| {
            pages
                .capture_any_mouse_down(super::press_begins(cx))
                .capture_shortcut(view::Shortcut::FIND, find)
        })
        .size_full()
        .flex()
        .flex_col()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(k.ladder.body)
        .child(screen)
        .children(sheet)
        .children(page_menu(view, cx, k))
        .children(view.outside_sheet(cx, k))
        .children(view.aloud(cx))
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn page_menu(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    view.doc.as_ref()?;
    view.open_page.page_menu?;
    let row = |id: &'static str, label: Words, glyph: &'static str, press: Press| {
        design::sheet_row(id, label, &k.ladder, &k.theme, press).icon(glyph)
    };
    let dismiss = cx.listener(|view: &mut Pages, _: &(), _, cx| view.put_page_menu_away(cx));
    let find: Press = Box::new(
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.pick_find(window, cx)),
    );
    let history: Press = Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.put_page_menu_away(cx);
        view.show_history(cx);
    }));
    let copy: Press = Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.copy_markdown_from(more::COPY_ITEM, cx)
    }));
    let copied = view.open_page.answers.of(more::COPY_ITEM, cx);
    let call = view.call_offered().map(|offered| {
        let opens: Press = Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
            view.put_page_menu_away(cx);
            view.open_call(cx);
        }));
        row(more::CALL_ITEM, offered, call_view::ui::GLYPH, opens)
    });
    let place = view.shows_my_place().map(|shown| {
        let turn: Press =
            Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.turn_my_place(cx)));
        let (label, glyph) = super::my_place(shown);
        row(more::PLACE_ITEM, label, glyph, turn).busy(view.is_turning_my_place())
    });
    let day = view.puts_on_a_day().map(|form| {
        let open: Press = Box::new(cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
            view.put_page_menu_away(cx);
            cx.host().open_link(&form);
        }));
        let words = days_view::ui::PUT_IT_ON_A_DAY;
        row(more::DAY_ITEM, words, "calendar-plus", open)
    });
    let outside = view.opens_outside().then(|| {
        let shows: Press = Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
            view.put_page_menu_away(cx);
            view.show_its_links(cx);
        }));
        row(more::OUTSIDE, ui::CALLED, more::OUTSIDE_GLYPH, shows)
    });
    let remove = view.may_remove().then(|| {
        let asks: Press = Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
            view.put_page_menu_away(cx);
            view.open_page.asks_to_remove = true;
        }));
        let is_on_its_way = view.is_removing();
        row(more::REMOVE_ITEM, words::DELETE_PAGE, "trash", asks)
            .danger()
            .busy(is_on_its_way)
    });
    let rows = div()
        .flex()
        .flex_col()
        .pb(space::BLOCK)
        .children(call)
        .child(row(more::FIND_ITEM, words::FIND_IN_PAGE, "search", find))
        .child(row(
            more::HISTORY_ITEM,
            words::HISTORY,
            "rotate-ccw-clock",
            history,
        ))
        .child(row(more::COPY_ITEM, words::COPY_MARKDOWN, "copy", copy).done(words::COPIED, copied))
        .children(day)
        .children(place)
        .children(outside)
        .children(remove);
    let sheet = design::sheet(more::SHEET, words::PAGE_ACTIONS, &k.ladder, &k.theme)
        .detents(DETENTS)
        .on_dismiss(dismiss)
        .child(rows);
    Some(sheet.into_any_element())
}

fn places(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let mut place = |id: &str, named, mine| {
        if view.searching() {
            return super::tree::hits(view, format!("{id}-hits"), mine, cx, k);
        }
        let list = super::tree::list(view, format!("{id}-list"), named, mine, true, cx, k);
        let list = list.unwrap_or_else(|| super::tree::unlisted(view, id, mine, k));
        list.into_any_element()
    };
    let shared = place("pages-shared", &words::WORKSPACE, false);
    let mine = place("pages-mine", &words::MINE, true);
    let new = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.new_page(pages_contract::Place::Shared, cx)
    });
    let reader = (view.me).map_or_else(Wearer::unknown, |me| view.faces().of(me));
    let (page, room) = design::page(
        "pages-places",
        words::PAGES,
        Nav::root(reader),
        &k.ladder,
        &theme,
    )
    .shrinks("pages-places-list");
    let page = match view.only_reads() {
        true => page,
        false => page.trailing(
            design::icon_button(
                "pages-new",
                design::icon("plus", k.ladder.icon),
                words::NEW_PAGE,
                &k.ladder,
                &theme,
                new,
            )
            .enabled(view.making.is_none()),
        ),
    };
    let list = div()
        .id("pages-places-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(room)
        .child(super::search_field(view, cx, k))
        .child(design::section_head(
            "pages-shared",
            words::WORKSPACE,
            &k.ladder,
            &theme,
        ))
        .child(shared)
        .when(!view.only_reads(), |list| {
            let mine_head = design::section_head("pages-mine", words::MINE, &k.ladder, &theme);
            list.child(mine_head).child(mine)
        })
        .children(super::removed::section(view, cx, k));
    page.children(super::note(view, cx, k))
        .child(design::carried_within(view, list, cx).flex_1())
        .child(design::carried_said(view, cx))
        .into_any_element()
}

fn over_the_list(view: &Pages, cx: Cx) -> Nav {
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.step_back(cx));
    match (view.visits.landed_on(1), view.visits.pops(1)) {
        (false, true) => Nav::back_to(1, words::PAGES.to_owned(), back),
        (false, false) => Nav::back(1, back),
        (true, _) => {
            let list = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.step_under(cx));
            Nav::landed(1, back, words::PAGES.to_owned(), list)
        }
    }
}

fn unread(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let nav = over_the_list(view, cx);
    let (title, is_still_read) = super::unread::title(view);
    let page = design::page("pages-page", title, nav, &k.ladder, &k.theme);
    let page = match is_still_read {
        true => page.still_read(),
        false => page,
    };
    page.children(super::note(view, cx, k))
        .child(
            div()
                .id("pages-scroll")
                .flex_1()
                .min_h_0()
                .child(super::unread::body(view, cx, k)),
        )
        .into_any_element()
}

fn page(view: &Pages, doc: &Doc, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let title = view.on_paper().unwrap_or(doc).called();
    let acts = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.open_page_menu(cx));
    let discussion =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    let nav = over_the_list(view, cx);
    let is_open = view.open_page.page_menu.is_some();
    let page = design::page("pages-page", title, nav, &k.ladder, &theme);
    let page = match view.open_page.is_just_made {
        true => page,
        false => page.goes_on(super::title_key(doc.page.id)),
    };
    let page = page.drops(words::PAGE_ACTIONS, is_open, acts);
    let page = match doc.saving.why_not() {
        Some(why) => page.caption(why.to_owned()),
        None => page,
    };
    let page = match super::languages::button(view, cx, k) {
        Some(globe) => page.trailing(globe),
        None => page,
    };
    page.trailing(super::talk_line::button(view, k, discussion))
        .children(super::removing(view, cx, k))
        .children(super::languages::line(view, cx, k))
        .children(view.outside_line(cx, k))
        .children(view.call_line(cx, k))
        .children(super::nobody(view, cx, k))
        .children(super::find::bar(view, cx, k))
        .children(super::note(view, cx, k))
        .child(
            div()
                .id("pages-scroll")
                .flex_1()
                .min_h_0()
                .child(super::blocks::paper(view, cx, k)),
        )
        .children(under_the_page(view, cx, k))
        .into_any_element()
}

fn under_the_page(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let linking = super::linking::bar(view, cx, k).map(|bar| {
        bar.flex_none()
            .border_t_1()
            .border_color(k.theme.border)
            .bg(k.theme.surface)
            .into_any_element()
    });
    let row = view.open_page.focus.row().filter(|_| !view.only_shows());
    linking.or_else(|| row.map(|row| keyboard_bar(view, row, cx, k)))
}

fn keyboard_bar(view: &Pages, row: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let to_link = (view.doc.as_ref()).and_then(|doc| doc.words_to_link(row));
    let written = view.doc.as_ref().and_then(|doc| doc.row(row));
    let takes_marks =
        written.is_some_and(|row| row.block.kind.has_inline() & !row.selection().is_empty());
    let tool = |id: &'static str, glyph: &'static str, label: Words, press: Press| {
        design::icon_button(
            id,
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            move |event, window, app| press(event, window, app),
        )
        .flex_1()
        .min_w_0()
    };
    let can_undo = view.doc.as_ref().is_some_and(Doc::has_a_step);
    let undo: Press = Box::new(
        cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
            view.take_back(Way::Back, window, cx);
            view.goes_on_writing(event, window);
        }),
    );
    let marks = |id: &'static str, glyph: &'static str, label: Words, mark: Mark, cx: Cx| {
        let is_on = written.is_some_and(|row| row.is_marked(&mark));
        let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.mark_selection(mark.clone(), window, cx)
        });
        super::blocks::says_if_on(tool(id, glyph, label, Box::new(press)), is_on, &theme)
    };
    let turn = |kind: Kind, cx: Cx| -> Press {
        Box::new(
            cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                if let Some(row) = view.open_page.focus.row() {
                    view.turn(row, kind.clone(), cx);
                    view.focus_row(row, window);
                }
            }),
        )
    };
    let add: Press = Box::new(
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.add_block(window, cx)),
    );
    let comment: Press =
        Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.start_comment(cx)));
    let bar = div()
        .id("pages-keyboard-bar")
        .overflow_x_scroll()
        .flex_none()
        .h(k.ladder.control)
        .flex()
        .items_center()
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(tool("pages-bar-add", "plus", words::ADD_BLOCK, add))
        .child(tool("pages-bar-undo", "undo-2", words::UNDO, undo).enabled(can_undo));
    let comment = tool(
        "pages-bar-comment",
        "message-square-plus",
        words::COMMENT,
        comment,
    );
    if let Some(asks) = super::tables::on_the_bar(view, cx, k) {
        return bar.children(asks).child(comment).into_any_element();
    }
    let link = Mark::Link(String::new());
    bar.child(marks("pages-bar-bold", "bold", words::BOLD, Mark::Strong, cx).enabled(takes_marks))
        .child(
            marks(
                "pages-bar-italic",
                "italic",
                words::ITALIC,
                Mark::Emphasis,
                cx,
            )
            .enabled(takes_marks),
        )
        .child(marks("pages-bar-code", "code", words::CODE, Mark::Code, cx).enabled(takes_marks))
        .child(marks("pages-bar-link", "link", words::LINK, link, cx).enabled(to_link.is_some()))
        .child(tool(
            "pages-bar-list",
            "list",
            words::LIST,
            turn(Kind::Bullet { indent: 0 }, cx),
        ))
        .child(tool(
            "pages-bar-todo",
            "square-check",
            words::TODO,
            turn(Kind::Todo { indent: 0 }, cx),
        ))
        .child(comment)
        .into_any_element()
}
