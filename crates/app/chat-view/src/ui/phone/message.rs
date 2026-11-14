//! Phone message rows: sender profile controls, blocks, reactions and threads.
//! A body tap stays in the room; a long press opens message actions.
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};
use view::{FontWeight, HighlightStyle, UnderlineStyle};

use super::parts::{HAIRLINE, face};
use super::rich;
use crate::asks::Shown;
use crate::message::{ChatMessage, SystemLine};
use crate::proposals::{Pressed, Read};
use crate::words;
use crate::{Chat, Control, Mode, Pane};
use chat::Reaction;
use view::design::Ladder;

const FADED: f32 = 0.5;
const CHIP_HEIGHT: Rems = design::rem(30.);
const CHIP_WIDTH: Rems = design::rem(40.);
const CHIP_EMOJI: design::Type = design::Type::lined(14., 18.);
const CHIP_PLUS: Rems = design::rem(14.);
const THREAD_BUTTON: Rems = design::rem(32.);
const THREAD_ICON: Rems = design::rem(16.);
const ACTIONS: i32 = 1;

pub(super) fn row(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    set: (usize, usize),
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (seq, rev) = (message.seq, message.rev);
    let pointed = chat.pointed((pane, seq));
    let actions = cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        cx.notify();
        if matches!(event, ClickEvent::Keyboard(_)) {
            chat.show_menu(pane, seq, rev, Mode::More);
            return;
        }
        let tapped = Some(crate::state::Hovered {
            key: (pane, seq),
            strip: false,
        });
        chat.hovered = match chat.hovered == tapped {
            true => None,
            false => tapped,
        };
    });
    let held = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.show_menu(pane, seq, rev, Mode::More);
    });
    let keys = cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
        let own = {
            let messages = chat.messages(pane);
            let message = messages.iter().find(|message| message.seq == seq);
            message.and_then(|message| chat.own_message(pane, message))
        };
        let Some((own, mode)) = own.and_then(|own| Some((own, own.mode_for(&event.keystroke)?)))
        else {
            return;
        };
        cx.notify();
        super::actions::open(chat, pane, seq, own.rev, mode, window);
    });
    let picture = message
        .from
        .account()
        .and_then(|account| chat.faces.of(account, cx));
    let row = div()
        .id(format!("chat-message-{}-row", message.id))
        .relative()
        .w_full()
        .flex()
        .gap(design::space::MD)
        .px(design::space::BLOCK)
        .pt(match message.show_author {
            true => design::space::MD,
            false => design::space::HAIR,
        })
        .pb(design::space::HAIR)
        .when(pointed == crate::state::Pointed::Hover, |row| {
            row.bg(theme.surface_raised)
        })
        .when(
            pointed == crate::state::Pointed::Clicked || chat.message_focused(pane, seq),
            |row| row.bg(theme.accent_soft),
        )
        .role(Role::Group)
        .when(chat.message_focused(pane, seq), |row| {
            row.aria_description("Linked message")
        })
        .aria_label(format!("{}: {}", message.author, message.body))
        .aria_position_in_set(set.0)
        .aria_size_of_set(set.1)
        .focusable()
        .active(|row| row.bg(theme.surface_raised))
        .on_click(actions)
        .on_aux_click(held)
        .on_key_down(keys)
        .child(
            div()
                .w(ladder.avatar.side)
                .flex_none()
                .children(message.show_author.then(|| {
                    let avatar = div()
                        .id(format!("chat-message-{}-avatar", message.id))
                        .h(ladder.hit)
                        .w(ladder.avatar.side)
                        .flex()
                        .items_center()
                        .child(face(
                            &message.author,
                            message.agent,
                            picture,
                            ladder.avatar,
                            theme,
                        ));
                    profile(avatar, message, cx, theme, ladder)
                })),
        )
        .child(content(chat, message, pane, cx, theme, ladder));
    let row = design::dense(row);
    match message.pending {
        true => row.into_any_element(),
        false => {
            let chat = cx.weak_entity();
            row.custom_action(ACTIONS, words::MESSAGE_ACTIONS)
                .on_a11y_action(
                    view::wire::Action::CustomAction,
                    move |_: Option<&view::wire::ActionData>, _: &mut Window, app: &mut App| {
                        let _ = chat.update(app, |chat, cx| {
                            cx.notify();
                            chat.show_menu(pane, seq, rev, Mode::More);
                        });
                    },
                )
                .into_any_element()
        }
    }
}

// the face over a draft, in the column a post's face takes
pub(super) fn still_face(
    chat: &Chat,
    author: &chat::Principal,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let name = crate::ui::answering::name(chat, author);
    let agent = crate::ui::answering::agent(chat, author);
    let picture = author
        .account()
        .and_then(|account| chat.faces.of(account, cx));
    div()
        .w(ladder.avatar.side)
        .flex_none()
        .child(face(&name, agent, picture, ladder.avatar, theme))
        .into_any_element()
}

fn content(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let reacted = !message.deleted && !message.pending && !message.reactions.is_empty();
    let root = pane == Pane::Timeline && message.thread.is_none();
    let threaded = root && message.reply_count > 0;
    let answering = match root {
        true => chat.answering_under(message.seq),
        false => Vec::new(),
    };
    let mark = crate::ui::answering::mark(&message.id, &answering, theme)
        .map(|mark| mark.text_type(ladder.caption));
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(
            message
                .show_author
                .then(|| byline(message, chat.is_saved(message.seq), cx, theme, ladder)),
        )
        .children(crate::post_debug::draw(chat, message, theme, ladder))
        .child(body(chat, message, pane, cx, theme, ladder))
        .children(crate::ui::link_card::cards(chat, message, theme, ladder))
        .children(crate::activity::draw_under(
            chat, pane, message, theme, ladder,
        ))
        .children(ask_controls(chat, message, pane, cx, theme, ladder))
        .children(reacted.then(|| reactions(chat, message, pane, cx, theme, ladder)))
        .children(threaded.then(|| {
            let replies = design::plural(message.reply_count, "reply", "replies");
            thread_button(message, message.seq, replies, cx, theme, ladder)
        }))
        .children(
            message
                .thread
                .filter(|_| pane == Pane::Timeline)
                .map(|root| {
                    let said = words::IN_A_THREAD.to_owned();
                    thread_button(message, root, said, cx, theme, ladder)
                }),
        )
        .children(mark)
}

fn ask_controls(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let id = format!("chat-message-{}-ask", message.id);
    let ask = match chat.ask_shown(message)? {
        Shown::Open(ask) => ask,
        Shown::Answered(option) => {
            let said = div()
                .id(id)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::answered(option.as_deref()));
            return Some(said.into_any_element());
        }
    };
    if let Some(card) = proposal_controls(chat, message, pane, cx, theme, ladder) {
        return Some(card);
    }
    let (seq, rev) = (message.seq, message.rev);
    let mut presses: Vec<AnyElement> = Vec::new();
    for (at, choice) in ask.options.iter().enumerate() {
        let default = Some(at) == ask.default;
        let kind = match default {
            true => design::Kind::Primary,
            false => design::Kind::Outline,
        };
        let click = crate::ui::message::acts(pane, seq, rev, Control::Pick(at), cx);
        let label = words::ask_option(&choice.label, default);
        let pick = format!("{id}-{}", at + 1);
        let button = design::button(pick, label, ladder, theme, click)
            .kind(kind)
            .small();
        presses.push(button.into_any_element());
    }
    let click = crate::ui::message::acts(pane, seq, rev, Control::Other, cx);
    let other = format!("{id}-other");
    let other = design::button(other, words::OTHER_ANSWER, ladder, theme, click)
        .kind(design::Kind::Quiet)
        .small();
    presses.push(other.into_any_element());
    let row = div()
        .id(id)
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .mt(design::space::XXS)
        .children(presses);
    Some(row.into_any_element())
}

fn proposal_controls(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let proposal = chat.proposal(message)?;
    let id = format!("chat-message-{}-proposal", message.id);
    let (seq, rev) = (message.seq, message.rev);
    let sending = proposal.1 == Some(Pressed::Sending);
    let sent = matches!(proposal.1, Some(Pressed::Sent(_)));
    let readable = matches!(proposal.0, Read::Op { .. });
    let approvable = readable && !sent;
    let declinable = !sending && !sent;
    let mut presses: Vec<AnyElement> = Vec::new();
    if approvable {
        let click = crate::ui::message::acts(pane, seq, rev, Control::Approve, cx);
        let approve = format!("{id}-approve");
        let approve = design::button(approve, words::APPROVE, ladder, theme, click)
            .kind(design::Kind::Primary)
            .small()
            .busy(sending);
        presses.push(approve.into_any_element());
    }
    if sent {
        let click = crate::ui::message::acts(pane, seq, rev, Control::PostOutcome, cx);
        let post = format!("{id}-post");
        let post = design::button(post, words::POST_OUTCOME, ladder, theme, click)
            .kind(design::Kind::Primary)
            .small();
        presses.push(post.into_any_element());
    }
    if declinable {
        let click = crate::ui::message::acts(pane, seq, rev, Control::Decline, cx);
        let decline = format!("{id}-decline");
        let decline = design::button(decline, words::DECLINE, ladder, theme, click)
            .kind(design::Kind::Outline)
            .small();
        presses.push(decline.into_any_element());
    }
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(presses)
        .into_any_element();
    let card = crate::ui::proposal::card(chat, &id, message, &proposal, verbs, theme, ladder);
    Some(card)
}

fn profile(
    element: Stateful<Div>,
    message: &ChatMessage,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let Some(account) = message.from.account() else {
        return element;
    };
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.open_link(account.to_string(), cx);
        cx.notify();
    });
    let element = element
        .role(Role::Button)
        .aria_label(format!("Open {}’s profile", message.author))
        .focusable()
        .on_click(open)
        .consumes_click();
    design::focus_shown(design::pressed(element, ladder), theme, |style| style)
}

fn byline(
    message: &ChatMessage,
    saved: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let badge = message
        .badge
        .as_ref()
        .filter(|_| message.agent)
        .map(|label| {
            design::badge(
                format!("chat-message-{}-badge", message.id),
                label.clone(),
                ladder,
                theme.agent,
                theme.agent_soft,
            )
        });
    div()
        .id(format!("chat-message-{}-header", message.id))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(profile(
            design::dense(
                div()
                    .id(format!("chat-message-{}-author", message.id))
                    .flex_shrink_1()
                    .min_w(px(0.))
                    .flex()
                    .items_center()
                    .truncate()
                    .text_type(ladder.body)
                    .font_weight(FontWeight::MEDIUM)
                    .child(message.author.clone()),
            ),
            message,
            cx,
            theme,
            ladder,
        ))
        .children(crate::origins::draw(message, theme, ladder))
        .children(badge)
        .children((message.time > 0).then(|| {
            div()
                .id(format!("chat-message-{}-time", message.id))
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .whitespace_nowrap()
                .child(design::clock(message.time))
        }))
        .children(saved.then(|| crate::saved::saved_mark(&message.id, theme, ladder)))
}

fn body(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let said: Vec<AnyElement> = match (&message.system, message.deleted) {
        (_, true) => vec![
            div()
                .italic()
                .text_color(theme.muted)
                .child(words::MESSAGE_DELETED)
                .into_any_element(),
        ],
        (Some(post), false) => vec![program_line(chat, message, post, cx, theme)],
        (None, false) => match crate::ui::join::line(message, theme, ladder)
            .or_else(|| crate::ui::armored::card(chat, message, cx, theme, ladder))
        {
            Some(card) => vec![card],
            None => {
                let pieces = rich::blocks(chat, message, pane, cx, theme, ladder);
                let column = || div().flex().flex_col().gap(design::space::XXS);
                vec![crate::folds::body(chat, pane, message, pieces, column, cx)]
            }
        },
    };
    let fold = crate::folds::toggle(chat, pane, message).map(|said| {
        let control = Control::Fold(message.id.clone());
        let click = crate::ui::message::acts(pane, message.seq, message.rev, control, cx);
        let id = format!("chat-message-{}-fold-toggle", message.id);
        let button = design::button(id, said, ladder, theme, click)
            .kind(design::Kind::Quiet)
            .small();
        div().flex().child(button)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .when(message.pending, |body| body.opacity(FADED))
        .children(said)
        .children(fold)
        .children((message.edited && !message.deleted).then(|| {
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::EDITED)
        }))
        .children(chat.delivery_of(message).map(|delivery| {
            div()
                .id(format!("chat-message-{}-delivery", message.id))
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::delivery(delivery))
        }))
}

// A program's own post: the program in medium, what it says, and the way to where the program
// shows the room it is about.
fn program_line(
    chat: &Chat,
    message: &ChatMessage,
    post: &SystemLine,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let open = words::open_in(&post.program);
    let text = format!("{} {}  {open}", post.program, post.said);
    let link = text.len() - open.len()..text.len();
    let highlights = vec![
        (
            0..post.program.len(),
            HighlightStyle {
                font_weight: Some(FontWeight::MEDIUM),
                ..Default::default()
            },
        ),
        (
            link.clone(),
            HighlightStyle {
                color: Some(theme.foreground),
                underline: Some(UnderlineStyle {
                    thickness: HAIRLINE,
                    color: None,
                    wavy: false,
                }),
                ..Default::default()
            },
        ),
    ];
    let target = crate::links::program_link(&chat.session.chain_id, &post.program, &post.room);
    let line = InteractiveText::new(
        ElementId::from(format!("chat-message-{}-program", message.id)),
        StyledText::new(text).with_highlights(highlights),
    );
    let line = match target {
        Some(target) => line.on_click(
            vec![link],
            cx.processor(move |chat, _: usize, _window, cx| chat.open_link(target.clone(), cx)),
        ),
        None => line,
    };
    div().text_color(theme.muted).child(line).into_any_element()
}

fn reactions(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let (seq, rev) = (message.seq, message.rev);
    let reacts = chat.offered(pane, seq).react;
    let chips: Vec<AnyElement> = message
        .reactions
        .iter()
        .map(|reaction| {
            let (emoji, add) = (reaction.emoji.clone(), !reaction.reacted_by_me);
            let react = reacts.then(|| {
                cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                    cx.notify();
                    chat.react(seq, emoji.clone(), add, cx)
                })
            });
            let shown = reaction.emoji.clone();
            let held = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.reactors_of = shown.clone();
                chat.show_menu(pane, seq, rev, Mode::Reactors);
            });
            let id = format!("chat-message-{}-reaction-{}", message.id, reaction.emoji);
            let who = chat.reactor_names(seq, &reaction.emoji).join(", ");
            let presses = Presses { react, held };
            let glyph = chat.custom.glyph(&reaction.emoji, CHIP_EMOJI);
            emoji_chip(id, reaction, &who, glyph, presses, theme, ladder)
        })
        .collect();
    let add = reacts.then(|| {
        let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.show_menu(pane, seq, rev, Mode::Reactions);
        });
        add_chip(
            format!("chat-message-{}-reaction-add", message.id),
            pick,
            theme,
            ladder,
        )
    });
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .mt(design::space::XXS)
        .children(chips)
        .children(add)
}

fn chip(mine: bool, theme: &Theme) -> Div {
    div()
        .relative()
        .h(CHIP_HEIGHT)
        .min_w(CHIP_WIDTH)
        .px(design::space::SM)
        .flex()
        .items_center()
        .justify_center()
        .gap(design::space::XXS)
        .border_1()
        .border_color(if mine { theme.accent } else { theme.border })
        .when(mine, |chip| chip.bg(theme.accent_soft))
}

struct Presses<R, H> {
    react: Option<R>,
    held: H,
}

fn emoji_chip<R, H>(
    id: String,
    reaction: &Reaction,
    who: &str,
    glyph: AnyElement,
    presses: Presses<R, H>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement
where
    R: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    H: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let mine = reaction.reacted_by_me;
    let reacts = presses.react.is_some();
    let hit = design::hit(id, CHIP_WIDTH, CHIP_HEIGHT, HAIRLINE, ladder)
        .role(Role::Button)
        .aria_label(format!("{} {}", reaction.emoji, reaction.count))
        .when(!who.is_empty(), |hit| hit.aria_description(who.to_owned()))
        .aria_toggled(mine.into())
        .when(!reacts, |hit| hit.aria_disabled(true))
        .focusable()
        .when_some(presses.react, |hit, react| {
            hit.on_click(react).consumes_click()
        })
        .on_aux_click(presses.held);
    chip(mine, theme)
        .child(glyph)
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.caption)
                .child(reaction.count.to_string()),
        )
        .child(hit)
        .into_any_element()
}

fn add_chip(
    id: String,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let hit = design::hit(id, CHIP_WIDTH, CHIP_HEIGHT, HAIRLINE, ladder)
        .role(Role::Button)
        .aria_label(words::ADD_REACTION)
        .focusable()
        .on_click(click)
        .consumes_click();
    chip(false, theme)
        .child(design::icon("plus", CHIP_PLUS).text_color(theme.muted))
        .child(hit)
        .into_any_element()
}

fn thread_button(
    message: &ChatMessage,
    root: u64,
    replies: String,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.open_thread(root, cx)
    });
    let hit = design::hit(
        format!("chat-message-{}-replies", message.id),
        ladder.hit,
        THREAD_BUTTON,
        px(0.),
        ladder,
    )
    .role(Role::Button)
    .aria_label(words::open_thread(&replies))
    .focusable()
    .on_click(open)
    .consumes_click();
    div()
        .relative()
        .self_start()
        .h(THREAD_BUTTON)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .font_weight(FontWeight::MEDIUM)
        .child(design::icon("message-square", THREAD_ICON).text_color(theme.muted))
        .child(replies)
        .child(design::icon("chevron-right", THREAD_ICON).text_color(theme.muted))
        .child(hit)
        .into_any_element()
}
