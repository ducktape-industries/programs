//! The table that is open: its name and what is done with the whole of it, the saved views as tabs, what
//! is asked of the rows, the rows themselves, and what stands beside them.
use tables_contract::Drawn;
use view::design::Orientation;
use view::design::{self, space};
use view::prelude::*;

use super::{Look, bar, board, calendar, grid, page_alone, phone, screen, side, side_pane};
use crate::asks::Drawing;
use crate::held::{Shows, Side};
use crate::offers::Menu;
use crate::{Route, Tables};

pub(super) fn page(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let is_the_side = look.alone & view.open.side.is_some();
    if is_the_side {
        return side_alone(view, look, cx);
    }
    let body = match unread(view, look, cx) {
        Some(unread) => unread,
        None if look.alone & view.open.asks.now.lists_rows() => phone::rows(view, look, cx),
        None => rows(view, look, cx),
    };
    let line = view.call_line((look.ladder, look.theme), cx);
    if look.alone {
        let actions = actions(view, look, cx);
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .children(line)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element();
        let drops = view.open.table().map(|_| Menu::Table);
        return page_alone(view, (name(view), drops), actions, body, look, cx);
    }
    let page = div()
        .size_full()
        .flex()
        .flex_col()
        .child(head(view, look, cx))
        .children(line)
        .child(div().flex_1().min_h_0().child(body))
        .into_any_element();
    let is_nowhere = matches!(view.open.head.ready(), Some(None));
    let side = view.open.side.filter(|_| !is_nowhere);
    let Some(open) = side else {
        return page;
    };
    let beside = side::pane(view, open, look, cx);
    let docks = cx.measure(|size| side_pane().docks(size.width));
    if docks {
        let line = div()
            .flex()
            .flex_col()
            .h_full()
            .border_l_1()
            .border_color(look.theme.border)
            .child(beside);
        let rest = div().h_full().min_w_0().child(page);
        return div()
            .size_full()
            .flex()
            .child(side_pane().rest(rest))
            .child(side_pane().pane(line))
            .into_any_element();
    }
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.step_back(cx));
    let label = side::title(view, open);
    let pane = div().child(beside);
    design::over("tables-side-over", label, page, Some(pane), look.theme)
        .on_dismiss(closes)
        .into_any_element()
}

fn side_alone(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let Some(open) = view.open.side else {
        return div().into_any_element();
    };
    let body = match unread(view, look, cx) {
        Some(unread) => unread,
        None => side::pane(view, open, look, cx),
    };
    let title = (side::title(view, open), None);
    page_alone(view, title, Vec::new(), body, look, cx)
}

pub(super) fn name(view: &Tables) -> String {
    let name = view.open.table().map(|table| table.name.clone());
    name.unwrap_or_else(|| say!(table).to_owned())
}

/// What is drawn in place of a table that is not here: on its way, gone, or refused.
fn unread(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let refused = view.open.head.failed().or(view.open.refused.as_ref());
    if let Some(refused) = refused {
        let again = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            view.read_table_again(cx);
        });
        let why = design::sentence(refused);
        return Some(design::refused("table", why, ladder, theme, again).into_any_element());
    }
    match view.open.head.ready() {
        None => {
            let coming = design::coming("table-coming", say!(reading_the_table), ladder, theme);
            Some(coming.build().into_any_element())
        }
        Some(None) => {
            let none = design::empty_state(
                "table-none",
                "table",
                say!(no_such_table),
                say!(no_such_table_about),
                ladder,
                theme,
            );
            Some(none.into_any_element())
        }
        Some(Some(table)) => {
            let removed = table.removed?;
            let number = table.table;
            let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
                view.take_back(number, vec![removed], cx);
            });
            let none = design::empty_state(
                "table-removed",
                "table",
                say!(table_is_off, name = table.name.clone()),
                say!(table_is_off_about),
                ladder,
                theme,
            );
            let back = design::button("table-back", say!(take_it_back), ladder, theme, back);
            let back = view.may_write().then_some(back);
            Some(none.children(back).into_any_element())
        }
    }
}

fn head(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let back = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.go(Route::List, cx));
    let glyph = design::icon("chevron-left", ladder.icon);
    let back = design::icon_button("table-to-list", glyph, say!(tables), ladder, theme, back);
    let name = design::heading("table-name", name(view), 1, theme);
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XS)
        .h(ladder.header)
        .px(space::SM)
        .child(back)
        .child(design::beside(div().child(name)).flex_1())
        .children(actions(view, look, cx))
}

/// A call at the table and the comments on it, and on a computer everything else done with the whole of it.
fn actions(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if view.open.table().is_none() {
        return Vec::new();
    }
    let shown = view.open.side.filter(|side| side.row.is_none());
    let is_talk = shown.is_some_and(|side| side.shows == Shows::Talk);
    let talk = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
        let side = Side {
            row: None,
            shows: Shows::Talk,
        };
        view.shows((!is_talk).then_some(side), cx);
    });
    let glyph = design::icon("message-square", ladder.icon);
    let talk = design::icon_button("table-talk", glyph, say!(comments), ladder, theme, talk);
    let talk = talk.toggled(is_talk).into_any_element();
    let call = view.call_button((look.ladder, look.theme), cx);
    let mut actions: Vec<AnyElement> = call.into_iter().chain([talk]).collect();
    if look.alone {
        return actions;
    }
    let more = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
        view.opens_menu(Menu::Table, click, window, cx);
    });
    let glyph = design::icon("ellipsis", ladder.icon);
    let more = design::icon_button("table-more", glyph, say!(more), ladder, theme, more);
    let more = more.drops(view.has_open(Menu::Table));
    actions.push(more.into_any_element());
    actions
}

fn rows(view: &Tables, look: Look, cx: &mut Context<Tables>) -> AnyElement {
    let body = match view.open.asks.now.drawn {
        Drawing::Rows => grid::grid(view, look, cx),
        Drawing::Board => board::board(view, look, cx),
        Drawing::Calendar(by) => calendar::calendar(view, by, look, cx),
        Drawing::Screen(_) => screen::screen(view, look, cx),
    };
    let lists_rows = view.open.asks.now.lists_rows();
    let asks = lists_rows.then(|| bar::asked(view, look, cx));
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(tabs(view, look, cx))
        .children(asks)
        .child(body)
        .children(grid::under_way(view, look, cx))
        .into_any_element()
}

/// Every row, and each saved view. The tab that is open opens what is done with its view.
pub(super) fn tabs(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let Some(table) = view.open.table() else {
        return div().into_any_element();
    };
    let open = view.open.asks.view;
    let whole = (None, say!(all_rows).to_owned(), "table");
    let views = table.views.iter().map(|saved| {
        let icon = match saved.drawn.read() {
            Some(Drawn::Board) => "square-kanban",
            Some(Drawn::Calendar { .. }) => "calendar",
            Some(Drawn::Screen { .. }) => "layout-dashboard",
            Some(Drawn::Rows) | None => "table",
        };
        (Some(saved.view), saved.name.clone(), icon)
    });
    let tabs: Vec<(Option<u64>, String, &str)> = std::iter::once(whole).chain(views).collect();
    let at = tabs.iter().position(|(view, ..)| *view == open);
    let at = at.unwrap_or_default();
    let number = table.table;
    let routes: Vec<Route> = (tabs.iter())
        .map(|(view, ..)| view.map_or(Route::Table(number), |view| Route::View(number, view)))
        .collect();
    let pressed = routes.clone();
    let menu = view.menu_of_the_view();
    let bar = design::composite("table-views", Role::TabList, say!(views))
        .orientation(Orientation::Horizontal)
        .active(at, tabs.len())
        .on_press(cx.listener(
            move |view: &mut Tables, press: &design::Press, window, cx| {
                let menu = menu.filter(|_| press.index == at);
                match (menu, pressed.get(press.index)) {
                    (Some(menu), _) => view.opens_menu(menu, &press.click, window, cx),
                    (None, Some(route)) => view.go(*route, cx),
                    (None, None) => {}
                }
            },
        ))
        .on_move(cx.processor(move |view: &mut Tables, to: usize, _, cx| {
            if let Some(route) = routes.get(to) {
                view.go(*route, cx);
            }
        }));
    let items = bar.items();
    let is_counted = view.open.is_whole() & view.open.asks.now.lists_rows();
    let counted_in_the_foot = look.alone;
    let tabs = tabs
        .into_iter()
        .enumerate()
        .map(|(place, (saved, name, icon))| {
            let is_open = place == at;
            let count = match (saved, is_open & is_counted) {
                (None, _) => Some(table.rows),
                (Some(_), true) => Some(view.open.arranged.found as u64),
                (Some(_), false) => None,
            };
            let count = count.filter(|_| !counted_in_the_foot);
            let label = match count {
                Some(count) => format!("{name}  {}", design::grouped(count)),
                None => name,
            };
            let id = saved.map_or("table-view-all".to_owned(), |saved| {
                format!("table-view-{saved}")
            });
            let click = items.click(place);
            let drops = menu.filter(|_| is_open).map(|menu| view.has_open(menu));
            let mark = drops.map(|is_dropped| {
                let mark = design::drop_mark(is_dropped, ladder.icon_row);
                mark.text_color(theme.muted)
            });
            let icon = design::icon(icon, ladder.icon_row).text_color(theme.muted);
            let words = div()
                .flex()
                .items_center()
                .gap(space::XS)
                .child(icon)
                .child(label)
                .children(mark);
            let tab = design::tab(SharedString::from(id), "", is_open, ladder, theme, click)
                .child(words)
                .when_some(drops, |tab, is_dropped| {
                    tab.aria_has_popup(view::accesskit::HasPopup::Menu)
                        .aria_expanded(is_dropped)
                });
            items.placed(place, tab, Role::Tab)
        });
    let adds = view.may_write().then(|| {
        let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::NewView, click, window, cx);
        });
        let plus = design::icon("plus", ladder.icon);
        design::icon_button("table-add-view", plus, say!(new_view), ladder, theme, opens)
    });
    design::strip(bar.build(), ladder, theme)
        .items_center()
        .children(tabs)
        .children(adds)
        .into_any_element()
}
