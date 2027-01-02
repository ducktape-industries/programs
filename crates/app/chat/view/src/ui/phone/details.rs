//! A room's details (Expo `app/(tabs)/chat/[channel]/details.tsx`, board 53): a channel's facts, who
//! can edit it, its members and, for whoever may change it, membership, rename and archive sheets;
//! a direct room's person, their profile one step in; and either room's notifications.
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, quiet};
use crate::ChannelInfo;
use crate::members::{Line, Seatable};
use crate::ui::{Sides, sealing};
use crate::words;
use crate::{Chat, Details, DetailsSheet, Press, Room};
use chat_contract::Principal;
use view::FontWeight;
use view::accounts::Names;
use view::design::Ladder;

pub(super) fn screen(
    chat: &Chat,
    room: &Room,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dm = chat_contract::is_direct(&room.id);
    let title = match dm {
        true => words::CONVERSATION_DETAILS,
        false => words::CHANNEL_DETAILS,
    };
    let page = design::page(
        "chat-details-page",
        title,
        design::Nav::back(chat.pages(cx).depth(), back),
        ladder,
        theme,
    );
    if chat.is_unheld(&room.id) {
        let page = match chat.dm_pair() {
            Some(_) => page.caption(chat.room_name(&room.id)),
            None => page,
        };
        let said = words::unheld(dm);
        return page
            .children(person(chat, cx, theme, ladder))
            .child(quiet("chat-details-unheld", said, theme, ladder))
            .into_any_element();
    }
    let (Some(info), true) = (chat.info(&room.id), chat.details.is_some()) else {
        let said = words::LOADING_CHANNEL;
        let coming = design::coming("chat-details-loading", said, ladder, theme);
        let coming = coming.head(design::Lead::Nothing);
        let coming = coming.names(design::Lead::Face, design::placeholder::PAGE);
        return page.child(coming.build()).into_any_element();
    };
    let seats = chat.details.as_ref().and_then(|it| it.seats.as_ref());
    let body = seats.map(|seats| {
        let (of_theme, of_ladder) = (*theme, *ladder);
        let line = cx.processor(move |chat: &mut Chat, index: usize, _, cx| {
            details_line(chat, index, cx, &of_theme, &of_ladder)
        });
        list("chat-details-scroll", seats.lines.clone(), line)
            .flex_1()
            .min_h(px(0.))
    });
    let caption = match dm {
        true => chat.room_name(&room.id),
        false => format!("#{}", info.channel.name),
    };
    page.caption(caption)
        .children(parts::room_notice(chat, cx, theme, ladder))
        .children(body)
        .into_any_element()
}

fn details_line(
    chat: &Chat,
    index: usize,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (Some(room), Some(info)) = (chat.room.as_ref(), chat.room_info()) else {
        return div().into_any_element();
    };
    let Some(seats) = chat.details.as_ref().and_then(|it| it.seats.as_ref()) else {
        return div().into_any_element();
    };
    let dm = chat_contract::is_direct(&room.id);
    let coming = |id: &'static str, said: view::Words| design::coming(id, said, ladder, theme);
    if !crate::ui::notices::stand_still(chat, dm) {
        return match seats.line(index) {
            Line::Head => coming("chat-details-reading", words::READING_DETAILS)
                .head(design::Lead::Nothing)
                .names(design::Lead::Icon, design::placeholder::ROWS)
                .build()
                .into_any_element(),
            _ => div().into_any_element(),
        };
    }
    let reading_members = || {
        coming("chat-details-members-loading", words::READING_MEMBERS)
            .names(design::Lead::Face, design::placeholder::ROWS)
            .build()
            .into_any_element()
    };
    match seats.line(index) {
        Line::Head => details_head(chat, room, info, cx, theme, ladder),
        Line::Foot => details_foot(chat, room, info, cx, theme, ladder),
        _ if dm => div().into_any_element(),
        Line::Member(principal) => match chat.names().listed(&principal) {
            true => member_row(chat, info, principal, cx, theme, ladder),
            false => div().into_any_element(),
        },
        Line::More => design::reading("chat-details-more", words::READING_MEMBERS, theme)
            .px(design::space::BLOCK)
            .min_h(ladder.row)
            .into_any_element(),
        Line::Nobody => match (seats.failed(), seats.is_loading()) {
            (Some(refusal), _) => crate::members::unread(refusal, cx, theme, ladder),
            (None, true) => reading_members(),
            (None, false) => quiet("chat-details-no-members", words::NO_MEMBERS, theme, ladder)
                .into_any_element(),
        },
    }
}

fn details_head(
    chat: &Chat,
    room: &Room,
    info: &ChannelInfo,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dm = chat_contract::is_direct(&room.id);
    let agents = crate::ui::notices::agents(chat, dm, true, cx, theme, ladder);
    let agents_head = (!agents.is_empty()).then(|| {
        design::section_head(
            "chat-details-agents-head",
            words::AGENTS_NOTICES,
            ladder,
            theme,
        )
    });
    let about = div().w_full().flex().flex_col();
    let about = match dm {
        true => about
            .children(person(chat, cx, theme, ladder))
            .children(crate::ui::seal::readers(chat, cx, theme, ladder)),
        false => about
            .child(head(chat, info, theme, ladder))
            .children(crate::policies::room_row(chat, ladder, theme))
            .children(crate::ui::channel_meta::sections(chat, cx, theme, ladder)),
    };
    let seated = room.seated.ready().filter(|seated| **seated > 0);
    let members = (!dm).then(|| {
        design::section_head("chat-details-members-head", words::MEMBERS, ladder, theme)
            .children(seated.map(|seated| seated.to_string()))
    });
    let notices = chat.holds_account().then(|| {
        let head = words::NOTIFICATIONS;
        let head = design::section_head("chat-details-notices-head", head, ladder, theme);
        let choices = crate::ui::notices::choices(chat, &info.channel.id, dm, cx, theme, ladder);
        [head.into_any_element(), choices.into_any_element()]
    });
    about
        .children(notices.into_iter().flatten())
        .children(agents_head)
        .children(agents)
        .children(crate::ui::widget::section(chat, cx, theme, ladder))
        .children(members)
        .into_any_element()
}

fn details_foot(
    chat: &Chat,
    room: &Room,
    info: &ChannelInfo,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let foot = div().w_full().flex().flex_col();
    let foot = match chat_contract::is_direct(&room.id) {
        true => foot,
        false => foot
            .children(add_row(chat, cx, theme, ladder))
            .children(owner_actions(chat, info, cx, theme, ladder))
            .children(seal_row(chat, &room.id, cx, theme, ladder)),
    };
    foot.children(leave_row(chat, cx, theme, ladder))
        .into_any_element()
}

fn person(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let peer = (chat.my_account()).and_then(|me| crate::names::dm_peer_of(me, &chat.room_id()))?;
    let (name, _) = chat.dm_peer()?;
    let face = design::face(chat.faces().of(peer), ladder.avatar, theme);
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.open_link(peer.to_string(), cx);
    });
    Some(
        design::row("chat-details-profile", ladder, theme)
            .min_h(ladder.row_tall)
            .role(Role::Button)
            .aria_label(words::profile_of(&name))
            .focusable()
            .on_click(open)
            .child(design::lead(face))
            .child(
                design::row_words(design::row_title(name, ladder, theme))
                    .child(design::row_caption(say!(profile), ladder, theme)),
            )
            .child(design::chevron(ladder, theme))
            .into_any_element(),
    )
}

fn head(chat: &Chat, info: &ChannelInfo, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let channel = &info.channel;
    let policy = words::policy(channel);
    let owner = chat.names().member(&channel.owner);
    div()
        .id("chat-details-head")
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .p(design::space::BLOCK)
        .child(
            div()
                .text_type(ladder.heading)
                .font_weight(FontWeight::MEDIUM)
                .child(format!("#{}", channel.name)),
        )
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(say!(
                    policy_created_created_at_owner_owner,
                    policy,
                    created_at = design::day(channel.created_at),
                    owner
                )),
        )
}

fn add_row(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.may_add_members() {
        return None;
    }
    let add = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.open_details_sheet(DetailsSheet::Add);
        cx.notify();
    });
    let row = action_row("chat-details-add", "plus", theme, ladder)
        .on_click(add)
        .child(
            div()
                .flex_1()
                .text_type(ladder.body)
                .text_color(theme.muted)
                .child(say!(add_member_ellipsis)),
        )
        .when(chat.is_on_its_way(Press::Member), |row| sending(row, theme));
    Some(row.into_any_element())
}

fn member_id(principal: &Principal) -> String {
    format!(
        "chat-details-member-{}",
        mention_view::roster::mention_token(principal)
    )
}

fn member_row(
    chat: &Chat,
    info: &ChannelInfo,
    principal: Principal,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let me = chat.me();
    let name = chat.names().member(&principal);
    let changes = chat.may_change_room();
    let is_going = chat.is_leaving(&principal);
    let notes = [
        (principal == info.channel.owner).then_some(words::OWNER.said()),
        (Some(&principal) == me.as_ref()).then_some(words::YOU.said()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let agent = crate::names::agent(chat.names(), &principal);
    let spoken = chat.names().spoken(&principal);
    let heard = match notes.is_empty() {
        true => spoken,
        false => format!("{spoken}, {}", notes.replace(" · ", ", ")),
    };
    let account = match &principal {
        Principal::Account(account) => Some(*account),
        Principal::Root => None,
    };
    let id = member_id(&principal);
    let face = design::face(chat.faces().by(&principal), ladder.avatar, theme);
    design::row(id.clone(), ladder, theme)
        .when(!notes.is_empty(), |row| row.min_h(ladder.row_tall))
        .child(design::lead(face))
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .child(
                    design::one_line(div(), ladder)
                        .text_type(ladder.body)
                        .child(name),
                )
                .when(!notes.is_empty(), |words| {
                    words.child(design::row_caption(notes, ladder, theme))
                }),
        )
        .when(agent, |row| {
            row.child(design::badge(
                format!("{id}-agent"),
                words::AGENT,
                ladder,
                theme.highlight,
                theme.highlight_soft,
            ))
        })
        .when_some(account, |row, account| {
            row.role(Role::Button)
                .aria_label(heard)
                .when(agent, |row| row.aria_description(words::AGENT))
                .focusable()
                .on_click(cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                    match changes {
                        true => chat.open_details_sheet(DetailsSheet::Remove(account)),
                        false => chat.open_link(account.to_string(), cx),
                    }
                    cx.notify();
                }))
                .child(design::chevron(ladder, theme))
        })
        .when(is_going, |row| sending(row, theme))
        .into_any_element()
}

fn owner_actions(
    chat: &Chat,
    info: &ChannelInfo,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    if !chat.may_change_room() {
        return Vec::new();
    }
    let rename = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.open_details_sheet(DetailsSheet::Rename);
        cx.notify();
    });
    let archived = info.channel.archived;
    let archive = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.set_archived(!archived, cx);
    });
    let (icon, title, caption) = match archived {
        true => (
            "archive-restore",
            words::UNARCHIVE_CHANNEL,
            say!(it_takes_messages_again),
        ),
        false => (
            "archive",
            words::ARCHIVE_CHANNEL,
            say!(keeps_history_takes_no_new),
        ),
    };
    vec![
        design::section_head(
            "chat-details-owner-head",
            say!(channel_actions),
            ladder,
            theme,
        )
        .into_any_element(),
        action_row("chat-details-rename", "pencil", theme, ladder)
            .on_click(rename)
            .child(design::row_words(design::row_title(
                words::RENAME_CHANNEL,
                ladder,
                theme,
            )))
            .child(design::chevron(ladder, theme))
            .when(chat.is_on_its_way(Press::Rename), |row| sending(row, theme))
            .into_any_element(),
        action_row("chat-details-archive", icon, theme, ladder)
            .min_h(ladder.row_tall)
            .on_click(archive)
            .child(
                design::row_words(design::row_title(title, ladder, theme))
                    .child(design::row_caption(caption, ladder, theme)),
            )
            .when(chat.is_on_its_way(Press::Archive), |row| {
                sending(row, theme)
            })
            .into_any_element(),
    ]
}

fn seal_row(
    chat: &Chat,
    id: &str,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if chat.sealed(id) {
        let sealed =
            icon_row("chat-details-sealed", "lock", theme, ladder)
                .min_h(ladder.row_tall)
                .child(
                    design::row_words(design::row_title(words::SEALING, ladder, theme))
                        .child(whole(words::SEALED_GROUP, theme, ladder)),
                );
        return Some(sealed.into_any_element());
    }
    if !chat.sealable_group(id) {
        return None;
    }
    let ask = cx.listener(|chat, _: &ClickEvent, _window, cx| sealing::ask(chat, cx));
    let row = action_row("chat-details-seal", "lock", theme, ladder)
        .min_h(ladder.row_tall)
        .on_click(ask)
        .child(
            design::row_words(design::row_title(words::SEAL_CHANNEL, ladder, theme)).child(
                design::row_caption(words::SEAL_CHANNEL_BRIEF, ladder, theme),
            ),
        )
        .child(design::chevron(ladder, theme));
    Some(row.into_any_element())
}

fn whole(said: view::Words, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(said)
}

fn leave_row(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.joined_here() {
        return None;
    }
    let leave = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.join_room(false, cx)
    });
    let row = action_row("chat-details-leave", "log-out", theme, ladder)
        .on_click(leave)
        .child(design::row_words(design::row_title(
            words::LEAVE_CHANNEL,
            ladder,
            theme,
        )))
        .when(chat.waits_for_its_seat(&chat.room_id()), |row| {
            sending(row, theme)
        });
    Some(row.into_any_element())
}

fn sending(row: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    design::spinner_after(row.aria_busy(true), theme)
}

fn action_row(
    id: &'static str,
    icon: &'static str,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    icon_row(id, icon, theme, ladder)
        .role(Role::Button)
        .focusable()
}

fn icon_row(id: &'static str, icon: &'static str, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    design::row(id, ladder, theme).child(design::lead(
        design::icon(icon, ladder.icon_row).text_color(theme.muted),
    ))
}

pub(super) fn sheet(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let details = chat.details.as_ref()?;
    let which = details.sheet?;
    let names = chat.names();
    let (title, body) = match which {
        DetailsSheet::Add => (
            say!(add_a_member).to_owned(),
            add_body(chat, details, names, cx, theme, ladder),
        ),
        DetailsSheet::Rename => (
            words::RENAME_CHANNEL.to_owned(),
            rename_body(details, cx, theme, ladder),
        ),
        DetailsSheet::Notices(whose) => (
            crate::ui::notices::heard(chat, whose),
            crate::ui::notices::sheet_rows(chat, whose, cx, theme, ladder),
        ),
        DetailsSheet::Seal => {
            let body = div()
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(
                    div()
                        .text_type(ladder.body)
                        .child(words::SEAL_CHANNEL_CAPTION),
                )
                .child(sealing::slide(chat, cx, theme, ladder));
            (
                words::SEAL_CHANNEL.to_owned(),
                vec![body.into_any_element()],
            )
        }
        DetailsSheet::Remove(account) => {
            let remove = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.close_details_sheet();
                cx.notify();
                chat.unseat_member(Principal::Account(account), cx);
            });
            let row = design::sheet_row(
                "chat-details-remove",
                say!(remove_from_this_channel),
                ladder,
                theme,
                remove,
            )
            .icon("user-minus")
            .danger();
            let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.close_details_sheet();
                chat.open_link(account.to_string(), cx);
                cx.notify();
            });
            let profile = design::sheet_row(
                "chat-details-open-profile",
                words::OPEN_PROFILE,
                ladder,
                theme,
                open,
            )
            .icon("user");
            (
                names.spoken(&Principal::Account(account)),
                vec![profile.into_any_element(), row.into_any_element()],
            )
        }
    };
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_details_sheet();
        cx.notify();
    });
    let head = design::sheet_title("chat-details-sheet-head", title.clone(), ladder, theme);
    Some(
        design::sheet("chat-details-sheet", title, ladder, theme)
            .on_dismiss(close)
            .child(div().flex().flex_col().child(head).children(body))
            .into_any_element(),
    )
}

fn add_body(
    chat: &Chat,
    details: &Details,
    names: &Names,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let add = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.add_typed(cx);
    });
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.add_typed(cx);
    });
    let input = Input::new(
        "chat-details-add/account",
        &details.member_draft,
        words::NAME_OR_NUMBER,
    )
    .on_submit(submit);
    let field = design::field(input, ladder, theme).label(words::NAME_OR_NUMBER);
    let form = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(field)
        .child(
            design::button("chat-details-add/submit", say!(add), ladder, theme, add)
                .kind(design::Kind::Primary)
                .enabled(chat.typed_member().is_some()),
        );
    let more = crate::ui::dialogs::more_people(chat, Sides::Reached, cx, theme, ladder);
    let Seatable { accounts, nobody } = chat.seatable(details);
    let nobody =
        nobody.map(|said| quiet("chat-details-add/nobody", said, theme, ladder).into_any_element());
    let people = accounts.into_iter().map(|account| {
        let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.seat_member(Principal::Account(account), cx);
            chat.close_details_sheet();
        });
        let name = names.spoken(&Principal::Account(account));
        design::sheet_row(
            format!("chat-details-person-{account}"),
            name,
            ladder,
            theme,
            pick,
        )
        .hint(words::account(account))
        .into_any_element()
    });
    std::iter::once(form.into_any_element())
        .chain(people)
        .chain(nobody)
        .chain(more)
        .collect()
}

fn rename_body(
    details: &Details,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let rename = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.rename_from_sheet(cx)
    });
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.rename_from_sheet(cx)
    });
    let input =
        Input::new("chat-details-rename/name", &details.name_draft, words::NAME).on_submit(submit);
    vec![
        div()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .p(design::space::BLOCK)
            .child(design::field(input, ladder, theme).label(words::NAME))
            .child(
                design::button(
                    "chat-details-rename/submit",
                    words::RENAME,
                    ladder,
                    theme,
                    rename,
                )
                .kind(design::Kind::Primary)
                .enabled(details.is_renamed()),
            )
            .into_any_element(),
    ]
}
