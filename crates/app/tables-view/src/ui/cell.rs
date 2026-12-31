//! The one cell that is being written: a field whose arrows, Enter and Tab lead on, with a list under it
//! for a choice or a person, and beside it the way to where its value is from.
use tables_contract::{Cell, Column, Kind};
use view::design::{self, PickerList, space};
use view::prelude::*;
use view::wire::TextChange;

use super::Look;
use crate::at::{Among, At, Picking, Takes, Way};
use crate::offered::{Offer, offered};
use crate::{Tables, words};

pub(super) fn written(
    view: &Tables,
    at: &At,
    column: &Column,
    look: Look,
    cx: &Context<Tables>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let (row, number) = (at.row, at.column);
    let id = view.id_of_written(at);
    let (anywhere, edges) = at.claims(view.gives_up_tab);
    let changed = cx.listener(|view: &mut Tables, change: &TextChange, window, cx| {
        view.hears_words(change.preedit.is_some(), window, cx);
    });
    let keyed = cx.listener(|view: &mut Tables, event: &KeyDownEvent, window, cx| {
        view.hears_a_key(event, window, cx);
    });
    let submitted = cx.listener(|view: &mut Tables, _: &(), window, cx| {
        view.steps(Way::Down, window, cx);
    });
    let is_right = words::stands_right(column);
    let field = Input::new(
        ElementId::Name(id.clone().into()),
        &at.field,
        column.name.clone(),
    )
    .autocorrect(false)
    .suggestions(false)
    .read_only(!matches!(at.takes, Takes::Words | Takes::One))
    .claims(anywhere)
    .on_change(changed)
    .on_key(keyed)
    .on_submit(submitted);
    let field = (edges.into_iter()).fold(field, |field, (edge, claim)| field.claim_at(edge, claim));
    let field = field
        .caret_only()
        .flex_1()
        .min_w_0()
        .border_0()
        .px_0()
        .text_type(ladder.body)
        .when(is_right, |field| field.text_right());
    let left = cx.listener(move |view: &mut Tables, is_within: &bool, _, cx| {
        if !is_within {
            view.lost_the_keyboard(row, number, cx);
        }
    });
    let pressed = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
        view.presses_the_written(window, cx);
    });
    let is_pressed = matches!(at.takes, Takes::One | Takes::YesOrNo);
    let over = is_pressed.then(|| {
        let over = div()
            .id(ElementId::Name(format!("{id}-press").into()))
            .role(Role::Button)
            .aria_label(say!(change_column_here, column = column.name.clone()))
            .focusable()
            .tab_index(0)
            .absolute()
            .inset_0()
            .on_click(pressed);
        design::pressed_row(over, ladder)
    });
    let frame = div()
        .id(ElementId::Name(format!("{id}-frame").into()))
        .relative()
        .size_full()
        .min_h(ladder.control)
        .flex()
        .items_center()
        .gap(space::XXS)
        .px(space::SM - space::HAIR)
        .bg(theme.background)
        .border_2()
        .border_color(theme.primary)
        .on_focus_within(left)
        .child(field)
        .children(over)
        .children(beside(view, at, column, look, cx));
    let list = at.picking.as_ref();
    let list = list.and_then(|picking| list_over(view, at, column, picking, look, cx));
    let anchor = at.picking.as_ref().map(|_| {
        let placed = cx.listener(|view: &mut Tables, over: &Bounds<Pixels>, window, cx| {
            view.places_the_list(*over, window, cx);
        });
        sensor("table-list-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    });
    design::picker_with(frame, list)
        .relative()
        .size_full()
        .children(anchor)
}

/// The address that a press on a link opens. One typed as people say it, such as northside.example, is a page
/// of the web, and one with an @ before any slash is somebody's mail. The app opens no other, such as a
/// phone number.
pub(super) fn leads_to(link: &str) -> Option<String> {
    let page = link
        .strip_prefix("http://")
        .map(|page| format!("https://{page}"));
    let is_whole = ["https://", "duck://", "mailto:"]
        .iter()
        .any(|scheme| link.starts_with(scheme));
    let has_a_scheme = is_whole | link.contains("://") | link.starts_with("tel:");
    let is_a_mail = link
        .split('/')
        .next()
        .is_some_and(|begins| begins.contains('@'));
    match (page, is_whole, has_a_scheme, is_a_mail) {
        (Some(page), ..) => Some(page),
        (None, true, ..) => Some(link.to_owned()),
        (None, false, true, _) => None,
        (None, false, false, true) => Some(format!("mailto:{link}")),
        (None, false, false, false) => Some(format!("https://{link}")),
    }
}

/// Where the value is from, and the way to what a link names.
fn beside(
    view: &Tables,
    at: &At,
    column: &Column,
    look: Look,
    cx: &Context<Tables>,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let (row, number) = (at.row, at.column);
    let mut buttons = Vec::new();
    let cell = view.open.cell(row, number);
    let by_rule = view.open.rulebook.opened(column, &cell);
    let own = match &cell {
        Cell::Link(link) => Some(link.clone()),
        _ => None,
    };
    let link = by_rule.or(own).and_then(|link| leads_to(&link));
    if let Some(link) = link {
        let open = design::open_button("table-cell-link", say!(open_link), link, ladder, theme);
        buttons.push(open.small().into_any_element());
    }
    let stands_in_its_line = at.among == Among::Rows;
    let source = stands_in_its_line.then(|| source(view, row, column, look, cx));
    buttons.extend(source.flatten());
    buttons
}

/// The way to where a value is from, in the cell that has one. An opened row has it by the name of the
/// column instead, as [`source_by_its_name`].
pub(super) fn source(
    view: &Tables,
    row: u64,
    column: &Column,
    look: Look,
    cx: &Context<Tables>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let number = column.column;
    view.open.has_a_source(row, number).then(|| {
        let opens = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.opens_source(row, number, cx);
        });
        let glyph = design::icon("info", ladder.icon_row);
        let name = say!(where_from, column = column.name.clone());
        let id = view.id_of_cell(row, number, Among::Rows);
        let id = SharedString::from(format!("{id}-source"));
        let source = design::icon_button(id, glyph, name, ladder, theme, opens);
        source.into_any_element()
    })
}

pub(super) fn source_by_its_name(
    view: &Tables,
    row: u64,
    column: &Column,
    look: Look,
    cx: &Context<Tables>,
) -> Option<impl IntoElement + use<>> {
    let Look { ladder, theme, .. } = look;
    let number = column.column;
    let (hover, ink) = (theme.hover, theme.foreground);
    view.open.has_a_source(row, number).then(|| {
        let opens = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.opens_source(row, number, cx);
        });
        let button = div()
            .id(SharedString::from(format!("table-source-{row}-{number}")))
            .role(Role::Button)
            .aria_label(say!(where_from, column = column.name.clone()))
            .focusable()
            .h(ladder.hit)
            .flex()
            .items_center()
            .gap(space::XXS)
            .pr(space::XS)
            .rounded(design::rem(6.))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .hover(move |style| style.bg(hover).text_color(ink))
            .on_click(opens)
            .child(design::icon("info", ladder.icon_row))
            .child(say!(source));
        design::pressed(button, ladder)
    })
}

fn list_over(
    view: &Tables,
    at: &At,
    column: &Column,
    picking: &Picking,
    look: Look,
    cx: &Context<Tables>,
) -> Option<PickerList> {
    let over = picking.over?;
    let Look { ladder, theme, .. } = look;
    let id = view.id_of_list(at);
    let moved = cx.processor(|view: &mut Tables, to: usize, _, cx| view.moves_in_the_list(to, cx));
    let closed = cx.listener(|view: &mut Tables, _: &(), window, cx| {
        view.closes_the_list(window, cx);
    });
    let tabbed = cx.listener(|view: &mut Tables, event: &KeyDownEvent, window, cx| {
        view.tabs_out_of_the_list(event, window, cx);
    });
    let (search, scroll) = (&picking.search, &picking.scroll);
    let name = column.name.clone();
    let mut list = design::picker_list(id.clone(), name, over, search, scroll, ladder, theme)
        .placeholder(match column.kind {
            _ if column.made().is_some() => say!(search_or_type),
            Kind::Person => say!(search_people),
            _ => say!(search_or_add),
        })
        .active(picking.active)
        .on_move(moved)
        .on_tab(tabbed)
        .on_dismiss(move |window, app| closed(&(), window, app));
    if column.kind == Kind::Person {
        let entered = cx.listener(|view: &mut Tables, _: &(), window, cx| {
            view.takes_the_lit(None, window, cx);
        });
        let again = cx.listener(|view: &mut Tables, _: &ClickEvent, window, cx| {
            view.looks_again(window, cx);
        });
        list = list
            .sought(view.people.is_of(&picking.typed()), move |window, app| {
                entered(&(), window, app)
            })
            .refused(view.people.refused(), again);
    }
    for line in offered(view, at, column, picking) {
        let Offer { puts, is_new, .. } = line;
        let row = SharedString::from(format!("{id}-{}", line.named));
        let pick = cx.listener(move |view: &mut Tables, _: &(), window, cx| {
            view.picks(puts.clone(), is_new, window, cx);
        });
        let choice = design::picker_choice(row, line.named, move |window, app| {
            pick(&(), window, app);
        });
        let choice = match line.account {
            Some(account) => {
                let wearer = view.accounts.faces().of(account);
                let (face, theme) = (ladder.avatar_inline, *theme);
                choice.face(move || design::face(wearer.clone(), face, &theme).into_any_element())
            }
            None => choice,
        };
        let choice = match line.shown {
            Some(shown) => choice.caption(shown),
            None => choice,
        };
        list = list.choice(choice.picked(line.is_it));
    }
    Some(list)
}
