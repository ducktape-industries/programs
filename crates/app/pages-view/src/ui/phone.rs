//! Pages under a finger: the pages as the root screen, a page over it with Back, the toolbar over
//! the keyboard while a block is being written in (a block, bold, italic, code, link, a list, a
//! to-do, a comment), and the page's discussions and history in sheets.
use pages_contract::BlockId;
use view::design::{self, Nav, space};
use view::faces::Wearer;
use view::prelude::*;
use view::wire::Mark;

use crate::block::{Kind, Shape};
use crate::{Cx, Kit, Pages, Side, words};

const DETENTS: [f32; 2] = [0.5, 1.0];

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) fn render(view: &Pages, ladder: design::Ladder, cx: Cx) -> AnyElement {
    let k = &super::kit(view, ladder, cx);
    let screen = match view.doc.is_some() {
        true => page(view, cx, k),
        false => places(view, cx, k),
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
    let pops = view.doc.is_some() && view.visits.pops(1);
    let back = pops.then(|| cx.listener(|view: &mut Pages, _: &BackEvent, _, cx| view.close(cx)));
    let find_key = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        view.find_key(event, window, cx)
    });
    div()
        .id("pages")
        .role(Role::Group)
        .aria_label(words::PAGES)
        .capture_key_down(find_key)
        .size_full()
        .flex()
        .flex_col()
        .bg(k.theme.background)
        .text_color(k.theme.foreground)
        .text_type(k.ladder.body)
        .child(screen)
        .children(sheet)
        .children(view.aloud(cx))
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn places(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let mut list =
        |id: &str, named, mine| super::tree::list(view, id.into(), named, mine, true, cx, k);
    let shared = list("pages-shared-list", words::SHARED, false);
    let mine = list("pages-mine-list", words::MINE, true);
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
    .trailing(
        design::icon_button(
            "pages-new",
            design::icon("plus", k.ladder.icon),
            words::NEW_PAGE,
            &k.ladder,
            &theme,
            new,
        )
        .enabled(view.making.is_none()),
    )
    .shrinks("pages-places-list");
    let list = div()
        .id("pages-places-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(room)
        .child(design::section_head(
            "pages-shared",
            words::SHARED,
            &k.ladder,
            &theme,
        ))
        .child(shared.unwrap_or_else(|| super::tree::unlisted(view, "pages-shared", false, k)))
        .child(design::section_head(
            "pages-mine",
            words::MINE,
            &k.ladder,
            &theme,
        ))
        .child(mine.unwrap_or_else(|| super::tree::unlisted(view, "pages-mine", true, k)));
    page.child(design::carried_within(view, list, cx).flex_1())
        .child(design::carried_said(view, cx))
        .children(super::note(view, cx, k))
        .into_any_element()
}

fn page(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(doc) = &view.doc else {
        return div().into_any_element();
    };
    let title = doc.title().unwrap_or_else(|| words::UNTITLED.to_owned());
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.step_back(cx));
    let history = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_history(cx));
    let discussion =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    let nav = match view.visits.pops(1) {
        true => Nav::back_to(1, words::PAGES.to_owned(), back),
        false => Nav::back(1, back),
    };
    let place = view.shows_my_place().map(|shown| {
        let turn = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.turn_my_place(cx));
        let (label, glyph) = super::my_place(shown);
        design::icon_button(
            "pages-my-place",
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            turn,
        )
    });
    let page = design::page("pages-page", title, nav, &k.ladder, &theme)
        .goes_on(super::title_key(doc.page.id));
    let page = match place {
        Some(place) => page.trailing(place),
        None => page,
    };
    page.trailing(design::icon_button(
        "pages-history",
        design::icon("rotate-ccw-clock", k.ladder.icon),
        words::HISTORY,
        &k.ladder,
        &theme,
        history,
    ))
    .trailing(design::icon_button(
        "pages-discussion",
        design::icon("messages-square", k.ladder.icon),
        words::DISCUSSION,
        &k.ladder,
        &theme,
        discussion,
    ))
    .children(super::note(view, cx, k))
    .children(super::find::bar(view, cx, k))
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
    let row = view.open_page.focus.row();
    linking.or_else(|| row.map(|row| keyboard_bar(view, row, cx, k)))
}

fn keyboard_bar(view: &Pages, row: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let to_link = (view.doc.as_ref()).and_then(|doc| doc.words_to_link(row));
    let marks = (view.doc.as_ref())
        .and_then(|doc| doc.row(row))
        .is_some_and(|row| row.block.kind.has_inline() & !row.selection().is_empty());
    let is_a_table = (view.doc.as_ref())
        .and_then(|doc| doc.row(row))
        .is_some_and(|row| row.block.kind.is_table());
    let tool = |id: &'static str, glyph: &'static str, label: &'static str, press: Press| {
        design::icon_button(
            id,
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            move |event, window, app| press(event, window, app),
        )
    };
    let mark = |mark: Mark, cx: Cx| -> Press {
        Box::new(
            cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                view.mark_selection(mark.clone(), window, cx)
            }),
        )
    };
    let turn = |kind: Kind, cx: Cx| -> Press {
        Box::new(cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
            if let Some(row) = view.open_page.focus.row() {
                view.turn(row, kind.clone(), cx);
            }
        }))
    };
    let add: Press = Box::new(
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.add_block(window, cx)),
    );
    let comment: Press =
        Box::new(cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.start_comment(cx)));
    div()
        .id("pages-keyboard-bar")
        .overflow_x_scroll()
        .flex_none()
        .h(k.ladder.control)
        .flex()
        .items_center()
        .justify_between()
        .px(space::SM)
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(tool("pages-bar-add", "plus", words::ADD_BLOCK, add))
        .child(
            tool(
                "pages-bar-bold",
                "bold",
                words::BOLD,
                mark(Mark::Strong, cx),
            )
            .enabled(marks),
        )
        .child(
            tool(
                "pages-bar-italic",
                "italic",
                words::ITALIC,
                mark(Mark::Emphasis, cx),
            )
            .enabled(marks),
        )
        .child(tool("pages-bar-code", "code", words::CODE, mark(Mark::Code, cx)).enabled(marks))
        .child(
            tool(
                "pages-bar-link",
                "link",
                words::LINK,
                mark(Mark::Link(String::new()), cx),
            )
            .enabled(to_link.is_some()),
        )
        .child(
            tool(
                "pages-bar-list",
                "list",
                words::LIST,
                turn(Kind::Bullet { indent: 0 }, cx),
            )
            .enabled(!is_a_table),
        )
        .child(
            tool(
                "pages-bar-todo",
                "square-check",
                words::TODO,
                turn(Kind::Todo { indent: 0 }, cx),
            )
            .enabled(!is_a_table),
        )
        .child(tool(
            "pages-bar-comment",
            "message-square-plus",
            words::COMMENT,
            comment,
        ))
        .into_any_element()
}
