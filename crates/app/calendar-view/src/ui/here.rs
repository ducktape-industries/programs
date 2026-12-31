//! What is offered where something stands on the calendar: its menu at the pointer, at the button that
//! opens it or under what holds the keys, a sheet under a finger, and an element's part in asking for
//! it.
use view::accesskit::Action;
use view::design::{self, MenuOrigin};
use view::prelude::*;
use view::{Bounds, Div, Pixels, Stateful};

use super::Look;
use crate::held::Of;
use crate::offers::{HERE, Here, On, Over};
use crate::{Calendar, words};

fn open(view: &Calendar) -> Option<&Here> {
    match &view.over {
        Some(Over::Here(here)) => Some(here),
        _ => None,
    }
}

/// Whether the menu that is open is of this place, which is lit for as long.
pub(super) fn is_of(view: &Calendar, on: &On) -> bool {
    open(view).is_some_and(|here| here.on == *on)
}

/// Whether it is of this thing, on whichever of its days.
pub(super) fn is_about(view: &Calendar, of: &Of) -> bool {
    open(view).is_some_and(|here| matches!(&here.on, On::Thing(thing, _) if thing == of))
}

/// What the menu is of: a thing by its name, and else the day or the hour.
fn named(view: &Calendar, on: &On) -> String {
    let (at, name) = match on {
        On::Day(day) => return words::long_day(*day, view.today),
        On::Hour(at) => return words::at(*at, view.today),
        On::Thing(of, day) => (day, view.held.find(of).and_then(|item| view.drawn(item))),
        On::Open => return view.open_title(),
    };
    let name = name.map(|drawn| drawn.title);
    name.filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| words::long_day(*at, view.today))
}

/// What stands under that menu, in one wrapper whether or not one is open, so that the host keeps what
/// was scrolled.
pub(super) fn over(
    id: &'static str,
    page: AnyElement,
    popup: Option<Popup>,
    cx: &Context<Calendar>,
) -> AnyElement {
    let (label, menu) = popup.map(|popup| (popup.label, popup.menu)).unzip();
    let closes = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.closes_over(cx));
    modal_overlay(id, label.unwrap_or_default(), page, menu)
        .on_dismiss(closes)
        .into_any_element()
}

pub(super) struct Popup {
    label: String,
    menu: design::Menu,
}

pub(super) fn popup(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<Popup> {
    let Look { ladder, theme, .. } = look;
    let here = open(view).filter(|_| !ladder.touch)?;
    let MenuOrigin::Placed(at) = here.at else {
        return None;
    };
    let label = named(view, &here.on);
    let walks = cx.processor(|view: &mut Calendar, to: usize, _, cx| view.walks_here(to, cx));
    let menu = design::menu(HERE, label.clone(), at, theme)
        .active(here.active)
        .on_move(walks);
    let offers = view.offers_on(&here.on).into_iter().enumerate();
    let menu = offers.fold(menu, |menu, (place, offer)| {
        let does = offer.does;
        let runs = cx.listener(move |view: &mut Calendar, _: &ClickEvent, window, cx| {
            view.closes_over(cx);
            view.does(does.clone(), window, cx);
        });
        let id = SharedString::from(format!("calendar-menu-{place}"));
        let item = design::menu_item(id, offer.words, ladder, theme, runs).icon(offer.icon);
        menu.item(if offer.is_danger { item.danger() } else { item })
    });
    Some(Popup { label, menu })
}

/// The same under a finger.
pub(super) fn sheet(
    view: &Calendar,
    here: &Here,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let offers = view.offers_on(&here.on);
    super::over::offered(named(view, &here.on), offers, look, cx)
}

/// Has a right press on an element open the menu of a place.
pub(super) fn pressed<E>(
    element: E,
    (on, from): (On, SharedString),
    look: Look,
    cx: &Context<Calendar>,
) -> E
where
    E: StatefulInteractiveElement + FluentBuilder,
{
    let opens = cx.listener(
        move |view: &mut Calendar, press: &MouseDownEvent, window, cx| {
            let at = MenuOrigin::context(press.position);
            view.opens_here((on.clone(), from.clone()), at, window, cx);
        },
    );
    element.when(!look.ladder.touch, |element| {
        element.on_mouse_down(MouseButton::Right, opens)
    })
}

/// The same for a handle. An app lays what it takes a handle by over all the handle holds and hears
/// the left button alone there, so what hears the right one lies over both.
pub(super) fn over_a_handle(
    name: String,
    (on, from): (On, SharedString),
    look: Look,
    cx: &Context<Calendar>,
) -> Option<Stateful<Div>> {
    if look.ladder.touch {
        return None;
    }
    let over = div()
        .id(SharedString::from(format!("{from}-over-it")))
        .role(Role::Group)
        .aria_label(name)
        .absolute()
        .inset_0();
    Some(pressed(over, (on, from), look, cx))
}

fn asks(
    (on, from): (On, SharedString),
    cx: &Context<Calendar>,
) -> impl Fn(&(), &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Calendar, _: &(), window, cx| {
        view.opens_here((on.clone(), from.clone()), MenuOrigin::Row, window, cx);
    })
}

/// The same by the keys, and for what reads the screen aloud.
pub(super) fn by_keys<E>(
    element: E,
    of: (On, SharedString),
    look: Look,
    cx: &Context<Calendar>,
) -> E
where
    E: StatefulInteractiveElement + FluentBuilder,
{
    let (keys, tells) = (asks(of.clone(), cx), asks(of, cx));
    element
        .when(!look.ladder.touch, |element| {
            element.on_key_down(move |event, window, app| {
                if design::asks_for_menu(&event.keystroke) {
                    keys(&(), window, app);
                }
            })
        })
        .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
            tells(&(), window, app);
        })
}

/// Tells the menu that the keys or a button asked for where this element lies, for a `relative` box
/// round it.
pub(super) fn lies(
    view: &Calendar,
    id: &str,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<view::Sensor> {
    let is_placed = |here: &Here| matches!(here.at, MenuOrigin::Placed(_));
    let waits = |here: &&Here| !is_placed(here) & (here.from == id);
    open(view).filter(waits).filter(|_| !look.ladder.touch)?;
    let placed = cx.listener(|view: &mut Calendar, bounds: &Bounds<Pixels>, window, cx| {
        view.places_here(*bounds, window, cx);
    });
    Some(design::lies("calendar-here-anchor").on_bounds(placed))
}

/// All of them for an element that holds what it draws, and a finger that rests on it.
pub(super) fn offers(
    element: Stateful<Div>,
    view: &Calendar,
    (on, id): (On, SharedString),
    look: Look,
    cx: &Context<Calendar>,
) -> Stateful<Div> {
    let lies = lies(view, &id, look, cx);
    let of = (on, id);
    let held = of.clone();
    let holds = cx.listener(move |view: &mut Calendar, press: &ClickEvent, window, cx| {
        view.is_held(held.clone(), press.position(), window, cx);
    });
    let element = by_keys(pressed(element, of.clone(), look, cx), of, look, cx);
    element
        .when(look.ladder.touch, |element| element.on_aux_click(holds))
        .when_some(lies, |element, lies| element.relative().child(lies))
}
