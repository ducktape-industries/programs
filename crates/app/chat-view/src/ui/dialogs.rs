//! The desktop's dialogs, each the kit's sheet: creating a channel, and New message, whom a
//! direct message goes to.

use view::prelude::*;

use crate::room_list::DmChoice;
use crate::ui::Sides;
use crate::words;
use crate::{ChannelCreate, Chat, DmPick};
use view::accounts::Found;
use view::design::Ladder;

pub(crate) const DM_PICK_FIELD: &str = "chat-dm-pick-search";
pub(crate) const INVITE_FIELD: &str = "chat-create-invite";
pub(crate) const CREATE_NAME_FIELD: &str = "chat-create-name";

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
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.create = None;
        cx.notify();
    });
    let cancel = design::button("chat-create-cancel", words::CANCEL, ladder, theme, cancel)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let submit = design::button(
        "chat-create-submit",
        say!(create_channel),
        ladder,
        theme,
        submit,
    )
    .kind(design::Kind::Primary)
    .enabled(can_submit);
    let invited = design::field(invite_input(create), ladder, theme)
        .label(words::INVITE_PEOPLE)
        .into_any_element();
    let form = div()
        .id("chat-create-form")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(name_field(create, can_submit, cx, theme, ladder))
        .children(chat.nobody().map(|nobody| {
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(nobody.before(&words::TO_CREATE))
        }))
        .child(posting_policy(create, cx, theme, ladder))
        .child(invites(chat, create, invited, cx, theme, ladder))
        .child(design::form_verbs(cancel, submit));
    let card = div()
        .id("chat-create-card")
        .size_full()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "chat-create-head",
            say!(create_a_channel),
            ladder,
            theme,
        ))
        .child(form);
    let sheet = design::sheet("chat-create-sheet", say!(create_a_channel), ladder, theme);
    let sheet = match busy {
        true => sheet,
        false => sheet.on_dismiss(dismiss),
    };
    Some(sheet.child(card).into_any_element())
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
        let is_a_programs_own = chat.names().program(&choice.peer).is_some();
        if is_a_programs_own || create.invited.contains(&choice.peer) {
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
    let invited_or_found = match (query.trim().is_empty(), create.invited.as_slice()) {
        (true, []) => None,
        (true, invited) => {
            let names = invited.iter().map(|peer| chat.names().spoken(peer));
            Some(words::invited(&names.collect::<Vec<_>>()))
        }
        (false, _) => (chat.people.is_of(query.trim())).then(|| match offers.len() {
            0 => words::NO_ONE_MATCHES.to_owned(),
            count => words::matches(count),
        }),
    };
    let chosen = (!invited.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .gap(design::space::XXS)
            .children(invited)
    });
    let is_asked = !query.trim().is_empty();
    let more = more_people(chat, Sides::Kept, cx, theme, ladder).filter(|_| is_asked);
    let finds_nobody = is_asked & chat.people.is_of(query.trim());
    let nobody = (finds_nobody & offers.is_empty() & more.is_none()).then(|| {
        div()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(words::NO_ONE_MATCHES)
    });
    let offered = div()
        .flex_none()
        .flex()
        .flex_wrap()
        .gap(design::space::XXS)
        .children(offers);
    let found = is_asked.then(|| {
        div()
            .id("chat-create-invite-offers")
            .h(px(OFFERS_TALLEST))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(offered)
            .children(nobody)
            .children(more)
    });
    let matched = crate::heard::matched(chat, INVITE_FIELD, invited_or_found, cx);
    div()
        .id("chat-create-invites")
        .relative()
        .child(matched)
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(chosen)
        .child(field)
        .children(found)
        .into_any_element()
}

pub(crate) const OFFERS_TALLEST: f32 = 160.;

fn name_field(
    create: &ChannelCreate,
    can_submit: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let input =
        Input::new(CREATE_NAME_FIELD, &create.name, say!(name_new_channel)).disabled(create.busy);
    let input = match can_submit {
        true => input.on_submit(cx.listener(|chat, _: &(), _window, cx| {
            cx.notify();
            chat.create_channel(cx)
        })),
        false => input,
    };
    let problem = create.problem.as_ref().map(crate::Unmade::said);
    design::field(input, ladder, theme)
        .label(say!(channel_name))
        .when_some(problem, design::Field::problem)
        .into_element()
}

pub(crate) fn posting_policy(
    create: &ChannelCreate,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let pick = cx.processor(|chat, index: usize, _window, cx| {
        if let Some(create) = chat.create.as_mut().filter(|create| !create.busy) {
            create.members_only = index == 1;
            cx.notify();
        }
    });
    let choices = [
        (ElementId::from("chat-new-anyone"), say!(anyone).into()),
        (
            ElementId::from("chat-new-members-only"),
            say!(owner_and_members_only).into(),
        ),
    ];
    let readers = crate::sentences::new_channels_start_unsealed;
    let policy = design::segmented(
        "chat-new-policy",
        words::WHO_MAY_POST,
        ladder,
        theme,
        Some(usize::from(create.members_only)),
        choices,
        pick,
    )
    .aria_description(readers);
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::WHO_MAY_POST)
        .child(policy)
        .child(readers)
        .into_any_element()
}

pub fn dm_pick(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let pick = chat.dm_pick.as_ref()?;
    let listed = chat.dm_listed(&pick.query.text());
    let choices = listed.as_deref().unwrap_or_default();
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
    let field = design::field_box(
        Input::new(DM_PICK_FIELD, &pick.query, words::FIND_SOMEONE),
        ladder,
        theme,
    )
    .placeholder(words::SEARCH_PEOPLE)
    .on_submit(submit);
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.dm_pick = None;
        cx.notify();
    });
    let card = div()
        .id("chat-dm-pick-card")
        .size_full()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "chat-dm-pick-head",
            words::NEW_MESSAGE,
            ladder,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .relative()
                .child(first_of(chat, pick, choices, cx))
                .child(field)
                .child(as_tall_as(
                    pick,
                    &chat.people,
                    choices_list(chat, listed.as_deref(), at, cx, theme, ladder),
                ))
                .child(div().flex().justify_end().child(design::button(
                    "chat-dm-pick-cancel",
                    words::CANCEL,
                    ladder,
                    theme,
                    cancel,
                ))),
        );
    Some(
        design::sheet("chat-dm-pick-sheet", words::NEW_MESSAGE, ladder, theme)
            .on_dismiss(dismiss)
            .child(card)
            .into_any_element(),
    )
}

pub(crate) fn first_of(chat: &Chat, pick: &DmPick, choices: &[DmChoice], cx: &App) -> AnyElement {
    let query = pick.query.text();
    let is_asked = !query.trim().is_empty() && chat.people.is_of(query.trim());
    let said = is_asked.then(|| match choices.first() {
        Some(first) => words::first_match(&first.name, choices.len()),
        None => words::NO_ONE_MATCHES.to_owned(),
    });
    crate::heard::matched(chat, DM_PICK_FIELD, said, cx).into_any_element()
}

fn as_tall_as(pick: &DmPick, people: &Found, listed: AnyElement) -> AnyElement {
    let first_read = people.is_loading() && people.before().is_none();
    let needs_page = first_read || pick.needs_page;
    let (rows, more) = if needs_page {
        (pick.most.max(Found::PER_PAGE as usize), design::FURTHER.0)
    } else {
        (pick.most, 0.)
    };
    let row = design::size::CONTROL.0 + design::space::XXS.0;
    let tall = view::Rems(row * rows as f32 + more);
    let list = div().flex_1().min_w(px(0.)).min_h(px(0.));
    div()
        .flex_1()
        .min_h(px(0.))
        .overflow_hidden()
        .flex()
        .child(div().id("chat-dm-pick-room").flex_none().h(tall))
        .child(list.flex().flex_col().child(listed))
        .into_any_element()
}

fn people_coming(theme: &Theme, ladder: &Ladder) -> AnyElement {
    let reading = design::coming("chat-dm-pick-loading", words::LOADING_PEOPLE, ladder, theme);
    let reading = reading.names(design::Lead::Face, design::placeholder::PAGE);
    div()
        .id("chat-dm-pick-reading")
        .flex_1()
        .min_h(px(0.))
        .overflow_hidden()
        .child(reading.inset().build())
        .into_any_element()
}

fn choices_list(
    chat: &Chat,
    listed: Option<&[DmChoice]>,
    at: usize,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let note = |id: &'static str, text: String| {
        div()
            .id(id)
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    if let Some(nobody) = chat.nobody() {
        return note("chat-dm-pick-nobody", nobody.before(&words::TO_MESSAGE));
    }
    if chat.people.refused().is_some() {
        let refused = more_people(chat, Sides::Kept, cx, theme, ladder);
        return div().children(refused).into_any_element();
    }
    let Some(choices) = listed else {
        return people_coming(theme, ladder);
    };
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
    let items = list.items().goes_on(chat.people.goes_on());
    let list = list
        .build()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(choices.iter().enumerate().map(|(index, choice)| {
            let wearer = chat.faces().by(&choice.peer);
            choice_row(choice, (index, index == at), &items, wearer, theme, ladder)
        }));
    div()
        .id("chat-dm-pick-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(list)
        .children(more_people(chat, Sides::Kept, cx, theme, ladder))
        .into_any_element()
}

/// What stands under the people a text finds: the way to more of them, or why they did not come.
pub(crate) fn more_people(
    chat: &Chat,
    sides: Sides,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let press = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.show_more_people(cx));
    let (further, name) = (
        chat.people.further(),
        ("chat-people-more", say!(people_in_text)),
    );
    super::show_more(further, name, sides, ladder, theme, press).map(IntoElement::into_any_element)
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
        .gap(design::space::SM)
        .map(|row| design::wraps(row, ladder))
        .min_h(design::size::CONTROL)
        .px(design::space::XXS)
        .hover(|s| s.bg(theme.surface_raised))
        .when(active, |row| row.bg(theme.surface_raised))
        .aria_label(choice.name.clone())
        .when(choice.agent, |row| row.aria_description(words::AGENT))
        .aria_selected(active)
        .child(design::face(wearer, design::size::AVATAR_LG, theme).id(format!("{id}-avatar")))
        .child(design::one_line(design::beside(div()), ladder).child(choice.name.clone()))
        .when(choice.agent, |row| {
            row.child(super::badge(
                format!("{id}-agent"),
                words::AGENT,
                ladder,
                theme.highlight,
                theme.highlight_soft,
            ))
        })
        .child(
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(handle),
        );
    items
        .item(index, row, Role::ListBoxOption)
        .into_any_element()
}
