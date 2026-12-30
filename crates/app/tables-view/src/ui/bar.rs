//! What is asked of the rows, over them: a filter each, how they are grouped and sorted, a search, and a
//! way to save it all as a view for everyone.
use view::design::{self, space};
use view::prelude::*;
use view::{ClickEvent, Div};

use super::Look;
use crate::asks::Drawing;
use crate::form::{self, Form, Naming};
use crate::offers::Menu;
use crate::{Tables, words};

const SEARCH_W: view::Rems = design::rem(180.);

type Pressed = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn chip(
    id: String,
    icon: &str,
    label: String,
    look: Look,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    drops: Option<Pressed>,
) -> Div {
    let Look { ladder, theme, .. } = look;
    let theme = *theme;
    let cross = drops.map(|drops| {
        let glyph = design::icon("x", ladder.icon_row).text_color(theme.muted);
        let name = say!(take_off_this, what = label.clone());
        let id = SharedString::from(format!("{id}-off"));
        design::icon_button(id, glyph, name, ladder, &theme, drops)
    });
    let glyph = design::icon(icon, ladder.icon_row).text_color(theme.muted);
    let press = div()
        .id(SharedString::from(id))
        .role(Role::Button)
        .aria_label(label.clone())
        .focusable()
        .flex()
        .items_center()
        .gap(space::XS)
        .h_full()
        .pl(space::SM)
        .when(cross.is_none(), |chip| chip.pr(space::SM))
        .on_click(click)
        .child(glyph)
        .child(div().whitespace_nowrap().child(label));
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(ladder.control)
        .rounded(design::rem(6.))
        .border_1()
        .border_color(theme.border)
        .text_type(ladder.label)
        .child(design::pressed(press, ladder))
        .children(cross)
}

/// The filters, each pressed to change it and crossed to let it go.
pub(super) fn filters(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let filters = view.open.asks.now.filters().iter().enumerate();
    let chips = filters.map(|(at, filter)| {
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
        let said = form::said(view, filter);
        let id = format!("table-filter-{at}");
        chip(id, "funnel", said, look, changes, Some(Box::new(drops))).into_any_element()
    });
    chips.collect()
}

/// Which columns are hidden, how the rows are put together and in which order.
pub(super) fn orders(view: &Tables, look: Look, cx: &Context<Tables>) -> Vec<AnyElement> {
    let now = &view.open.asks.now;
    let open = &view.open;
    let grouped = now.grouped_by().and_then(|(column, every)| {
        let name = open.column(column)?.name.clone();
        Some(match every {
            Some(every) => say!(grouped_by_span, name, span = words::every(every).to_owned()),
            None => say!(grouped_by, name),
        })
    });
    let first = now.sorts().first();
    let sorted = first.and_then(|sort| {
        let column = open.column(crate::asks::number_of(&sort.column)?)?;
        Some(words::sorted(column, sort.down.unwrap_or_default()))
    });
    let opens = |menu: Menu| {
        cx.listener(move |view: &mut Tables, click: &ClickEvent, window, cx| {
            view.opens_menu(menu, click, window, cx);
        })
    };
    let hidden = open.hidden().len();
    let hidden = (hidden > 0).then(|| {
        let label = say!(columns_hidden, columns = hidden as u64);
        let id = "table-hidden".to_owned();
        chip(id, "eye-off", label, look, opens(Menu::Hidden), None)
    });
    let is_a_calendar = matches!(now.drawn, Drawing::Calendar(_));
    let groups = (!is_a_calendar).then(|| {
        let groups = grouped.unwrap_or_else(|| say!(group).to_owned());
        let opens = opens(Menu::GroupBy);
        chip(
            "table-group".to_owned(),
            "rows-3",
            groups,
            look,
            opens,
            None,
        )
    });
    let sorts = sorted.unwrap_or_else(|| say!(sort).to_owned());
    let opens = opens(Menu::SortBy);
    let sorts = chip(
        "table-sort".to_owned(),
        "arrow-down-up",
        sorts,
        look,
        opens,
        None,
    );
    let chips = hidden.into_iter().chain(groups).chain([sorts]);
    chips.map(IntoElement::into_any_element).collect()
}

pub(super) fn adds_a_filter(look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
        view.opens_menu(Menu::FilterBy, click, window, cx);
    });
    let Look { ladder, theme, .. } = look;
    design::button("table-add-filter", say!(add_filter), ladder, theme, opens)
        .kind(design::Kind::Quiet)
        .small()
}

pub(super) fn search(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let searched = cx.listener(|view: &mut Tables, _: &view::wire::TextChange, _, cx| {
        view.asks_otherwise(cx);
    });
    let field = Input::new("table-search", &view.open.asks.search, say!(search_rows))
        .placeholder(say!(search_rows))
        .autocorrect(false)
        .on_change(searched);
    design::field(field, look.ladder, look.theme)
        .small()
        .lead("search")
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
    let undo = design::button("table-put-back", say!(put_back), ladder, theme, undo)
        .kind(design::Kind::Quiet)
        .small();
    let mut buttons = vec![undo.into_any_element()];
    if !view.may_write() {
        return buttons;
    }
    if let Some(open) = view.open.asks.view {
        let save = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            let name = view.name_of(Naming::View(open));
            view.saves_view(Some(open), name, cx);
        });
        let save = design::button("table-save-view", say!(save_view), ladder, theme, save)
            .busy(view.sends.is_out())
            .small();
        buttons.push(save.into_any_element());
    }
    let new = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
        view.opens_form(Form::name(Naming::NewView, ""), window, cx);
    });
    let new = design::button("table-save-as", say!(save_as_view), ladder, theme, new).small();
    buttons.push(new.into_any_element());
    buttons
}

pub(super) fn asked(view: &Tables, look: Look, cx: &Context<Tables>) -> impl IntoElement + use<> {
    let left = div()
        .flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(space::XS)
        .children(filters(view, look, cx))
        .child(adds_a_filter(look, cx))
        .children(saves(view, look, cx));
    let right = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .children(orders(view, look, cx))
        .child(div().w(SEARCH_W).child(search(view, look, cx)));
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::SM)
        .py(space::XS)
        .child(left)
        .child(right)
}
