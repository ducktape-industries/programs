//! The pane of a reader's inboxes, over whose list they are on, and the menu of
//! an inbox, or of the addresses a new letter may go out from.
use std::rc::Rc;

use view::accesskit::Action;
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::{Cx, Look, coming, icon_button, is_by_keys, quiet, refused};
use crate::Email;
use crate::inboxes::{At, Does, FIND, FROM, MENU, Menu, Of, ROWS, counted};
use crate::pane::{Line, Pick};
use crate::route::Route;
use crate::words;

/// What stands before a line's words: its picture, or what folds an ending.
const LEAD: Rems = design::rem(24.);

/// All a line draws.
#[derive(Clone, PartialEq)]
struct Shown {
    pick: Pick,
    said: String,
    unread: Option<String>,
    /// Whether it leads to the open list.
    is_here: bool,
    /// Whether the keys are on it, or would come to it first.
    is_picked: bool,
    is_active: bool,
    is_unfolded: Option<bool>,
    opened: Option<At>,
    /// The list it stands for.
    link: Option<String>,
    ladder: Ladder,
}

pub(super) fn row_id(pick: &Pick) -> String {
    match pick {
        Pick::All => "mailbox-all".to_owned(),
        Pick::Inbox { mailbox, .. } | Pick::Ending { mailbox, .. } => format!("mailbox-{mailbox}"),
        Pick::Name { mailbox, .. } => format!("name-{mailbox}"),
        Pick::More(ending) => format!("email-more-names-{ending}"),
    }
}

fn shown(view: &Email, pick: &Pick, (is_picked, is_active): (bool, bool), look: &Look) -> Shown {
    let said = match pick {
        Pick::All => say!(all_inboxes).to_owned(),
        Pick::More(ending) => {
            let names = view.pane.names.get(ending);
            let is_reading = names.is_some_and(|names| names.get().rows.is_reading_more());
            match is_reading {
                true => say!(reading).to_owned(),
                false => say!(more_addresses).to_owned(),
            }
        }
        Pick::Inbox { address, .. } | Pick::Ending { address, .. } | Pick::Name { address, .. } => {
            address.clone()
        }
    };
    let unread = match pick.mailbox() {
        Some(mailbox) => counted(view.unread_in(mailbox)),
        None if *pick == Pick::All => counted(view.unread_in_all()),
        None => None,
    };
    let is_unfolded = match pick {
        Pick::Ending { mailbox, .. } => Some(view.is_unfolded(*mailbox)),
        _ => None,
    };
    let menu = view.menu.as_ref();
    let menu = menu.filter(|menu| Some(&menu.of) == pick.menu().as_ref());
    let link = match pick {
        Pick::More(_) => None,
        _ => view.link_to(pick.mailbox(), None),
    };
    Shown {
        pick: pick.clone(),
        said,
        unread,
        is_here: view.is_open_list(pick),
        is_picked,
        is_active,
        is_unfolded,
        opened: menu.map(|menu| menu.at),
        link,
        ladder: look.ladder,
    }
}

/// What stands before the words of a line.
fn lead(shown: &Shown, look: &Look, cx: Cx) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let slot = div()
        .flex_none()
        .w(LEAD)
        .h(LEAD)
        .flex()
        .items_center()
        .justify_center();
    match (&shown.pick, shown.is_unfolded) {
        (Pick::All, _) => {
            let glyph = design::icon("inbox", ladder.icon_row).text_color(theme.muted);
            slot.child(glyph).into_any_element()
        }
        (Pick::Ending { mailbox, address }, Some(is_unfolded)) => {
            let ending = *mailbox;
            let folds = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
                view.unfold(ending, cx);
            });
            let glyph = design::fold_mark(is_unfolded, ladder.icon_row).text_color(theme.muted);
            let id = SharedString::from(format!("email-fold-{ending}"));
            let press = design::hit(id, LEAD, LEAD, px(0.), ladder)
                .role(Role::Button)
                .aria_label(words::names_under(address))
                .aria_expanded(is_unfolded)
                .on_click(folds)
                .consumes_click();
            slot.relative().child(glyph).child(press).into_any_element()
        }
        _ => slot.into_any_element(),
    }
}

/// The control that opens a line's menu, which a pointer sees over the line alone.
fn opens_menu(shown: &Shown, look: &Look, cx: Cx) -> Option<Div> {
    let of = shown.pick.menu()?;
    let press = cx.listener(move |view: &mut Email, press: &ClickEvent, window, cx| {
        let at = match window.touch() {
            false => At::Button,
            true if is_by_keys(press) => At::Row,
            true => At::context(press.position()),
        };
        view.opens_menu(of.clone(), at, window, cx);
    });
    let id = SharedString::from(format!("{}-menu", row_id(&shown.pick)));
    let named = words::more_about(&shown.said);
    let button = icon_button(id, "ellipsis", named, look, press);
    let stays = look.ladder.touch || shown.opened.is_some();
    let waits = shown.opened == Some(At::Button);
    let slot = div()
        .flex_none()
        .child(button)
        .when(waits, |slot| slot.relative().child(says_where(cx)));
    Some(match stays {
        true => slot,
        false => (slot.invisible()).group_hover(row_id(&shown.pick), |slot| slot.visible()),
    })
}

fn line(shown: &Shown, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let (theme, id) = (*theme, row_id(&shown.pick));
    let is_more = matches!(shown.pick, Pick::More(_));
    let is_under = matches!(shown.pick, Pick::Name { .. } | Pick::More(_));
    let is_new = shown.unread.is_some();
    let said = design::row_title(shown.said.clone(), ladder, &theme)
        .flex_1()
        .min_w_0()
        .when(is_more, |said| said.text_color(theme.muted))
        .when(is_new, |said| said.font_weight(design::weight::STRONG));
    let told = |said: AnyElement| {
        div()
            .flex_none()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(said)
    };
    let newest = match (&shown.pick, &shown.unread) {
        (Pick::Name { newest, .. }, None) => {
            let newest = design::aged("newest", *newest, super::list::clock_or_day);
            Some(told(newest.into_any_element()))
        }
        _ => None,
    };
    let count = (shown.unread.clone()).map(|count| told(count.into_any_element()));
    let heard = (shown.unread.as_ref()).map(|count| words::unread_count(count));
    let heard = std::iter::once(shown.said.clone()).chain(heard);
    let pick = shown.pick.clone();
    let press = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
        view.press_in_pane(pick.clone(), window, cx);
    });
    let row = design::row(SharedString::from(id.clone()), ladder, &theme);
    let row = design::pressed(row, ladder)
        .group(id)
        .relative()
        .flex_none()
        .when(is_under, |row| row.pl(LEAD))
        .when(shown.is_picked, |row| row.bg(theme.hover))
        .when(shown.is_here, |row| row.bg(theme.sidebar_raised))
        .when_some(shown.link.clone(), |row, link| row.resource(link))
        .when_some(shown.is_unfolded, Stateful::aria_expanded)
        .aria_label(design::heard(heard))
        .aria_level(1 + usize::from(is_under))
        .aria_selected(shown.is_here)
        .child(lead(shown, look, cx))
        .child(said)
        .children(newest)
        .children(count)
        .children(opens_menu(shown, look, cx));
    let row = design::item(row, Role::TreeItem, shown.is_active).on_click(press);
    under_its_menu(row, shown, look, cx)
}

/// A line with its part in opening its menu: a right press asks for it, and where the keys did, it
/// says where it stands.
fn under_its_menu(row: Stateful<Div>, shown: &Shown, look: &Look, cx: Cx) -> Stateful<Div> {
    let Some(of) = shown.pick.menu() else {
        return row;
    };
    let row = design::under_its_menu(row, shown.opened.is_some(), look.theme.sidebar_raised);
    let pressed = of.clone();
    let press = cx.listener(
        move |view: &mut Email, press: &MouseDownEvent, window, cx| {
            view.opens_menu(pressed.clone(), At::context(press.position), window, cx);
        },
    );
    let asked = cx.listener(move |view: &mut Email, _: &(), window, cx| {
        view.opens_menu(of.clone(), At::Row, window, cx);
    });
    let waits = shown.opened == Some(At::Row);
    row.when(!look.ladder.touch, |row| {
        row.on_mouse_down(MouseButton::Right, press)
    })
    .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
        asked(&(), window, app)
    })
    .when(waits, |row| row.child(says_where(cx)))
}

/// Tells the menu that waits for it where the control it opens under stands.
pub(super) fn says_where(cx: Cx) -> impl IntoElement + use<> {
    let placed = cx.listener(|view: &mut Email, bounds: &Bounds<Pixels>, window, cx| {
        view.places_menu(*bounds, window, cx);
    });
    design::lies("email-menu-anchor").on_bounds(placed)
}

fn head(look: &Look, cx: Cx) -> Div {
    let title = design::heading("email-inboxes", say!(inboxes), 1, &look.theme);
    super::list::head_box(look)
        .child(div().flex_1().min_w_0().child(title))
        .child(closes(look, cx))
}

fn closes(look: &Look, cx: Cx) -> AnyElement {
    let close = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        view.show_inboxes(false, window, cx);
    });
    icon_button("email-inboxes-close", "x", say!(close_inboxes), look, close).into_any_element()
}

fn finds(view: &Email, look: &Look, cx: Cx) -> Div {
    let changed = cx.listener(|view: &mut Email, _: &view::wire::TextChange, _, cx| {
        view.finds_address(cx);
    });
    let submit = cx.listener(|_: &mut Email, _: &(), window, _| window.focus(ROWS));
    let input = Input::new(FIND, &view.pane.finds, say!(find_address))
        .placeholder(say!(find_address))
        .on_change(changed)
        .on_submit(submit);
    let field = design::field(input, &look.ladder, &look.theme).lead("search");
    div()
        .flex_none()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(field)
}

fn over_some(said: &'static str, at: usize, look: &Look) -> Stateful<Div> {
    let id = SharedString::from(format!("email-inboxes-head-{at}"));
    design::section_head(id, said, &look.ladder, &look.theme).flex_none()
}

fn tree(view: &Email, lines: &[Line], look: &Look, cx: Cx) -> Stateful<Div> {
    let picks: Rc<[Pick]> = lines
        .iter()
        .filter_map(|line| match line {
            Line::Pick(pick) => Some(pick.clone()),
            _ => None,
        })
        .collect();
    let rows: Rc<[String]> = picks.iter().filter_map(Pick::carried).cloned().collect();
    let at = view.pane_at(&picks);
    let (moved, pressed) = (picks.clone(), picks.clone());
    let list = design::composite(ROWS, Role::Tree, say!(inboxes))
        .active(at, picks.len())
        .on_move(cx.processor(move |view: &mut Email, index: usize, _, cx| {
            if let Some(pick) = moved.get(index) {
                view.pick_in_pane(pick.clone(), cx);
            }
        }))
        .on_press(
            cx.listener(move |view: &mut Email, press: &design::Press, window, cx| {
                if let Some(pick) = pressed.get(press.index) {
                    view.press_in_pane(pick.clone(), window, cx);
                }
            }),
        )
        .first(
            cx.processor(|view: &mut Email, event: KeyDownEvent, window, cx| {
                view.pane_key(&event, window, cx)
            }),
        );
    let ground = match look.alone {
        true => look.theme.background,
        false => look.theme.sidebar,
    };
    let mut carried = design::CarriedRows::new(view, rows, ground, &look.theme);
    let mut index = 0;
    for (place, drawn) in lines.iter().enumerate() {
        match drawn {
            Line::Head(said) => carried.child(over_some(said, place, look)),
            Line::Pick(pick) => {
                let is_active = index == at;
                let is_picked = is_active && view.pane.picked.is_some();
                let shown = shown(view, pick, (is_picked, is_active), look);
                index += 1;
                let look = *look;
                match pick.carried() {
                    Some(address) => {
                        carried.row(address, &row_id(pick), shown, cx, move |_, shown, cx| {
                            line(shown, &look, cx)
                        });
                    }
                    None => carried.child(line(&shown, &look, cx)),
                }
            }
            Line::Reading => carried.child(
                coming("email-names-reading", look)
                    .names(design::Lead::Nothing, 3)
                    .build(),
            ),
            Line::NoneYet(ending) => {
                let hint = quiet(words::no_names_hint(ending), look);
                let hint = hint.pl(LEAD).pr(design::space::BLOCK).py(design::space::XS);
                carried.child(hint);
            }
            Line::Refused(ending, refusal) => {
                let ending = *ending;
                let again = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
                    view.more_names(ending, cx);
                });
                let what = say!(these_addresses_did_not_read);
                carried.child(refused("email-names", what, refusal, look, again));
            }
        }
    }
    carried.on(list.build().flex().flex_col(), look.ladder.touch, cx)
}

/// The way to every address of the network, for whoever may say something about them.
fn foot(view: &Email, look: &Look, cx: Cx) -> Option<Stateful<Div>> {
    let Look { ladder, theme, .. } = look;
    let manage = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
        view.go(Route::Manage, cx);
    });
    let row = design::row("email-manage", ladder, theme);
    let row = design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(say!(manage_addresses))
        .focusable()
        .on_click(manage)
        .flex_none()
        .border_t_1()
        .border_color(theme.border)
        .child(design::icon("settings", ladder.icon_row).text_color(theme.muted))
        .child(design::row_title(say!(manage_addresses), ladder, theme).flex_1())
        .child(design::chevron(ladder, theme));
    view.owns().then_some(row)
}

pub(super) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let lines = view.pane_lines();
    let is_read = !view.shared.loading();
    let held = match (is_read, lines.is_empty()) {
        (false, _) => coming("email-inboxes-reading", look)
            .rows(design::Lead::Icon, design::placeholder::ROWS)
            .build()
            .into_any_element(),
        (true, true) => quiet(say!(no_address_matches), look)
            .id("email-no-address-matches")
            .px(design::space::BLOCK)
            .into_any_element(),
        (true, false) => tree(view, &lines, look, cx).into_any_element(),
    };
    let rows = div()
        .id("email-inboxes-scrolled")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(held);
    let rows = design::carried_within(view, rows, cx).flex_1();
    div()
        .id("email-inboxes-pane")
        .size_full()
        .flex()
        .flex_col()
        .children((!look.alone).then(|| head(look, cx)))
        .child(finds(view, look, cx))
        .child(rows)
        .child(design::carried_said(view, cx))
        .children(foot(view, look, cx))
        .into_any_element()
}

fn does_said(does: Does) -> (&'static str, &'static str, &'static str) {
    match does {
        Does::Pin => ("pin", say!(pin_to_top), "pin"),
        Does::Unpin => ("unpin", say!(unpin), "pin-off"),
        Does::Move(design::Way::Up) => ("up", say!(move_up), "arrow-up"),
        Does::Move(design::Way::Down) => ("down", say!(move_down), "arrow-down"),
        Does::Details => ("details", say!(address_details), "info"),
    }
}

fn popup(view: &Email, menu: &Menu, look: &Look, cx: Cx) -> Option<design::Menu> {
    let Look { ladder, theme, .. } = look;
    let At::Placed(at) = menu.at else {
        return None;
    };
    let moved = cx.processor(|view: &mut Email, to: usize, _, cx| view.moves_in_menu(to, cx));
    let popup = design::menu(MENU, menu_said(menu), at, theme);
    let popup = popup.active(menu.active).on_move(moved);
    let items: Vec<design::MenuItem> = match &menu.of {
        Of::Inbox { address, .. } => {
            let offers = view.offers(address).into_iter();
            let items = offers.map(|does| {
                let (id, said, glyph) = does_said(does);
                let run = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
                    view.does(does, window, cx);
                });
                let id = format!("{MENU}/{id}");
                design::menu_item(id, said, ladder, theme, run).icon(glyph)
            });
            items.collect()
        }
        Of::From => {
            let from = view.writes_from().into_iter();
            let items = from.map(|from| {
                let mailbox = from.id;
                let run = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
                    view.write_from(mailbox, cx);
                });
                let id = format!("{MENU}/{mailbox}");
                design::menu_item(id, from.address.clone(), ladder, theme, run)
            });
            items.collect()
        }
    };
    Some(items.into_iter().fold(popup, design::Menu::item))
}

fn menu_said(menu: &Menu) -> String {
    match &menu.of {
        Of::Inbox { address, .. } => words::more_about(address),
        Of::From => say!(from).to_owned(),
    }
}

/// The screen, under the menu that is open.
pub(super) fn under_the_menu(view: &Email, screen: Div, look: &Look, cx: Cx) -> AnyElement {
    let menu = view.menu.as_ref();
    let said = menu.map_or_else(String::new, menu_said);
    let popup = menu.and_then(|menu| popup(view, menu, look, cx));
    let close = cx.listener(|view: &mut Email, _: &(), window, cx| view.closes_menu(window, cx));
    modal_overlay("email-menu-over", said, screen, popup)
        .on_dismiss(close)
        .into_any_element()
}

/// The control that says which address a new letter goes out from, and has it go out from another.
pub(super) fn from(view: &Email, address: &str, look: &Look, cx: Cx) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let goes_out = quiet(words::from_whom(address), look).min_w_0().truncate();
    if view.writes_from().len() < 2 {
        return goes_out.into_any_element();
    }
    let menu = view.menu.as_ref().filter(|menu| menu.of == Of::From);
    let waits = menu.is_some_and(|menu| !matches!(menu.at, At::Placed(_)));
    let open = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        let at = match window.touch() {
            true => At::Row,
            false => At::Button,
        };
        view.opens_menu(Of::From, at, window, cx);
    });
    let row = div()
        .id(FROM)
        .role(Role::Button)
        .aria_label(words::from_whom(address))
        .aria_expanded(menu.is_some())
        .focusable()
        .on_click(open)
        .relative()
        .self_start()
        .max_w_full()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(goes_out)
        .child(design::icon("chevron-down", ladder.icon_row).text_color(theme.muted));
    design::pressed(row, ladder)
        .when(waits, |row| row.child(says_where(cx)))
        .into_any_element()
}
