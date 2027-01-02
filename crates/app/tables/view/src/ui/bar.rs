//! What is asked of the rows. On the line of the tabs stand the ways to ask, which never say what is
//! asked, so that nothing there moves from one view to the next. What is asked stands on a line of its own
//! once something is, each to be changed or let go, with the ways to keep it for everyone.
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::wire::TextChange;
use view::wire::keyboard::{Key, Named};
use view::{Div, Rems, Sensor};

use super::Look;
use super::over::dropping;
use crate::asks::Drawing;
use crate::form::{self, Form, Naming};
use crate::offers::{Menu, Opener};
use crate::sends::RowButton;
use crate::{Tables, words};

const SEARCH_W: Rems = design::rem(200.);
/// Under this the line has no room for the tabs beside each way to ask, and one button opens them.
const NARROW: Rems = design::rem(700.);

type Pressed = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One thing that is asked: a press changes it, and the cross lets it go.
struct Asked {
    id: String,
    label: String,
    changes: Pressed,
    drops: Option<Pressed>,
    /// Whether the menu it opens stands open at it, where it opens one.
    is_open: Option<bool>,
    /// Says where it lies while the menu it opens waits to hear it.
    tells: Option<Sensor>,
}

impl Tables {
    fn opens_the_menu(&self, menu: Menu, opener: Opener, cx: &Context<Self>) -> Pressed {
        Box::new(
            cx.listener(move |view: &mut Self, click: &ClickEvent, window, cx| {
                view.opens_menu_by((menu, opener), click, window, cx);
            }),
        )
    }

    /// Whether the search has its field open.
    pub(super) fn is_searched(&self) -> bool {
        self.open.is_searching | !self.open.asks.search.is_blank()
    }

    fn opens_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaves_cell(cx);
        self.open.is_searching = true;
        window.focus("table-search");
        cx.notify();
    }

    fn closes_search(&mut self, cx: &mut Context<Self>) {
        self.open.is_searching = false;
        self.open.asks.search = TextField::default();
        self.asks_otherwise(cx);
    }

    /// Whether the line of the tabs has no room for each way to ask.
    fn is_narrow(&self, cx: &Context<Self>) -> bool {
        let narrow = NARROW.to_pixels(cx.rem_size());
        let side = self.open.side.is_some();
        let pane = super::side_pane();
        cx.measure(move |size| {
            let width = size.width;
            let beside = match side & pane.docks(width) {
                true => px(pane.width(width)),
                false => px(0.),
            };
            width - beside < narrow
        })
    }
}

fn filters(view: &Tables, cx: &Context<Tables>) -> Vec<Asked> {
    let filters = view.open.asks.now.filters().iter().enumerate();
    let asked = filters.map(|(at, filter)| {
        let of = filter.clone();
        let changes = cx.listener(move |view: &mut Tables, _: &ClickEvent, window, cx| {
            let number = crate::asks::number_of(&of.column);
            let column = number.and_then(|number| view.open.column(number));
            let form = column.map(|column| Form::filter(column, Some((at, &of))));
            if let Some(form) = form {
                view.opens_form(form, window, cx);
            }
        });
        let drops = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.open.asks.now.drop_filter(at);
            view.asks_otherwise(cx);
        });
        Asked {
            id: format!("table-filter-{at}"),
            label: form::said(view, filter),
            changes: Box::new(changes),
            drops: Some(Box::new(drops)),
            is_open: None,
            tells: None,
        }
    });
    asked.collect()
}

/// What is asked by a menu, which a press on it opens again right there.
fn by_a_menu(
    view: &Tables,
    (id, label): (&str, String),
    menu: Menu,
    drops: Option<Pressed>,
    cx: &Context<Tables>,
) -> Asked {
    Asked {
        id: id.to_owned(),
        label,
        changes: view.opens_the_menu(menu, Opener::Chip, cx),
        drops,
        is_open: Some(view.has_open_by(menu, Opener::Chip)),
        tells: view.tells_where(menu, Opener::Chip, cx),
    }
}

/// What the rows are put together by, unless the way they are drawn is what does it.
fn grouped(view: &Tables, cx: &Context<Tables>) -> Option<Asked> {
    let label = grouped_by(view)?;
    let is_a_list = view.open.asks.now.drawn == Drawing::Rows;
    let drops = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.open.asks.now.group_by(None);
        view.asks_otherwise(cx);
    });
    is_a_list.then(|| {
        let said = ("table-grouped", say!(grouped_by, name = label));
        by_a_menu(view, said, Menu::GroupBy, Some(Box::new(drops)), cx)
    })
}

/// The column rows are put together by, with the span of a date.
pub(super) fn grouped_by(view: &Tables) -> Option<String> {
    let (column, every) = view.open.asks.now.grouped_by()?;
    let name = view.open.column(column)?.name.clone();
    Some(match every {
        Some(every) => say!(name_and_span, name, span = words::every(every).to_owned()),
        None => name,
    })
}

pub(super) fn sorted_by(view: &Tables) -> Option<String> {
    let first = view.open.asks.now.sorts().first()?;
    let column = view.open.column(crate::asks::number_of(&first.column)?)?;
    Some(words::sorted(column, first.down.unwrap_or_default()))
}

fn sorted(view: &Tables, cx: &Context<Tables>) -> Option<Asked> {
    let drops = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.open.asks.now.sort_by(None);
        view.asks_otherwise(cx);
    });
    sorted_by(view).map(|label| {
        let said = ("table-sorted", label);
        by_a_menu(view, said, Menu::SortBy, Some(Box::new(drops)), cx)
    })
}

fn hidden(view: &Tables, cx: &Context<Tables>) -> Option<Asked> {
    let hidden = view.open.hidden().len();
    (hidden > 0).then(|| {
        let label = say!(columns_hidden, columns = hidden as u64);
        by_a_menu(view, ("table-hidden", label), Menu::Hidden, None, cx)
    })
}

fn chip(asked: Asked, look: Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let theme = *theme;
    let Asked {
        id,
        label,
        changes,
        drops,
        is_open,
        tells,
    } = asked;
    let cross = drops.map(|drops| {
        let glyph = design::icon("x", ladder.icon_row).text_color(theme.muted);
        let name = say!(take_off_this, what = label.clone());
        let id = SharedString::from(format!("{id}-off"));
        design::icon_button(id, glyph, name, ladder, &theme, drops)
    });
    let press = div()
        .id(SharedString::from(id))
        .role(Role::Button)
        .aria_label(label.clone())
        .focusable()
        .flex()
        .items_center()
        .h_full()
        .pl(space::SM)
        .when(cross.is_none(), |chip| chip.pr(space::SM))
        .when_some(is_open, |chip, is_open| {
            chip.aria_has_popup(view::accesskit::HasPopup::Menu)
                .aria_expanded(is_open)
        })
        .on_click(changes)
        .child(div().min_w_0().truncate().child(label));
    div()
        .relative()
        .flex()
        .max_w_full()
        .min_w_0()
        .items_center()
        .h(ladder.hit)
        .rounded(design::rem(6.))
        .bg(match is_open {
            Some(true) => theme.hover,
            _ => theme.surface_raised,
        })
        .text_type(ladder.secondary)
        .child(design::pressed(press, ladder).min_w_0())
        .children(cross)
        .children(tells)
}

/// A way to ask on the line of the tabs, with the menu it drops under it.
fn tool(
    view: &Tables,
    (id, icon, label): (&'static str, &'static str, SharedString),
    menu: Menu,
    look: Look,
    cx: &Context<Tables>,
) -> Div {
    let Look { ladder, theme, .. } = look;
    let (hover, ink) = (theme.hover, theme.foreground);
    let is_open = view.has_open(menu);
    let button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.clone())
        .aria_has_popup(view::accesskit::HasPopup::Menu)
        .aria_expanded(is_open)
        .focusable()
        .h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::XS)
        .rounded(design::rem(6.))
        .text_type(ladder.label)
        .text_color(theme.muted)
        .when(is_open, |button| button.bg(hover).text_color(ink))
        .hover(move |style| style.bg(hover).text_color(ink))
        .on_click(view.opens_the_menu(menu, Opener::Button, cx))
        .child(design::icon(icon, ladder.icon_row))
        .child(div().max_w(design::rem(240.)).truncate().child(label));
    dropping(view, menu, button, cx)
}

/// What the way to group says. A board cannot let go of what it goes by and has no chip for it, so the
/// way to another one names it.
fn group_says(view: &Tables) -> SharedString {
    let is_a_board = view.open.asks.now.drawn == Drawing::Board;
    match is_a_board.then(|| grouped_by(view)).flatten() {
        Some(name) => say!(grouped_by, name).into(),
        None => say!(group).into(),
    }
}

/// The ways to ask, the search, and the way to one more row.
pub(super) fn tools(view: &Tables, look: Look, cx: &Context<Tables>) -> Div {
    let Look { ladder, theme, .. } = look;
    let is_a_calendar = matches!(view.open.asks.now.drawn, Drawing::Calendar(_));
    let ways = match view.is_narrow(cx) {
        true => vec![asks_button(view, look, cx).into_any_element()],
        false => {
            let group = ("table-group", "layers", group_says(view));
            let filter = (
                "table-add-filter",
                "list-filter",
                SharedString::from(say!(filter)),
            );
            let sort = (
                "table-sort",
                "arrow-down-up",
                SharedString::from(say!(sort)),
            );
            let group = (!is_a_calendar).then_some((group, Menu::GroupBy));
            let ways = [(filter, Menu::FilterBy), (sort, Menu::SortBy)];
            let ways = group.into_iter().chain(ways);
            let ways = ways.map(|(way, menu)| tool(view, way, menu, look, cx).into_any_element());
            ways.collect()
        }
    };
    let search = match view.is_searched() {
        true => search(view, look, cx).w(SEARCH_W).into_any_element(),
        false => search_button(look, cx).into_any_element(),
    };
    let adds = view.may_write().then(|| {
        let adds = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
            view.begins_a_row_here(window, cx);
        });
        design::button("table-add-row", say!(new_row), ladder, theme, adds)
            .kind(design::Kind::Primary)
            .enabled(!view.sends.is_out())
            .busy(view.adding_from(RowButton::New))
            .small()
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::XXS)
        .children(ways)
        .child(search)
        .child(div().flex_none().pl(space::XXS).children(adds))
}

/// The one button that opens everything there is to ask of the rows.
pub(super) fn asks_button(
    view: &Tables,
    look: Look,
    cx: &Context<Tables>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let asks = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.opens_asks(cx));
    let glyph = design::icon("list-filter", ladder.icon);
    let has_asked = !view.open.asks.now.filters().is_empty();
    let name = say!(show_rows_where);
    design::icon_button("table-asks", glyph, name, ladder, theme, asks)
        .toggled(has_asked)
        .when(has_asked, |button| {
            button.bg(theme.accent_soft).text_color(theme.highlight)
        })
}

pub(super) fn search_button(look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let opens = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
        view.opens_search(window, cx);
    });
    let glyph = design::icon("search", ladder.icon);
    let name = say!(search_rows);
    design::icon_button("table-search-open", glyph, name, ladder, theme, opens)
}

/// The field to search in, with the way to put it away and all rows back.
pub(super) fn search(view: &Tables, look: Look, cx: &Context<Tables>) -> Div {
    let Look { ladder, theme, .. } = look;
    let searched = cx.listener(|view: &mut Tables, _: &TextChange, _, cx| {
        view.open.is_searching = true;
        view.asks_otherwise(cx);
    });
    let escape = view::wire::KeyClaim {
        key: Key::Named(Named::Escape),
        modifiers: Default::default(),
        command: false,
    };
    let left = cx.listener(|view: &mut Tables, _: &KeyDownEvent, _, cx| view.closes_search(cx));
    let field = Input::new("table-search", &view.open.asks.search, say!(search_rows))
        .placeholder(say!(search_rows))
        .autocorrect(false)
        .claims([escape])
        .on_key(left)
        .on_change(searched);
    let field = design::field(field, ladder, theme).small().lead("search");
    let clears = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.closes_search(cx));
    let cross = design::icon("x", ladder.icon);
    let name = say!(end_the_search);
    let clears = design::icon_button("table-search-close", cross, name, ladder, theme, clears);
    div()
        .flex()
        .items_center()
        .gap(space::XXS)
        .child(div().flex_1().min_w_0().child(field))
        .child(clears)
}

/// A button as large as a finger needs under one, and small beside the chips.
fn sized<F>(button: design::Button<F>, ladder: &Ladder) -> AnyElement
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    match ladder.touch {
        true => button.into_any_element(),
        false => button.small().into_any_element(),
    }
}

/// Whoever asks for something else than the view says keeps it to themselves until they save it.
pub(super) fn saves(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !view.open.asks.differs() {
        return Vec::new();
    }
    let undo = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
        view.open.asks.puts_back();
        view.asks_otherwise(cx);
    });
    let undo = design::button("table-put-back", say!(reset), ladder, theme, undo)
        .kind(design::Kind::Quiet);
    let mut buttons = vec![sized(undo, ladder)];
    if !view.may_write() {
        return buttons;
    }
    if let Some(open) = view.open.asks.view {
        let save = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            let name = view.name_of(Naming::View(open));
            view.saves_view(Some(open), name, cx);
        });
        let save = design::button("table-save-view", say!(save_view), ladder, theme, save)
            .enabled(!view.sends.is_out())
            .busy(view.saving_view(open));
        buttons.push(sized(save, ladder));
    }
    let new = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
        view.opens_form(Form::name(Naming::NewView, ""), window, cx);
    });
    let new = design::button("table-save-as", say!(save_as_view), ladder, theme, new);
    buttons.push(sized(new, ladder));
    buttons
}

/// The line of what is asked, where anything is.
pub(super) fn asked(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<Div> {
    let filters = filters(view, cx).into_iter();
    let orders = [grouped(view, cx), sorted(view, cx), hidden(view, cx)];
    let chips = filters.chain(orders.into_iter().flatten());
    let chips: Vec<Div> = chips.map(|asked| chip(asked, look)).collect();
    let saves = saves(view, look, cx);
    let is_plain = chips.is_empty() & saves.is_empty();
    let theme = look.theme;
    (!is_plain).then(|| {
        div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::XS)
            .min_h(design::rem(32.))
            .px(space::BLOCK)
            .py(space::XXS)
            .border_b_1()
            .border_color(theme.border)
            .children(chips)
            .children(saves)
    })
}

/// The filters as lines of a sheet, each pressed to change it and crossed to let it go.
pub(super) fn filter_lines(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let lines = filters(view, cx).into_iter().map(|asked| {
        let Asked {
            id,
            label,
            changes,
            drops,
            ..
        } = asked;
        let drops = drops.map(|drops| {
            let glyph = design::icon("x", ladder.icon_row).text_color(theme.muted);
            let name = say!(take_off_this, what = label.clone());
            let id = SharedString::from(format!("{id}-off"));
            design::icon_button(id, glyph, name, ladder, theme, drops)
        });
        let line = design::sheet_row(SharedString::from(id), label, ladder, theme, changes)
            .icon("list-filter")
            .into_element();
        div()
            .flex()
            .items_center()
            .pr(space::SM)
            .child(div().flex_1().min_w_0().child(line))
            .children(drops)
            .into_any_element()
    });
    lines.collect()
}
