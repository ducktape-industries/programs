//! What a room's details offer for its notices, alike on the desktop's pane and the phone's page:
//! the reader's own radio group, then a row for each agent they manage (and one for all of them)
//! whose button names its choice and opens the four, a menu at it or, under a finger, a sheet.
use view::accesskit::HasPopup;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::choices::Choice;
use crate::{Chat, DetailsSheet, NoticesMenu, words};

pub(crate) const OFFERED: &[Choice] = &[Choice::All, Choice::Mentions, Choice::Off];

pub(crate) const MENU: &str = "chat-notices-menu";

fn offered(dm: bool) -> &'static [Choice] {
    const DIRECT: &[Choice] = &[Choice::Mentions, Choice::Off];
    if dm { DIRECT } else { OFFERED }
}

pub(crate) fn choices(
    chat: &Chat,
    room: &str,
    dm: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let chosen = chat.choice(room).map(|choice| match choice {
        Choice::All if dm => Choice::Mentions,
        choice => choice,
    });
    let rows = offered(dm)
        .iter()
        .map(|&choice| (choice, words::choice(choice, dm)))
        .collect();
    let group = Group {
        id: "chat-details-notices".into(),
        label: words::NOTIFICATIONS.into(),
        rows,
        chosen,
        at: chat.details.as_ref().and_then(|details| details.notices_at),
        writes: chat.holds_account() && chat.session.connected,
    };
    radios(group, cx, theme, ladder)
}

/// Whether all that stands over the rest of a room's details is known, or will not be, since the
/// rest would move down as it came: the offer to seal the room, who reads what is encrypted with an
/// agent, what the reader hears, and their agents, what each hears and what each is called.
pub(crate) fn stand_still(chat: &Chat, dm: bool) -> bool {
    let details = chat.details.as_ref();
    let is_offer_coming = details.is_some_and(|details| details.sealable.is_loading());
    if is_offer_coming | !chat.is_talk_read() {
        return false;
    }
    if !chat.holds_account() {
        return true;
    }
    let is_read = chat.choice(&chat.room_id()).is_some();
    let is_chosen = is_read || chat.choices.failed().is_some();
    if dm || !is_chosen {
        return is_chosen;
    }
    let is_refused = chat.managed.failed().is_some()
        || chat.managed_choices.failed().is_some()
        || chat.accounts.refused().is_some();
    let is_named = |(account, _): &(u64, Choice)| !name_of(chat, *account).is_empty();
    let chosen = chat.managed_choices.ready();
    is_refused || chosen.is_some_and(|chosen| chosen.iter().all(is_named))
}

pub(crate) fn agents(
    chat: &Chat,
    dm: bool,
    phone: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let Some(chosen) = chat.managed_choices.ready().filter(|_| !dm) else {
        return Vec::new();
    };
    let writes = chat.holds_account() && chat.session.connected;
    let mut rows = Vec::new();
    if chosen.len() > 1 {
        let all = Agent {
            whose: None,
            name: words::ALL_AGENTS.to_owned(),
            choice: chat.agents_choice(None),
        };
        rows.push(agent_row(chat, all, writes, phone, cx, theme, ladder));
    }
    for (account, _) in chosen {
        let agent = Agent {
            whose: Some(*account),
            name: name_of(chat, *account),
            choice: chat.agents_choice(Some(*account)),
        };
        rows.push(agent_row(chat, agent, writes, phone, cx, theme, ladder));
    }
    rows
}

struct Agent {
    whose: Option<u64>,
    name: String,
    choice: Option<Choice>,
}

fn agent_row(
    chat: &Chat,
    agent: Agent,
    writes: bool,
    phone: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Agent {
        whose,
        name,
        choice,
    } = agent;
    let said = choice.map_or(words::MIXED.said(), |choice| {
        words::managed_choice(choice).0
    });
    let menu = chat
        .notices_menu
        .as_ref()
        .filter(|menu| menu.whose == whose);
    let open = menu.is_some();
    let waits = menu.is_some_and(|menu| menu.at.is_none());
    let press = cx.listener(move |chat, _: &ClickEvent, _window, cx| match phone {
        true => {
            chat.open_details_sheet(DetailsSheet::Notices(whose));
            cx.notify();
        }
        false => chat.open_notices_menu(whose, cx),
    });
    let placed = cx.listener(|chat, bounds: &Bounds<Pixels>, window, cx| {
        chat.place_notices_menu(*bounds, window, cx)
    });
    let button = div()
        .id(pick_id(whose))
        .when(!ladder.narrow, |button| {
            button.flex_none().whitespace_nowrap()
        })
        .flex()
        .items_center()
        .gap(design::space::XS)
        .map(|button| design::tall(button, ladder.control, ladder))
        .px(design::space::SM)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_type(ladder.secondary)
        .role(Role::Button)
        .aria_has_popup(match phone {
            true => HasPopup::Dialog,
            false => HasPopup::Menu,
        })
        .aria_label(format!("{}: {said}", heard(chat, whose)))
        .aria_expanded(open)
        .focusable()
        .child(said)
        .child(design::icon("chevron-down", ladder.icon).text_color(theme.muted))
        .map(|button| match writes {
            true => design::pressed(button.on_click(press), ladder),
            false => button.aria_disabled(true),
        })
        .when(waits, |button| {
            button.relative().child(
                sensor("chat-notices-menu-anchor", div().size_full())
                    .absolute()
                    .inset_0()
                    .on_bounds(placed),
            )
        });
    design::row(row_id(whose), ladder, theme)
        .child(design::row_words(design::row_title(name, ladder, theme)))
        .child(button)
        .into_any_element()
}

pub(crate) fn heard(chat: &Chat, whose: Option<u64>) -> String {
    match whose {
        Some(account) => words::managed_notices(&name_of(chat, account)),
        None => words::ALL_AGENTS_HEAR.to_owned(),
    }
}

fn name_of(chat: &Chat, account: u64) -> String {
    chat.names()
        .member(&chat_contract::Principal::Account(account))
}

fn row_id(whose: Option<u64>) -> String {
    match whose {
        Some(account) => format!("chat-details-agent-{account}"),
        None => "chat-details-agents-all".to_owned(),
    }
}

pub(crate) fn pick_id(whose: Option<u64>) -> String {
    format!("{}-pick", row_id(whose))
}

pub(crate) fn over(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = chat
        .notices_menu
        .as_ref()
        .filter(|_| chat.details.is_some())
        .and_then(|menu| popup(chat, menu, cx, theme, ladder));
    let close = cx.listener(|chat, _: &(), window, cx| chat.close_notices_menu(window, cx));
    modal_overlay(
        "chat-notices-menu-overlay",
        words::AGENTS_NOTICES,
        screen,
        menu,
    )
    .on_dismiss(close)
    .into_any_element()
}

fn popup(
    chat: &Chat,
    menu: &NoticesMenu,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Menu> {
    let (whose, at) = (menu.whose, menu.at?);
    let held = chat.agents_choice(whose);
    let moved = cx.processor(|chat, index: usize, _, cx| chat.move_in_notices_menu(index, cx));
    let popup = design::menu(MENU, heard(chat, whose), at, theme)
        .active(menu.active)
        .on_move(moved);
    let popup = OFFERED.iter().fold(popup, |popup, &choice| {
        let pick = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.pick_in_notices_menu(whose, choice, window, cx)
        });
        let id = format!("{MENU}/{}", slug(choice));
        let item = design::menu_item(id, words::managed_choice(choice).0, ladder, theme, pick);
        popup.item(item.picked(held == Some(choice)))
    });
    Some(popup)
}

pub(crate) fn sheet_rows(
    chat: &Chat,
    whose: Option<u64>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let held = chat.agents_choice(whose);
    OFFERED
        .iter()
        .map(|&choice| {
            let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.close_details_sheet();
                chat.choose_for_agents(whose, choice, cx);
            });
            let (label, about) = words::managed_choice(choice);
            let id = format!("chat-details-notices-sheet/{}", slug(choice));
            let row = design::sheet_row(id, label, ladder, theme, pick).about(about);
            match held == Some(choice) {
                true => {
                    let heard = words::held_choice(label, about);
                    row.icon("check").named(heard).into_any_element()
                }
                false => row.into_any_element(),
            }
        })
        .collect()
}

struct Group {
    id: String,
    label: String,
    rows: Vec<(Choice, (&'static str, &'static str))>,
    chosen: Option<Choice>,
    at: Option<usize>,
    writes: bool,
}

fn radios(group: Group, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let Group {
        id,
        label,
        rows,
        chosen,
        at,
        writes,
    } = group;
    let offered: Vec<Choice> = rows.iter().map(|(choice, _)| *choice).collect();
    let at = at
        .or_else(|| offered.iter().position(|choice| Some(*choice) == chosen))
        .unwrap_or_default()
        .min(offered.len() - 1);
    let count = offered.len();
    let radios = design::composite(id.clone(), Role::RadioGroup, label)
        .active(at, count)
        .wrap()
        .on_move(cx.processor(move |chat, index: usize, _, cx| {
            chat.step_notices(index, cx);
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            if writes && let Some(choice) = offered.get(press.index) {
                chat.choose_notices(*choice, cx);
            }
        }));
    let items = radios.items();
    let mut radios = radios
        .build()
        .flex()
        .flex_col()
        .when(!ladder.touch, |rows| rows.mx(-design::space::BLOCK));
    for (index, (choice, (label, about))) in rows.into_iter().enumerate() {
        let on = chosen == Some(choice);
        let row = design::row(format!("{id}-{}", slug(choice)), ladder, theme)
            .min_h(ladder.row_tall)
            .child(
                design::row_words(design::row_title(label, ladder, theme)).child(
                    div()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(about),
                ),
            )
            .child(design::radio(on, theme))
            .aria_toggled(on.into());
        let row = match writes {
            true => {
                let row = design::pressed(row, ladder);
                items.item(index, row, Role::RadioButton)
            }
            false => items.placed(index, row.aria_disabled(true), Role::RadioButton),
        };
        radios = radios.child(row);
    }
    radios
}

fn slug(choice: Choice) -> &'static str {
    match choice {
        Choice::All => "all",
        Choice::Mentions => "mentions",
        Choice::Off => "off",
    }
}
