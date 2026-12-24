//! The desktop's dialogs: creating a channel, and New message, whom a
//! direct message goes to.

use view::prelude::*;
use view::{Div, Stateful};

use crate::room_list::DmChoice;
use crate::words;
use crate::{ChannelCreate, Chat};
use view::design::Ladder;

pub(crate) const CARD_MAX_WIDTH: f32 = 480.;

pub(crate) const INSET: Pixels = px(24.);

pub(crate) fn within(card: Stateful<Div>) -> impl IntoElement {
    fitted(card, |size, style| style.max_h(size.height - INSET * 2.))
}
pub(crate) const DM_PICK_FIELD: &str = "chat-dm-pick-search";
pub(crate) const INVITE_FIELD: &str = "chat-create-invite";

pub fn channel_create(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let create = chat.create.as_ref()?;
    let busy = create.busy;
    let can_submit = !busy && chat.session.connected && chat.holds_account();
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.create = None;
        cx.notify();
    });
    let submit = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.create_channel(cx)
    });
    let card = div()
        .id("chat-create-card")
        .max_w(px(CARD_MAX_WIDTH))
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .child(
            div()
                .text_size(design::text::TITLE)
                .child("Create a channel"),
        )
        .child(caption("Channel name", theme))
        .child(name_field(create, can_submit, cx, theme))
        .children(notes(chat, create, theme))
        .child(caption(words::INVITE_PEOPLE, theme))
        .child(invites(
            chat,
            create,
            invite_input(create)
                .h(design::size::CONTROL)
                .px_2()
                .py_1()
                .border_1()
                .border_color(theme.border_strong)
                .bg(theme.surface)
                .into_any_element(),
            cx,
            theme,
            ladder,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(members_only(create, cx, theme, ladder))
                .child(div().flex_1())
                .child(
                    design::button("chat-create-cancel", words::CANCEL, ladder, theme, cancel)
                        .enabled(!busy),
                )
                .child(
                    design::button(
                        "chat-create-submit",
                        "Create channel",
                        ladder,
                        theme,
                        submit,
                    )
                    .kind(design::Kind::Primary)
                    .enabled(can_submit),
                ),
        );
    Some(card.into_any_element())
}

pub(crate) fn invite_input(create: &ChannelCreate) -> Input {
    Input::new(INVITE_FIELD, &create.invite_query, words::INVITE_PEOPLE)
        .placeholder(words::SEARCH_PEOPLE)
        .disabled(create.busy)
}

pub(crate) fn invites(
    chat: &Chat,
    create: &ChannelCreate,
    field: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let mut invited = Vec::new();
    for peer in &create.invited {
        let name = chat.names().spoken(peer);
        let gone = peer.clone();
        let remove = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            if let Some(create) = &mut chat.create {
                create.invited.retain(|peer| peer != &gone);
            }
            cx.notify();
        });
        let id = format!("chat-create-invited-{}", crate::names::peer_key(peer));
        let chosen = design::button(id, name, ladder, theme, remove)
            .selected(true)
            .enabled(!create.busy);
        invited.push(chosen.into_any_element());
    }
    let query = create.invite_query.text();
    let matched = match query.trim().is_empty() {
        true => Vec::new(),
        false => chat.dm_choices(&query),
    };
    let mut offers = Vec::new();
    for choice in matched {
        if create.invited.contains(&choice.peer) {
            continue;
        }
        let id = format!(
            "chat-create-invite-{}",
            crate::names::peer_key(&choice.peer)
        );
        let peer = choice.peer;
        let add = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            if let Some(create) = &mut chat.create {
                if !create.invited.contains(&peer) {
                    create.invited.push(peer.clone());
                }
                create.invite_query.reset("");
            }
            cx.notify();
        });
        let offer = design::button(id, choice.name, ladder, theme, add).enabled(!create.busy);
        offers.push(offer.into_any_element());
    }
    let chosen = (!invited.is_empty()).then(|| div().flex().flex_wrap().gap_1().children(invited));
    let offered = (!offers.is_empty()).then(|| {
        div()
            .id("chat-create-invite-offers")
            .max_h(px(OFFERS_TALLEST))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(offers)
            .children(more_people(chat, cx, theme, ladder))
    });
    div()
        .id("chat-create-invites")
        .flex()
        .flex_col()
        .gap_2()
        .children(chosen)
        .child(field)
        .children(offered)
        .into_any_element()
}

const OFFERS_TALLEST: f32 = 160.;

fn caption(text: &'static str, theme: &Theme) -> impl IntoElement {
    div()
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text)
}

fn name_field(
    create: &ChannelCreate,
    can_submit: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Input {
    let name = Input::new("chat-create-name", &create.name, "Name the new channel")
        .placeholder("Channel name");
    form_field(name, create, can_submit, cx, theme)
}

fn form_field(
    input: Input,
    create: &ChannelCreate,
    can_submit: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Input {
    let input = input
        .h(design::size::CONTROL)
        .px_2()
        .py_1()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface)
        .disabled(create.busy);
    match can_submit {
        true => input.on_submit(cx.listener(|chat, _: &(), _window, cx| {
            cx.notify();
            chat.create_channel(cx)
        })),
        false => input,
    }
}

fn members_only(
    create: &ChannelCreate,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let toggle = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        if let Some(create) = &mut chat.create {
            create.members_only = !create.members_only;
        }
        cx.notify();
    });
    design::button(
        "chat-create-members",
        words::MEMBERS_ONLY,
        ladder,
        theme,
        toggle,
    )
    .selected(create.members_only)
    .enabled(!create.busy)
    .into_any_element()
}

fn notes(chat: &Chat, create: &ChannelCreate, theme: &Theme) -> Vec<AnyElement> {
    let note = |text: String, color| {
        div()
            .text_size(design::text::SECONDARY)
            .text_color(color)
            .child(text)
            .into_any_element()
    };
    let mut notes = Vec::new();
    if !create.error.is_empty() {
        notes.push(note(create.error.clone(), theme.danger));
    }
    if !chat.holds_account() {
        let why = words::CREATE_NEEDS_ACCOUNT.to_owned();
        notes.push(note(why, theme.muted));
    }
    notes
}

pub fn dm_pick(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let pick = chat.dm_pick.as_ref()?;
    let choices = chat.dm_choices(&pick.query.text());
    let at = pick
        .cursor()
        .and_then(|peer| choices.iter().position(|choice| choice.peer == peer))
        .unwrap_or(0);
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.open_first_dm(cx)
    });
    let cancel = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.dm_pick = None;
        cx.notify();
    });
    let field = Input::new(DM_PICK_FIELD, &pick.query, words::FIND_SOMEONE)
        .h(design::size::CONTROL)
        .px_2()
        .py_1()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.surface)
        .placeholder(words::SEARCH_PEOPLE)
        .on_submit(submit);
    let card = div()
        .id("chat-dm-pick-card")
        .w_full()
        .max_w(px(CARD_MAX_WIDTH))
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg()
        .child(
            div()
                .text_size(design::text::TITLE)
                .child(words::NEW_MESSAGE),
        )
        .child(field)
        .child(choices_list(chat, &choices, at, cx, theme, ladder))
        .child(div().flex().child(div().flex_1()).child(design::button(
            "chat-dm-pick-cancel",
            words::CANCEL,
            ladder,
            theme,
            cancel,
        )));
    Some(within(card).into_any_element())
}

fn choices_list(
    chat: &Chat,
    choices: &[DmChoice],
    at: usize,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let note = |id: &'static str, text: String| {
        div()
            .id(id)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    if !chat.holds_account() {
        return note(
            "chat-dm-pick-no-account",
            words::DM_NEEDS_ACCOUNT.to_owned(),
        );
    }
    if let Some(refusal) = chat.people.refused() {
        return note(
            "chat-dm-pick-unread",
            words::unreadable_names(&design::sentence(refusal)),
        );
    }
    if chat.people.is_loading() {
        return design::waiting("chat-dm-pick-loading", words::LOADING_PEOPLE, theme)
            .into_any_element();
    }
    if choices.is_empty() {
        return note("chat-dm-pick-none", words::NO_ONE_MATCHES.to_owned());
    }
    let peers: Vec<chat_contract::Principal> =
        choices.iter().map(|choice| choice.peer.clone()).collect();
    let walked = peers.clone();
    let list = design::composite("chat-dm-pick-list", Role::ListBox, words::NEW_MESSAGE)
        .active(at, peers.len())
        .on_move(cx.processor(move |chat, index: usize, _, cx| {
            if let Some(pick) = &mut chat.dm_pick {
                pick.point(walked.get(index));
            }
            cx.notify();
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            let Some(peer) = peers.get(press.index).cloned() else {
                return;
            };
            cx.notify();
            chat.open_dm(peer, cx)
        }));
    let items = list.items();
    let list = list
        .build()
        .flex()
        .flex_col()
        .gap_1()
        .children(choices.iter().enumerate().map(|(index, choice)| {
            let wearer = chat.faces().by(&choice.peer, cx);
            choice_row(choice, (index, index == at), &items, wearer, theme, ladder)
        }));
    div()
        .id("chat-dm-pick-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(list)
        .children(more_people(chat, cx, theme, ladder))
        .into_any_element()
}

pub(crate) fn more_people(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let press = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.show_more_people(cx));
    let more = || {
        design::button("chat-people-more", words::MORE_PEOPLE, ladder, theme, press)
            .into_any_element()
    };
    chat.people.goes_on().then(more)
}

fn choice_row(
    choice: &DmChoice,
    (index, active): (usize, bool),
    items: &design::Items,
    wearer: view::faces::Wearer,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let peer = choice.peer.clone();
    let id = format!("chat-dm-pick-{}", crate::names::peer_key(&peer));
    let handle = crate::names::unnamed(&peer);
    let row = div()
        .id(id.clone())
        .flex()
        .items_center()
        .gap_2()
        .min_h(design::size::CONTROL)
        .px_1()
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_raised))
        .when(active, |row| row.bg(theme.surface_raised))
        .aria_label(choice.name.clone())
        .when(choice.agent, |row| row.aria_description(words::AGENT))
        .aria_selected(active)
        .child(design::face(wearer, design::size::AVATAR_LG, theme).id(format!("{id}-avatar")))
        .child(div().flex_1().truncate().child(choice.name.clone()))
        .when(choice.agent, |row| {
            row.child(super::badge(
                format!("{id}-agent"),
                words::AGENT,
                ladder,
                theme.agent,
                theme.agent_soft,
            ))
        })
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(handle),
        );
    items
        .item(index, row, Role::ListBoxOption)
        .into_any_element()
}
