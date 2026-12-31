//! What picks and sorts the accounts, and the menus: a tab for each standing there is one of, with how
//! many, and beside them the order and who added them, each a button that says what is on. A menu opens
//! under its button for a pointer and as a sheet under a finger.
use view::design::{Ladder, space, width};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::sifted::Sort;
use crate::words::{self, Stand};
use crate::{MENU, Menu, MenuOf, Models};

pub(super) fn controls(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let tabs = tabs(view, cx, theme, ladder);
    let choices = choices(view, cx, theme, ladder);
    if tabs.is_none() && choices.is_empty() {
        return None;
    }
    let bar = div().flex_none().flex();
    let choices = div().flex().flex_wrap().items_center().children(choices);
    let bar = match ladder.touch {
        true => bar
            .flex_col()
            .children(tabs)
            .child(choices.px(space::XXS).pt(space::XS)),
        false => {
            let bar = bar.when(tabs.is_some(), |bar| {
                bar.border_b_1().border_color(theme.border)
            });
            let tabs = tabs.map(|tabs| {
                tabs.px_0()
                    .border_b_0()
                    .flex_1()
                    .flex_basis(design::rem(width::SIDE))
                    .min_w_0()
            });
            bar.flex_wrap().children(tabs).child(choices)
        }
    };
    Some(bar.into_any_element())
}

fn tabs(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<view::Stateful<Div>> {
    let shown = view.sifted.stand;
    let standings = view.standings();
    let stand_apart = standings.len() > 2 || shown.is_some();
    if !stand_apart {
        return None;
    }
    let at = standings.iter().position(|(stand, _)| *stand == shown);
    let picks: Vec<Option<Stand>> = standings.iter().map(|(stand, _)| *stand).collect();
    let moved = cx.processor(move |view: &mut Models, index: usize, _, cx| {
        if let Some(stand) = picks.get(index) {
            view.show_standing(*stand, cx);
        }
    });
    let bar = design::composite("accounts-tabs", Role::TabList, say!(standing))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at.unwrap_or_default(), standings.len())
        .on_move(moved);
    let items = bar.items();
    let mut bar = design::strip(bar.build(), ladder, theme);
    for (index, (stand, count)) in standings.into_iter().enumerate() {
        let (slug, word) = match stand {
            Some(stand) => (stand.slug(), stand.word()),
            None => ("all", say!(all)),
        };
        let id = SharedString::from(format!("accounts-tab-{slug}"));
        let count = div()
            .text_type(ladder.secondary)
            .font_weight(FontWeight::NORMAL)
            .text_color(theme.muted)
            .child(design::grouped(count as u64));
        let tab = design::tab(id, word, stand == shown, ladder, theme, items.click(index));
        let tab = tab.flex_none().gap(space::XS).child(count);
        bar = bar.child(items.placed(index, tab, Role::Tab));
    }
    Some(bar)
}

/// The order, once there are two accounts to put in one, and who added them, once two did. One that is
/// picked stays, so nobody takes the accounts it hides for gone.
fn choices(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let sifted = &view.sifted;
    let mut each = view
        .served
        .accounts()
        .chunk_by(crate::sifted::same_provider);
    let is_sorted = sifted.sort != Sort::default() || each.any(|same| same.len() > 1);
    let is_shared = sifted.adder.is_some() || view.adders().len() > 1;
    let choices = [
        (is_sorted, MenuOf::Sort, sifted.sort.word().to_owned()),
        (is_shared, MenuOf::Adder, view.added_by(sifted.adder)),
    ];
    let offered = choices.into_iter().filter(|(is_offered, ..)| *is_offered);
    offered
        .map(|(_, of, picked)| {
            let is_open = view.menu.as_ref().is_some_and(|menu| menu.of == of);
            let opened = of.clone();
            let open = cx.listener(move |view: &mut Models, _: &ClickEvent, _, cx| {
                view.open_menu(opened.clone(), cx);
            });
            let named = format!("{}: {picked}", of.label());
            let button = design::button(of.opener(), picked, ladder, theme, open)
                .named(named)
                .kind(design::Kind::Quiet)
                .small()
                .drops(is_open);
            opens(view, &of, button, cx, ladder).into_any_element()
        })
        .collect()
}

/// `button`, and over it, as its menu opens for a pointer, what says where that goes.
pub(super) fn opens(
    view: &Models,
    of: &MenuOf,
    button: impl IntoElement,
    cx: &mut Context<Models>,
    ladder: &Ladder,
) -> Div {
    let unplaced = |menu: &Menu| menu.of == *of && menu.at.is_none();
    let waits = view.menu.as_ref().is_some_and(unplaced) && !ladder.touch;
    let placed = cx.listener(|view: &mut Models, bounds: &Bounds<Pixels>, window, cx| {
        view.place_menu(*bounds, window, cx);
    });
    let anchor = sensor("account-menu-anchor", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(placed);
    let trigger = div().relative().child(button);
    trigger.children(waits.then_some(anchor))
}

fn popup(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Menu> {
    let menu = view.menu.as_ref()?;
    let at = menu.at?;
    let items = view.items(&menu.of);
    if items.is_empty() {
        return None;
    }
    let moved = cx.processor(|view: &mut Models, index: usize, _, cx| view.move_in_menu(index, cx));
    let popup = design::menu(MENU, menu.of.label(), at, theme)
        .active(menu.active)
        .on_move(moved);
    let popup = items.into_iter().fold(popup, |popup, item| {
        let act = item.act;
        let run = cx.listener(move |view: &mut Models, _: &ClickEvent, window, cx| {
            view.run(act.clone(), window, cx);
        });
        let id = format!("{MENU}/{}", item.slug);
        let row = design::menu_item(id, item.word, ladder, theme, run)
            .when(item.is_danger, |row| row.danger())
            .when_some(item.picked, |row, on| row.picked(on));
        popup.item(row)
    });
    Some(popup)
}

pub(super) fn over(
    view: &Models,
    screen: AnyElement,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = popup(view, cx, theme, ladder);
    let close = cx.listener(|view: &mut Models, _: &(), window, cx| view.close_menu(window, cx));
    let label = view.menu.as_ref().map(|menu| menu.of.label());
    let label = label.unwrap_or(say!(account_actions));
    modal_overlay("account-menu-overlay", label, screen, menu)
        .on_dismiss(close)
        .into_any_element()
}

pub(super) fn menu_sheet(
    view: &Models,
    cx: &mut Context<Models>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = view.menu.as_ref()?;
    let title = match &menu.of {
        MenuOf::Row(account) => words::title(view.told(account)?),
        MenuOf::Sort | MenuOf::Adder => menu.of.label().to_owned(),
    };
    let head = design::sheet_title("account-sheet-head", title, ladder, theme);
    let rows = div().id("account-sheet-rows").flex().flex_col();
    let mut rows = match &menu.of {
        MenuOf::Row(_) => rows,
        MenuOf::Sort | MenuOf::Adder => rows.role(Role::RadioGroup).aria_label(menu.of.label()),
    };
    for item in view.items(&menu.of) {
        let act = item.act;
        let run = cx.listener(move |view: &mut Models, _: &ClickEvent, window, cx| {
            view.run(act.clone(), window, cx);
        });
        let id = SharedString::from(format!("account-sheet-{}", item.slug));
        let row = design::sheet_row(id, item.word, ladder, theme, run)
            .when(item.is_danger, |row| row.danger())
            .when_some(item.picked, |row, on| row.picked(on));
        rows = rows.child(row);
    }
    let dismiss = cx.listener(|view: &mut Models, _: &(), _, cx| view.dismiss(cx));
    let id = "account-sheet";
    let label = menu.of.label();
    let sheet = match &menu.of {
        MenuOf::Sort | MenuOf::Row(_) => design::sheet(id, label, ladder, theme),
        MenuOf::Adder => design::changing_sheet(id, label, ladder, theme),
    };
    let body = div().flex().flex_col().pb(space::BLOCK);
    let body = body.child(head).child(rows);
    Some(sheet.on_dismiss(dismiss).child(body).into_any_element())
}
