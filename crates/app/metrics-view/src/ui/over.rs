//! What stands over the page: a menu beside the button that opened it, the same as a sheet under a finger or
//! by the keyboard, and the two forms, what a dashboard is called and whether one is to end.
use metrics_contract::{Dashboard, Op};
use view::design::{self, Kind};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, modal_overlay};

use super::Look;
use super::parts::Press;
use crate::dashboards::{
    MENU, Over, Presentation, Raised, TITLE, moves_earlier, moves_later, opens, stands_on,
};
use crate::{Metrics, words};

struct Item {
    name: String,
    said: String,
    glyph: &'static str,
    is_picked: bool,
    is_danger: bool,
    does: Press,
}

fn item(
    name: impl Into<String>,
    said: impl Into<String>,
    glyph: &'static str,
    cx: &mut Context<Metrics>,
    does: impl Fn(&mut Metrics, &mut Window, &mut Context<Metrics>) + 'static,
) -> Item {
    Item {
        name: name.into(),
        said: said.into(),
        glyph,
        is_picked: false,
        is_danger: false,
        does: Box::new(
            cx.listener(move |view: &mut Metrics, _: &ClickEvent, window, cx| {
                does(view, window, cx);
            }),
        ),
    }
}

fn sending(
    name: &'static str,
    said: &'static str,
    glyph: &'static str,
    op: Op,
    cx: &mut Context<Metrics>,
) -> Item {
    item(name, said, glyph, cx, move |view, window, cx| {
        view.lowers(window, cx);
        view.sends(op.clone(), |_, _, _| {}, cx);
    })
}

fn of_a_chart(
    view: &Metrics,
    dashboard: &Dashboard,
    number: u32,
    cx: &mut Context<Metrics>,
) -> Vec<Item> {
    let Some(chart) = dashboard.charts.iter().find(|one| one.number == number) else {
        return Vec::new();
    };
    let route = opens(&chart.chart);
    let itself = item(
        "opens",
        say!(open_figure),
        "chart-line",
        cx,
        move |view, _, cx| view.go(route.clone(), cx),
    );
    let mut items = vec![itself];
    if !view.may_change() {
        return items;
    }
    let earlier = moves_earlier(dashboard, number);
    let earlier = earlier.map(|op| sending("earlier", say!(move_earlier), "arrow-up", op, cx));
    let later = moves_later(dashboard, number);
    let later = later.map(|op| sending("later", say!(move_later), "arrow-down", op, cx));
    let take = Op::TakeChart {
        dashboard: dashboard.dashboard,
        number,
    };
    let takes = sending("takes", say!(take_off_dashboard), "x", take, cx);
    items.extend(earlier.into_iter().chain(later));
    items.push(takes);
    items
}

fn makes_another(name: &'static str, over: Over, cx: &mut Context<Metrics>) -> Item {
    item(
        name,
        say!(new_dashboard),
        "plus",
        cx,
        move |view, window, cx| {
            view.asks(over.clone(), window, cx);
        },
    )
}

fn of_the_dashboard(
    view: &Metrics,
    dashboard: &Dashboard,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Vec<Item> {
    let on = dashboard.dashboard;
    let another = Over::Names {
        dashboard: None,
        charts: Vec::new(),
    };
    let another = look.alone.then(|| makes_another("another", another, cx));
    let renames = item(
        "renames",
        say!(rename),
        "pencil",
        cx,
        move |view, window, cx| {
            let over = Over::Names {
                dashboard: Some(on),
                charts: Vec::new(),
            };
            view.asks(over, window, cx);
        },
    );
    let ends = view.may_end(dashboard).then(|| Item {
        is_danger: true,
        ..item(
            "ends",
            say!(end_dashboard),
            "trash",
            cx,
            move |view, window, cx| {
                view.asks(Over::Ends(on), window, cx);
            },
        )
    });
    another.into_iter().chain([renames]).chain(ends).collect()
}

fn items(view: &Metrics, over: &Over, look: Look, cx: &mut Context<Metrics>) -> Vec<Item> {
    match over {
        Over::Chart(number) => {
            let open = view.dashboard();
            open.map_or_else(Vec::new, |open| of_a_chart(view, open, *number, cx))
        }
        Over::Dashboard => {
            let open = view.dashboard();
            open.map_or_else(Vec::new, |open| of_the_dashboard(view, open, look, cx))
        }
        Over::PutsOn(chart) => {
            let mut items = Vec::new();
            for one in view.dashboards() {
                let (on, puts) = (one.dashboard, chart.clone());
                let name = format!("on-{on}");
                let puts = item(name, words::dashboard(one), "layout-dashboard", cx, {
                    move |view, window, cx| view.puts(on, puts.clone(), window, cx)
                });
                items.push(Item {
                    is_picked: stands_on(one, chart),
                    ..puts
                });
            }
            let another = Over::Names {
                dashboard: None,
                charts: vec![chart.clone()],
            };
            items.push(makes_another("another", another, cx));
            items
        }
        Over::Names { .. } | Over::Ends(_) => Vec::new(),
    }
}

pub(super) fn opener(
    view: &Metrics,
    id: impl Into<String>,
    over: Over,
    cx: &mut Context<Metrics>,
    draw: impl FnOnce(SharedString, bool, Press) -> AnyElement,
) -> AnyElement {
    let raised = view.raised.as_ref().filter(|raised| raised.over == over);
    let from = id.into();
    let id = SharedString::from(from.clone());
    let opens = cx.listener(move |view: &mut Metrics, press: &ClickEvent, window, cx| {
        view.raises(over.clone(), &from, press, window, cx);
    });
    let button = draw(id, raised.is_some(), Box::new(opens));
    let waits = raised.is_some_and(|raised| matches!(raised.at, Presentation::Waiting));
    div()
        .relative()
        .child(button)
        .when(waits, |slot| {
            let placed = cx.listener(|view: &mut Metrics, bounds: &Bounds<Pixels>, window, cx| {
                view.place_menu(*bounds, window, cx);
            });
            slot.child(design::lies("metrics-menu-anchor").on_bounds(placed))
        })
        .into_any_element()
}

fn menu(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Option<design::Menu> {
    let Raised {
        over,
        at: Presentation::Beside(button),
        active,
        ..
    } = view.raised.as_ref()?
    else {
        return None;
    };
    let moved = cx.processor(|view: &mut Metrics, to: usize, _, cx| view.moves_in_menu(to, cx));
    let menu = design::menu(MENU, say!(actions), *button, look.theme);
    let menu = menu.active(*active).on_move(moved);
    let items = items(view, over, look, cx).into_iter();
    let items = items.map(|item| {
        let id = format!("{MENU}/{}", item.name);
        let drawn = design::menu_item(id, item.said, look.ladder, look.theme, item.does);
        let drawn = drawn.icon(item.glyph);
        let drawn = drawn.when(item.is_picked, |drawn| drawn.picked(true));
        drawn.when(item.is_danger, |drawn| drawn.danger())
    });
    Some(items.fold(menu, design::Menu::item))
}

pub(super) fn under_a_menu(
    view: &Metrics,
    page: AnyElement,
    look: Look,
    cx: &mut Context<Metrics>,
) -> AnyElement {
    let lowers = cx.listener(|view: &mut Metrics, _: &(), window, cx| view.lowers(window, cx));
    modal_overlay(
        "metrics-menu-over",
        say!(actions),
        page,
        menu(view, look, cx),
    )
    .on_dismiss(lowers)
    .into_any_element()
}

pub(super) fn sheet(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Option<AnyElement> {
    let Raised {
        over,
        at: Presentation::Sheet,
        ..
    } = view.raised.as_ref()?
    else {
        return None;
    };
    let (said, holds) = match over {
        Over::Names { dashboard, .. } => {
            let title = match dashboard {
                Some(_) => say!(rename_dashboard),
                None => say!(new_dashboard),
            };
            (title, naming(view, title, look, cx))
        }
        Over::Ends(dashboard) => (say!(end_dashboard), ending(view, *dashboard, look, cx)),
        Over::Chart(_) | Over::Dashboard | Over::PutsOn(_) => {
            let rows = items(view, over, look, cx).into_iter();
            let rows = rows.map(|item| {
                let id = format!("{MENU}/{}", item.name);
                let row = design::sheet_row(id, item.said, look.ladder, look.theme, item.does);
                let row = row.icon(item.glyph);
                let row = row.when(item.is_picked, |row| row.picked(true));
                row.when(item.is_danger, |row| row.danger())
            });
            let rows = div()
                .flex()
                .flex_col()
                .pb(design::space::BLOCK)
                .children(rows);
            (say!(actions), rows)
        }
    };
    let lowers = cx.listener(|view: &mut Metrics, _: &(), window, cx| view.lowers(window, cx));
    let sheet = design::sheet("metrics-sheet", said, look.ladder, look.theme);
    let sheet = sheet.on_dismiss(lowers).child(holds);
    Some(sheet.into_any_element())
}

fn form(view: &Metrics, title: &str, asks: AnyElement, verbs: Div, look: Look) -> Div {
    let refused = view.refused.clone();
    let refused = refused.map(|why| div().text_color(look.theme.danger).child(why));
    let head = design::sheet_title(
        "metrics-form-head",
        title.to_owned(),
        look.ladder,
        look.theme,
    );
    let body = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(asks)
        .children(refused)
        .child(verbs);
    div().flex().flex_col().child(head).child(body)
}

fn naming(view: &Metrics, title: &str, look: Look, cx: &mut Context<Metrics>) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let changed = cx.listener(|_: &mut Metrics, _: &TextChange, _, cx| cx.notify());
    let entered = cx.listener(|view: &mut Metrics, _: &(), _, cx| view.names_it(cx));
    let input = Input::new(TITLE, &view.typed, say!(what_it_is_called))
        .placeholder(say!(what_it_is_called))
        .on_change(changed)
        .on_submit(entered);
    let field = design::field(input, ladder, theme).into_any_element();
    let cancels = cx.listener(|view: &mut Metrics, _: &ClickEvent, window, cx| {
        view.lowers(window, cx);
    });
    let names = cx.listener(|view: &mut Metrics, _: &ClickEvent, _, cx| view.names_it(cx));
    let cancel = design::button("metrics-form-cancel", say!(cancel), ladder, theme, cancels);
    let save = design::button("metrics-form-save", say!(save), ladder, theme, names)
        .kind(Kind::Primary)
        .enabled(!view.typed.text().trim().is_empty())
        .busy(view.is_sending);
    let verbs = design::form_verbs(cancel.kind(Kind::Quiet), save);
    form(view, title, field, verbs, look)
}

fn ending(view: &Metrics, dashboard: u32, look: Look, cx: &mut Context<Metrics>) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let mut dashboards = view.dashboards().iter();
    let named = dashboards.find(|one| one.dashboard == dashboard);
    let named = named.map(words::dashboard).unwrap_or_default();
    let said = say!(it_goes_with_its_charts, dashboard = named);
    let cancels = cx.listener(|view: &mut Metrics, _: &ClickEvent, window, cx| {
        view.lowers(window, cx);
    });
    let ends = cx.listener(move |view: &mut Metrics, _: &ClickEvent, _, cx| {
        view.ends(dashboard, cx);
    });
    let cancel = design::button("metrics-form-cancel", say!(cancel), ladder, theme, cancels);
    let end = design::button("metrics-form-end", say!(end_dashboard), ladder, theme, ends)
        .kind(Kind::Danger)
        .busy(view.is_sending);
    let verbs = design::form_verbs(cancel.kind(Kind::Quiet), end);
    let said = div().child(said).into_any_element();
    form(view, say!(end_dashboard), said, verbs, look)
}
