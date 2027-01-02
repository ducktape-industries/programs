//! What stands over the page: a menu where it was pressed for, a form, where a value is from, and on a
//! phone everything that is asked of the rows.
use tables_contract::day::DayOrder;
use tables_contract::{Kind, Made, Test};
use view::design::{self, space};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Pixels};

use super::cell::leads_to;
use super::{Look, bar, in_words, side};
use crate::asks::Drawing;
use crate::form::{self, ColumnForm, FIELD, FilterForm, Form, KINDS, KindIs, Naming};
use crate::held::Side;
use crate::offers::{Menu, Opener, Over, Stands};
use crate::{Tables, offered, words};

pub(super) fn over(
    view: &Tables,
    page: Div,
    floating: Option<Side>,
    look: Look,
    cx: &mut Context<Tables>,
) -> AnyElement {
    let mut sheet = sheet(view, look, cx);
    let label = floating
        .map(|open| side::title(view, open))
        .unwrap_or_default();
    let pane = floating.map(|open| {
        div()
            .child(side::pane(view, open, look, cx))
            .children(sheet.take())
    });
    let step = cx.listener(|view: &mut Tables, _: &(), _, cx| view.step_back(cx));
    let page = design::over(
        "tables-side-over",
        label,
        page.children(sheet),
        pane,
        look.theme,
    )
    .on_dismiss(step);
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.closes_over(cx));
    let menu = match &view.over {
        Some(Over::Menu {
            menu,
            stands: Stands::By(control),
            active,
            ..
        }) => Some((*menu, *control, *active)),
        _ => None,
    };
    let label = menu.map(|(menu, ..)| menu_name(view, menu));
    let label = label.unwrap_or_default();
    let menu = menu.map(|menu| menu_at(view, menu, label.clone(), look, cx));
    modal_overlay("tables-over", label, page, menu)
        .on_dismiss(closes)
        .into_any_element()
}

fn sheet(view: &Tables, look: Look, cx: &Context<Tables>) -> Option<AnyElement> {
    match view.over.as_ref()? {
        Over::Menu { menu, stands, .. } => {
            let is_a_sheet = *stands == Stands::AsASheet;
            is_a_sheet.then(|| menu_sheet(view, *menu, look, cx))
        }
        Over::Form { form, is_out } => {
            let label = form_name(view, form);
            Some(form_sheet(view, form, *is_out, label, look, cx))
        }
        Over::Source { row, column } => Some(source(view, (*row, *column), look, cx)),
        Over::Asks => Some(asks(view, look, cx)),
    }
}

/// A button around which the menu it drops stands.
pub(super) fn dropping(
    view: &Tables,
    menu: Menu,
    button: impl IntoElement,
    cx: &Context<Tables>,
) -> Div {
    div()
        .relative()
        .flex_none()
        .child(button)
        .children(view.tells_where(menu, Opener::Button, cx))
}

fn menu_name(view: &Tables, menu: Menu) -> String {
    let column = |number: u32| {
        let column = view.open.column(number);
        column.map(|column| column.name.clone()).unwrap_or_default()
    };
    match menu {
        Menu::Table => super::table::name(view),
        Menu::Files => say!(save_as_file).to_owned(),
        Menu::View(saved) => view.name_of(Naming::View(saved)),
        Menu::Hidden => say!(hidden_columns).to_owned(),
        Menu::Column(number) | Menu::Total(number) | Menu::Every(number) => column(number),
        Menu::FilterBy => say!(add_filter).to_owned(),
        Menu::SortBy => say!(sort).to_owned(),
        Menu::GroupBy => say!(group).to_owned(),
        Menu::ReadAs(_) => say!(read_as).to_owned(),
        Menu::Sheets => say!(sheets).to_owned(),
        Menu::MatchBy => say!(rows_are_matched_by).to_owned(),
        Menu::NewView => say!(new_view).to_owned(),
        Menu::Day(Some(day)) => crate::words::day(day),
        Menu::Day(None) => say!(no_date).to_owned(),
        Menu::Views => say!(views).to_owned(),
        Menu::Row(row) => super::row_name(view, row),
    }
}

fn menu_at(
    view: &Tables,
    (menu, control, active): (Menu, Bounds<Pixels>, usize),
    label: String,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let moved = cx.processor(|view: &mut Tables, to: usize, _, cx| {
        if let Some(Over::Menu { active, .. }) = &mut view.over {
            *active = to;
            cx.notify();
        }
    });
    let mut drawn = design::menu("tables-menu", label, control, theme)
        .active(active)
        .on_move(moved);
    for (place, offer) in view.offers(menu).into_iter().enumerate() {
        let does = offer.does;
        let click = cx.listener(move |view: &mut Tables, _: &ClickEvent, window, cx| {
            view.does(does.clone(), Stands::By(control), window, cx);
        });
        let id = SharedString::from(format!("tables-menu-{place}"));
        let item = design::menu_item(id, offer.words, ladder, theme, click).icon(offer.icon);
        let item = match offer.is_danger {
            true => item.danger(),
            false => item,
        };
        let item = match offer.is_picked {
            true => item.picked(true),
            false => item,
        };
        drawn = drawn.item(item);
    }
    drawn.into_any_element()
}

/// The lines of a menu as a sheet has them.
fn lines_of(view: &Tables, menu: Menu, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let rows = view.offers(menu).into_iter().enumerate();
    let rows = rows.map(|(place, offer)| {
        let does = offer.does;
        let click = cx.listener(move |view: &mut Tables, _: &ClickEvent, window, cx| {
            view.does(does.clone(), Stands::AsASheet, window, cx);
        });
        let id = SharedString::from(format!("tables-menu-{place}"));
        let icon = match offer.is_picked {
            true => "check".into(),
            false => offer.icon,
        };
        let row = design::sheet_row(id, offer.words, ladder, theme, click)
            .icon(icon)
            .when(offer.is_danger, |row| row.danger())
            .into_element();
        let row = row.when(offer.is_picked, |row| row.aria_toggled(true.into()));
        row.into_any_element()
    });
    rows.collect()
}

/// A menu under a finger, or for whoever opened it by the keyboard.
fn menu_sheet(view: &Tables, menu: Menu, look: Look, cx: &Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let rows = div()
        .id("tables-menu-lines")
        .flex()
        .flex_col()
        .pb(space::BLOCK)
        .children(lines_of(view, menu, look, cx));
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.closes_over(cx));
    let label = menu_name(view, menu);
    let head = design::sheet_title("tables-menu-head", label.clone(), ladder, theme);
    design::sheet("tables-menu", label, ladder, theme)
        .on_dismiss(closes)
        .child(head)
        .child(rows)
        .into_any_element()
}

fn form_name(view: &Tables, form: &Form) -> String {
    match form {
        Form::Filter(form) => {
            let column = view.open.column(form.column);
            let name = column.map(|column| column.name.clone());
            name.unwrap_or_default()
        }
        Form::Column(form) => match form.of {
            Some(_) => say!(change_column).to_owned(),
            None => say!(new_column).to_owned(),
        },
        Form::Name(Naming::Table, _) => say!(rename_table).to_owned(),
        Form::Name(Naming::NewView, _) => say!(save_as_view).to_owned(),
        Form::Name(Naming::View(_), _) => say!(rename_view).to_owned(),
    }
}

fn form_sheet(
    view: &Tables,
    form: &Form,
    is_out: bool,
    label: String,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let body = match form {
        Form::Filter(form) => filter(view, form, look, cx),
        Form::Column(form) => column(view, form, look, cx),
        Form::Name(_, name) => vec![field(FIELD, name, say!(name), look, cx)],
    };
    let problem = view.problem(form).map(|problem| {
        div()
            .id("tables-form-problem")
            .role(Role::Alert)
            .aria_live(view::accesskit::Live::Polite)
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(problem)
    });
    let cancel = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.closes_over(cx));
    let sends = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
        view.sends_form(window, cx);
    });
    let verb = match form {
        Form::Filter(_) => say!(show),
        Form::Column(form) if form.of.is_none() => say!(add_column),
        _ => say!(save),
    };
    let cancel = design::button("tables-form-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    let sends = design::button("tables-form-send", verb, ladder, theme, sends)
        .kind(design::Kind::Primary)
        .busy(is_out)
        .enabled(view.is_whole(form));
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.closes_over(cx));
    let inside = div()
        .id("tables-form-body")
        .flex()
        .flex_col()
        .gap(space::SM)
        .px(space::BLOCK)
        .py(space::SM)
        .children(body)
        .children(problem);
    let sheet = match form {
        Form::Name(..) => design::sheet("tables-form", label.clone(), ladder, theme),
        Form::Filter(_) | Form::Column(_) => {
            design::changing_sheet("tables-form", label.clone(), ladder, theme)
        }
    };
    sheet
        .on_dismiss(closes)
        .child(design::sheet_title(
            "tables-form-head",
            label,
            ladder,
            theme,
        ))
        .child(inside)
        .child(
            div()
                .px(space::BLOCK)
                .pb(space::MD)
                .child(design::form_verbs(cancel, sends)),
        )
        .into_any_element()
}

fn field(
    id: impl Into<ElementId>,
    text: &TextField,
    name: &str,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let changed = cx.listener(|view: &mut Tables, _: &TextChange, _, cx| {
        if let Some(form) = view.column_form() {
            form.has_a_line_left();
        }
        cx.notify();
    });
    let sends = cx.listener(|view: &mut Tables, _: &(), window, cx| {
        view.sends_form(window, cx);
    });
    let input = Input::new(id, text, name)
        .autocorrect(false)
        .on_change(changed)
        .on_submit(sends);
    design::field(input, look.ladder, look.theme)
        .label(name.to_owned())
        .into_any_element()
}

fn filter(view: &Tables, form: &FilterForm, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let Some(column) = view.open.column(form.column) else {
        return Vec::new();
    };
    let tests = |tests: Vec<Test>| {
        let tests = tests.into_iter().map(|test| {
            let picks = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
                if let Some(form) = view.filter_form() {
                    form.test = test;
                }
                cx.notify();
            });
            let words = words::test(&column.kind, test);
            let id = SharedString::from(format!("tables-test-{test:?}"));
            let button = design::button(id, words, ladder, theme, picks);
            let button = button.selected(form.test == test);
            match ladder.touch {
                true => button,
                false => button.small(),
            }
        });
        let tests: Vec<_> = tests.collect();
        div().flex().flex_wrap().gap(space::XS).children(tests)
    };
    let all = form::tests(column);
    let (compare, apart): (Vec<Test>, Vec<Test>) =
        all.into_iter().partition(|test| form::takes_a_value(*test));
    let apart = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .pt(space::XS)
        .child(design::quiet(say!(or_whatever_is), theme))
        .child(tests(apart))
        .into_any_element();
    let has_a_choice = (compare.len() > 1) | !form::takes_a_value(form.test);
    let mut body = Vec::new();
    body.extend(has_a_choice.then(|| tests(compare).into_any_element()));
    if !form::takes_a_value(form.test) {
        body.push(apart);
        return body;
    }
    if !form::picks_values(&column.kind) {
        let hint = match column.kind {
            Kind::Date { .. } => Some(say!(a_day_filter_can_move)),
            _ => None,
        };
        let offers = match form.shows_list(column) {
            true => offered::of_list(&view.open.rulebook, column),
            false => Vec::new(),
        };
        let named = match &column.kind {
            Kind::Money { currency } => say!(value_in, currency = currency.clone()),
            _ if !offers.is_empty() => say!(or_type_a_value).to_owned(),
            _ => say!(value).to_owned(),
        };
        if !offers.is_empty() {
            // Each as a cell shows it and as the list calls it, like "●●●●○  High".
            let offers = offers.into_iter().map(|offer| {
                let is_unnamed = offer.named == offer.puts;
                let label = match offer.shown {
                    Some(shown) if is_unnamed => shown,
                    Some(shown) => format!("{shown}  {}", offer.named),
                    None => offer.named.clone(),
                };
                (offer.puts, label, offer.named)
            });
            body.push(value_boxes(form, offers.collect(), look, cx));
        }
        body.push(field(FIELD, &form.value, &named, look, cx));
        body.extend(hint.map(|hint| design::quiet(hint, theme).into_any_element()));
        let others = form.others.iter().map(|value| {
            let id = SharedString::from(format!("tables-other-{value}"));
            let (value, named) = (value.clone(), value.clone());
            let lets_go = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
                if let Some(form) = view.filter_form() {
                    form.others.retain(|other| *other != value);
                }
                cx.notify();
            });
            design::checkbox(id, named, true, true, ladder, theme, lets_go).into_any_element()
        });
        body.extend(others);
        let another = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(form) = view.filter_form() {
                form.takes_another();
            }
            cx.notify();
        });
        let id = "tables-another-value";
        let another = design::button(id, say!(or_another_value), ladder, theme, another)
            .kind(design::Kind::Quiet)
            .small()
            .flush()
            .enabled(!form.value.is_blank());
        body.push(div().flex().child(another).into_any_element());
        body.push(apart);
        return body;
    }
    let values = view.values_of(column);
    if values.is_empty() {
        body.push(design::quiet(say!(nothing_to_pick), theme).into_any_element());
    }
    let values = values.into_iter();
    let values = values.map(|(value, named)| (value, named.clone(), named));
    body.push(value_boxes(form, values.collect(), look, cx));
    body.push(apart);
    body
}

/// Values to tick, each with its label and what is read out for it.
fn value_boxes(
    form: &FilterForm,
    values: Vec<(String, String, String)>,
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let boxes = values.into_iter().map(|(value, label, read_out)| {
        let is_picked = form.picked.contains(&value);
        let id = SharedString::from(format!("tables-value-{value}"));
        let toggles = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(form) = view.filter_form() {
                let was_there = form.picked.remove(&value);
                if !was_there {
                    form.picked.insert(value.clone());
                }
            }
            cx.notify();
        });
        design::checkbox(id, label, is_picked, true, ladder, theme, toggles).aria_label(read_out)
    });
    div()
        .id("tables-values")
        .max_h(design::rem(280.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .children(boxes)
        .into_any_element()
}

fn column(view: &Tables, form: &ColumnForm, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let mut body = vec![field(FIELD, &form.name, say!(name), look, cx)];
    let kinds = KINDS.into_iter().map(|kind| {
        let picks = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(form) = view.column_form() {
                form.kind = kind;
                form.made = None;
            }
            cx.notify();
        });
        let id = SharedString::from(format!("tables-kind-{kind:?}"));
        let row = design::sheet_row(id, words::kind(kind), ladder, theme, picks);
        let row = row.icon(words::kind_icon(&kind)).picked(form.is_of(kind));
        row.into_element().w(view::relative(0.5)).into_any_element()
    });
    // Two to a line, so that a kind somebody made stands in view under them as the sheet opens. The
    // list that scrolls is a block: in a flex column its rows would be squeezed before it scrolls.
    let built_in = div().flex().flex_wrap().children(kinds);
    let kinds = div()
        .id("tables-kinds")
        .role(Role::RadioGroup)
        .aria_label(say!(kind))
        .mx(-space::BLOCK)
        .max_h(design::rem(300.))
        .overflow_y_scroll()
        .child(built_in)
        .children(kinds_made(view, form, look, cx));
    body.push(kinds.into_any_element());
    if form.made.is_some() {
        return body;
    }
    match form.kind {
        KindIs::Money => body.push(currency(form, look, cx)),
        KindIs::Date => {
            let orders = [DayOrder::DayFirst, DayOrder::MonthFirst];
            let picked = orders.iter().position(|order| *order == form.order);
            let choices = orders.map(|order| {
                let id = SharedString::from(format!("tables-order-{order:?}"));
                (id.into(), words::order(order).into())
            });
            let picks = cx.processor(move |view: &mut Tables, at: usize, _, cx| {
                if let Some(form) = view.column_form() {
                    form.order = orders[at];
                }
                cx.notify();
            });
            let label = say!(how_dates_are_typed);
            let picker =
                design::segmented("tables-order", label, ladder, theme, picked, choices, picks);
            body.push(picker.into_any_element());
        }
        KindIs::Choice => body.push(choices(form, look, cx)),
        KindIs::Calculates => {
            body.push(field(
                "tables-formula",
                &form.formula,
                say!(formula),
                look,
                cx,
            ));
            let columns = view.open.table().map(|table| {
                let names = table.columns.iter().take(8);
                let names: Vec<String> =
                    names.map(|column| format!("{{{}}}", column.name)).collect();
                names.join("  ")
            });
            let hint = say!(formula_hint, columns = columns.unwrap_or_default());
            body.push(design::quiet(hint, theme).into_any_element());
            let kinds = [KindIs::Number, KindIs::Percent, KindIs::Money];
            let picked = kinds.iter().position(|kind| *kind == form.shown);
            let choices = kinds.map(|kind| {
                let id = SharedString::from(format!("tables-shown-{kind:?}"));
                (id.into(), words::kind(kind).into())
            });
            let picks = cx.processor(move |view: &mut Tables, at: usize, _, cx| {
                if let Some(form) = view.column_form() {
                    form.shown = kinds[at];
                }
                cx.notify();
            });
            let label = say!(shown_as);
            let picker =
                design::segmented("tables-shown", label, ladder, theme, picked, choices, picks);
            body.push(picker.into_any_element());
            if form.shown == KindIs::Money {
                body.push(currency(form, look, cx));
            }
        }
        _ => {}
    }
    body
}

/// The kinds that somebody made here, each with who made it and for whom, and the column's own among them
/// where it is offered no more.
fn kinds_made(
    view: &Tables,
    form: &ColumnForm,
    look: Look,
    cx: &Context<Tables>,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let Some(pages) = form.kinds.as_ref().filter(|pages| !pages.is_loading()) else {
        return Vec::new();
    };
    let head = design::section_head("tables-kinds-made", say!(made_here), ladder, theme);
    let mut body = vec![head.into_any_element()];
    if let Some(refused) = pages.failed() {
        let again = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(kinds) = view.column_form().and_then(|form| form.kinds.as_mut()) {
                kinds.reread(cx);
            }
        });
        let why = design::sentence(refused);
        let refused = design::refused("tables-kinds-refused", why, ladder, theme, again);
        body.push(refused.into_any_element());
        return body;
    }
    let is_there = |of: &&Made| pages.rows().iter().any(|made| made.number == of.number);
    let own = form.had.iter().filter(|made| !is_there(made));
    let kinds: Vec<&Made> = own.chain(pages.rows()).collect();
    if kinds.is_empty() {
        let how = design::quiet(say!(no_kinds_made), theme).px(space::BLOCK);
        body.push(how.into_any_element());
    }
    let kinds = kinds.into_iter().map(|made| {
        let picked = form.made.as_ref().map(|picked| picked.number) == Some(made.number);
        let kind = made.clone();
        let picks = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(form) = view.column_form() {
                form.made = Some(kind.clone());
            }
            cx.notify();
        });
        let by = view.named(made.by);
        let whom = made.whom.filter(|whom| *whom != made.by);
        let hint = match whom.map(|whom| view.named(whom)) {
            Some(whom) => say!(made_by_for, by, whom),
            None => by,
        };
        let id = SharedString::from(format!("tables-kind-made-{}", made.number));
        design::sheet_row(id, made.name.clone(), ladder, theme, picks)
            .icon(words::made_icon(made))
            .hint(hint)
            .picked(picked)
            .into_any_element()
    });
    body.extend(kinds);
    let more = pages.goes_on().then(|| {
        let more = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| {
            if let Some(kinds) = view.column_form().and_then(|form| form.kinds.as_mut()) {
                kinds.more(cx);
            }
        });
        design::button("tables-kinds-more", say!(show_older), ladder, theme, more)
            .kind(design::Kind::Quiet)
            .busy(pages.is_reading_more())
            .into_any_element()
    });
    body.extend(more);
    body
}

fn currency(form: &ColumnForm, look: Look, cx: &Context<Tables>) -> AnyElement {
    field("tables-currency", &form.currency, say!(currency), look, cx)
}

fn choices(form: &ColumnForm, look: Look, cx: &Context<Tables>) -> AnyElement {
    let lines = form.choices.iter().enumerate().map(|(at, (_, name))| {
        let id = SharedString::from(format!("tables-choice-{at}"));
        let changed = cx.listener(|view: &mut Tables, _: &TextChange, _, cx| {
            if let Some(form) = view.column_form() {
                form.has_a_line_left();
            }
            cx.notify();
        });
        let label = say!(choice_at, at = (at + 1) as u64);
        let input = Input::new(id, name, label)
            .placeholder(say!(add_a_choice))
            .on_change(changed);
        design::field(input, look.ladder, look.theme).small()
    });
    div()
        .id("tables-choices")
        .role(Role::Group)
        .aria_label(say!(choices))
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(lines)
        .into_any_element()
}

/// Who wrote a cell, where the value is from, and the way to have it as it was.
fn source(
    view: &Tables,
    (row, number): (u64, u32),
    look: Look,
    cx: &Context<Tables>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let column = view.open.column(number);
    let title = column.map(|column| column.name.clone()).unwrap_or_default();
    let mut body: Vec<AnyElement> = Vec::new();
    match (view.open.source.ready(), view.open.source.failed()) {
        (Some(Some(read)), _) => {
            let said = column.map(|column| in_words(view, column, &view.open.cell(row, number)));
            let said = said.filter(|said| !said.is_empty());
            let said = said.unwrap_or_else(|| say!(nothing_in_it).to_owned());
            body.push(div().text_type(ladder.title).child(said).into_any_element());
            if let Some(note) = read.note.as_ref().and_then(|note| note.read()) {
                if !note.text.is_empty() {
                    body.push(div().child(note.text.clone()).into_any_element());
                }
                if let Some(link) = note.link.as_deref().and_then(leads_to) {
                    let id = "tables-source-page";
                    let open = design::open_button(id, say!(open_the_page), link, ladder, theme);
                    body.push(div().flex().child(open).into_any_element());
                }
            }
            let (by, at) = (view.named(read.by), read.at);
            let when = cx
                .timed(move |now| design::moment(at, now))
                .unwrap_or_default();
            let written = say!(written_by_when, by, when);
            body.push(design::quiet(written, theme).into_any_element());
            if let Some(link) = read.from.clone() {
                let id = "tables-source-asked";
                let open = design::open_button(id, say!(what_asked_for_it), link, ladder, theme);
                let open = open.kind(design::Kind::Quiet).flush();
                body.push(div().flex().child(open).into_any_element());
            }
            let (table, change) = (view.route.table(), read.change);
            if let Some(table) = table.filter(|_| view.may_write()) {
                let back = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
                    view.closes_over(cx);
                    view.take_back(table, vec![change], false, cx);
                });
                let id = "tables-source-back";
                let back = design::button(id, say!(undo), ladder, theme, back);
                body.push(div().flex().child(back).into_any_element());
            }
        }
        (Some(None), _) => {
            body.push(design::quiet(say!(nobody_wrote_it), theme).into_any_element());
        }
        (None, Some(refused)) => {
            let why = design::sentence(refused);
            body.push(design::quiet(why, theme).into_any_element());
        }
        (None, None) => {
            body.push(design::quiet(say!(reading), theme).into_any_element());
        }
    }
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.closes_over(cx));
    design::sheet("tables-source", say!(where_it_is_from), ladder, theme)
        .on_dismiss(closes)
        .child(design::sheet_title(
            "tables-source-head",
            title,
            ladder,
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .px(space::BLOCK)
                .py(space::MD)
                .children(body),
        )
        .into_any_element()
}

/// Everything asked of the rows in one place, for a phone, whose list has no room for it: how they are
/// put together and sorted, and then what they are filtered by. Where nothing filters them yet, the
/// columns to do it by stand there at once.
fn asks(view: &Tables, look: Look, cx: &Context<Tables>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let closes = cx.listener(|view: &mut Tables, _: &(), _, cx| view.closes_over(cx));
    let done = cx.listener(|view: &mut Tables, _: &ClickEvent, _, cx| view.closes_over(cx));
    let found = view.open.arranged.found as u64;
    let words = say!(show_rows, rows = found);
    let done =
        design::button("tables-asks-done", words, ladder, theme, done).kind(design::Kind::Primary);
    let opens = |menu: Menu| {
        cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(menu, click, window, cx);
        })
    };
    let line = |id: &'static str, icon: &'static str, words: &str, now: Option<String>, menu| {
        let row = design::sheet_row(id, words.to_owned(), ladder, theme, opens(menu)).icon(icon);
        let row = match now {
            Some(now) => row.hint(now),
            None => row,
        };
        row.into_any_element()
    };
    let is_a_calendar = matches!(view.open.asks.now.drawn, Drawing::Calendar(_));
    let grouped = bar::grouped_by(view);
    let groups = line("table-group", "layers", say!(group), grouped, Menu::GroupBy);
    let sorted = bar::sorted_by(view);
    let sorts = line(
        "table-sort",
        "arrow-down-up",
        say!(sort),
        sorted,
        Menu::SortBy,
    );
    let hidden = view.open.hidden().len();
    let hidden = (hidden > 0).then(|| {
        let words = say!(columns_hidden, columns = hidden as u64);
        line("table-hidden", "eye-off", &words, None, Menu::Hidden)
    });
    let mut filters = bar::filter_lines(view, look, cx);
    match filters.is_empty() {
        true => filters.extend(lines_of(view, Menu::FilterBy, look, cx)),
        false => {
            let more = say!(add_filter);
            filters.push(line("table-add-filter", "plus", more, None, Menu::FilterBy));
        }
    }
    let head = design::section_head("tables-asks-filters", say!(filter_by), ladder, theme);
    let saves = bar::saves(view, look, cx);
    let has_saves = !saves.is_empty();
    let saves = div().flex().flex_wrap().gap(space::SM).children(saves);
    let lines = div()
        .flex()
        .flex_col()
        .children((!is_a_calendar).then_some(groups))
        .child(sorts)
        .children(hidden)
        .child(head)
        .children(filters);
    let foot = div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .px(space::BLOCK)
        .py(space::MD)
        .border_t_1()
        .border_color(theme.border)
        .children(has_saves.then_some(saves))
        .child(done);
    let title = say!(show_rows_where);
    let head = design::sheet_title("tables-asks-head", title, ladder, theme);
    design::sheet("tables-asks", title, ladder, theme)
        .on_dismiss(closes)
        .child(head)
        .child(lines)
        .child(foot)
        .into_any_element()
}
