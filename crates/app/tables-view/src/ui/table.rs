//! The table that is open: its name and what is done with the whole of it, the saved views as tabs, what
//! is asked of the rows, the rows themselves, and what stands beside them.
use view::design::Orientation;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems};

use super::over::dropping;
use super::{Look, bar, board, calendar, grid, page_alone, phone, screen, side, side_pane};
use crate::asks::Drawing;
use crate::held::{Shows, Side};
use crate::offers::{Menu, Opener};
use crate::tabs::Tab;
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
    let menu = open.row.filter(|_| view.may_write()).map(Menu::Row);
    let title = (side::title(view, open), menu);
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
                view.take_back(number, vec![removed], false, cx);
            });
            let none = design::empty_state(
                "table-removed",
                "table",
                say!(table_is_off, name = table.name.clone()),
                say!(table_is_off_about),
                ladder,
                theme,
            );
            let back = design::button("table-back", say!(bring_it_back), ladder, theme, back);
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
    let more = dropping(view, Menu::Table, more, cx);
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
    let tools = lists_rows.then(|| bar::tools(view, look, cx));
    let asked = lists_rows.then(|| bar::asked(view, look, cx)).flatten();
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(views(view, tools, look, cx))
        .children(asked)
        .child(body)
        .children(grid::under_way(view, look, cx))
        .into_any_element()
}

/// The room a button at the end of the tabs takes.
fn button_w(look: Look) -> Rems {
    match look.ladder.touch {
        true => design::rem(44.),
        false => design::rem(28.),
    }
}

/// What a tab says: its name, how its view is drawn where that is no list, and that it drops a menu.
fn tab_words(tab: &Tab, drops: Option<bool>, look: Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let mark = drops.map(|is_dropped| {
        let mark = design::drop_mark(is_dropped, ladder.icon_row);
        mark.text_color(theme.muted)
    });
    let icon = tab.icon.map(|icon| design::icon(icon, ladder.icon_row));
    div()
        .flex()
        .items_center()
        .gap(space::XS)
        .min_w_0()
        .children(icon)
        .child(div().min_w_0().truncate().child(tab.name.clone()))
        .children(mark)
}

/// Each tab nobody measured yet as wide as it comes out at its widest, drawn where nobody sees it.
fn measured(
    view: &Tables,
    all: &[(&Tab, &String)],
    drops: &dyn Fn(usize) -> Option<bool>,
    look: Look,
    cx: &Context<Tables>,
) -> Div {
    let ladder = look.ladder;
    let (inset, words) = match ladder.touch {
        true => (space::MD, ladder.body),
        false => (space::SM, ladder.label),
    };
    let tabs = all.iter().enumerate();
    let tabs = tabs.filter(|(_, (_, drawn))| !view.open.tabs.is_measured(drawn));
    let tabs = tabs.map(|(place, (tab, drawn))| {
        let drawn = (*drawn).clone();
        let heard = cx.listener(move |view: &mut Tables, lies: &Bounds<Pixels>, _, cx| {
            if view.open.tabs.is_as_wide(&drawn, lies.size.width) {
                cx.notify();
            }
        });
        let words = tab_words(tab, drops(place), look)
            .px(inset)
            .text_type(words)
            .font_weight(design::weight::MEDIUM);
        let id = SharedString::from(format!("{}-wide", tab.id));
        let told = sensor(id, words).on_bounds(heard);
        div().absolute().top_0().left_0().child(told)
    });
    div().absolute().top_0().left_0().opacity(0.).children(tabs)
}

/// Every row and each saved view as tabs, as many as there is room for, and what stands on their line
/// after them. The tab that is open drops what is done with its view.
pub(super) fn views(
    view: &Tables,
    after: Option<Div>,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let all = view.views();
    let route = view.table_route();
    let open = all.iter().position(|tab| tab.route == route);
    let open = open.unwrap_or_default();
    let menu = view.menu_of_the_view();
    let drops = |place: usize| {
        let menu = menu.filter(|_| place == open);
        menu.map(|menu| view.has_open(menu))
    };
    let button = button_w(look).to_pixels(cx.rem_size());
    let adds = match view.may_write() {
        true => button,
        false => px(0.),
    };
    let one = f32::from(cx.rem_size());
    let drawn = |(place, tab): (usize, &Tab)| {
        let has_a_menu = drops(place).is_some();
        format!(
            "{one} {} {has_a_menu} {:?} {}",
            ladder.touch, tab.icon, tab.name
        )
    };
    let drawn: Vec<String> = all.iter().enumerate().map(drawn).collect();
    let shown = view.open.tabs.shown(&drawn, open, adds, button);
    let of_each: Vec<(&Tab, &String)> = all.iter().zip(&drawn).collect();
    let are_left = shown.len() < all.len();
    let active = shown.iter().position(|place| *place == open);
    let active = active.unwrap_or_default();
    let routes: Vec<Route> = shown.iter().map(|place| all[*place].route).collect();
    let pressed = routes.clone();
    let bar = design::composite("table-views", Role::TabList, say!(views))
        .orientation(Orientation::Horizontal)
        .active(active, shown.len())
        .on_press(cx.listener(
            move |view: &mut Tables, press: &design::Press, window, cx| {
                let menu = menu.filter(|_| press.index == active);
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
    let tabs = shown.iter().enumerate().map(|(at, place)| {
        let tab = &all[*place];
        let is_open = *place == open;
        let drops = drops(*place);
        let id = SharedString::from(tab.id.clone());
        let where_it_lies = menu.filter(|_| is_open);
        let where_it_lies =
            where_it_lies.and_then(|menu| view.tells_where(menu, Opener::Button, cx));
        let drawn = design::tab(id, "", is_open, ladder, theme, items.click(at))
            .min_w_0()
            .when(!ladder.touch, |tab| tab.h_full())
            .child(tab_words(tab, drops, look))
            .children(where_it_lies)
            .when_some(drops, |tab, is_dropped| {
                tab.aria_has_popup(view::accesskit::HasPopup::Menu)
                    .aria_expanded(is_dropped)
            });
        items.placed(at, drawn, Role::Tab)
    });
    let tabs: Vec<_> = tabs.collect();
    let rest = are_left.then(|| {
        let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::Views, click, window, cx);
        });
        let dots = design::icon("ellipsis", ladder.icon);
        let every = say!(every_view, views = all.len() as u64);
        let rest = design::icon_button("table-every-view", dots, every, ladder, theme, opens);
        let rest = rest.drops(view.has_open(Menu::Views));
        dropping(view, Menu::Views, rest, cx)
    });
    let adds = view.may_write().then(|| {
        let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(Menu::NewView, click, window, cx);
        });
        let plus = design::icon("plus", ladder.icon);
        let adds =
            design::icon_button("table-add-view", plus, say!(new_view), ladder, theme, opens);
        let adds = adds.drops(view.has_open(Menu::NewView));
        dropping(view, Menu::NewView, adds, cx)
    });
    let room = cx.listener(|view: &mut Tables, lies: &Bounds<Pixels>, _, cx| {
        if view.open.tabs.has_room(lies.size.width) {
            cx.notify();
        }
    });
    let bar = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .flex()
        .items_center()
        .child(measured(view, &of_each, &drops, look, cx))
        .child(design::lies("table-views-room").on_bounds(room))
        .child(
            bar.build()
                .flex()
                .flex_initial()
                .min_w_0()
                .h_full()
                .children(tabs),
        )
        .children(rest)
        .children(adds);
    let high = match ladder.touch {
        true => ladder.strip,
        false => design::rem(36.),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .h(high)
        .px(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(bar)
        .children(after)
        .into_any_element()
}

/// What stands where rows would, once it is known that there are none: the way to the first one, or back
/// to those that the filters and the search leave out.
pub(super) fn nothing(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let table = view.open.table()?;
    let is_settled = view.open.is_whole() & view.open.arranged.refused.is_none();
    if !is_settled | (view.open.arranged.found > 0) {
        return None;
    }
    let state = |id: &'static str, title: &str, about: String| {
        design::empty_state(id, "table", title.to_owned(), about, ladder, theme)
    };
    if table.rows == 0 {
        let begins = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            view.adds_a_row_here(cx);
        });
        let begins = design::button(
            "table-first-row",
            say!(add_first_row),
            ladder,
            theme,
            begins,
        )
        .kind(design::Kind::Primary)
        .busy(view.sends.is_out());
        let begins = view.may_write().then_some(begins);
        let none = state(
            "table-no-rows",
            say!(no_rows),
            say!(no_rows_about).to_owned(),
        );
        return Some(none.children(begins).into_any_element());
    }
    let clears = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.open.is_searching = false;
        view.open.asks.lets_all_pass();
        view.asks_otherwise(cx);
    });
    let has_filters = !view.open.asks.now.filters().is_empty();
    let words = if has_filters {
        say!(clear_filters)
    } else {
        say!(end_the_search)
    };
    let clears = design::button("table-all-rows", words, ladder, theme, clears);
    let none = state(
        "table-no-match",
        say!(no_match),
        say!(no_match_about, rows = table.rows),
    );
    Some(none.child(clears).into_any_element())
}
