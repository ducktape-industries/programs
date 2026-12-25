//! Phone message rows: sender profile controls, blocks, reactions and threads, beside the sender's
//! face or, where words take the whole width, as `full.rs` lays them out. A body tap stays in the
//! room; a long press opens message actions.
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};
use view::{FontWeight, HighlightStyle, UnderlineStyle};

use super::parts::HAIRLINE;
use super::{full, rich};
use crate::markup::Part;
use crate::message::{ChatMessage, SystemLine};
use crate::state::Spot;
use crate::ui::message::{RowDeps, Seen, Shared, taken};
use crate::ui::proof;
use crate::ui::reply_mark::Replies;
use crate::words;
use crate::worn::Beside;
use crate::{Conversation, Mode, Pane};
use conversations_contract::Reaction;
use conversations_contract::frame::Slot;
use view::design::Ladder;

const HEADED_TOP: Rems = design::space::MD;
const HEAD_TAKES: Rems = Rems(HEADED_TOP.0 - design::space::HAIR.0);
const UNDER_HEAD: Rems = design::space::XXS;
const CHIP_HEIGHT: Rems = design::rem(30.);
const CHIP_WIDTH: Rems = design::rem(40.);
const CHIP_EMOJI: design::Type = design::Type::lined(14., 18.);
const CHIP_PLUS: Rems = design::rem(14.);
const THREAD_BUTTON: Rems = design::rem(32.);
const THREAD_ICON: Rems = design::rem(16.);
const ACTIONS: i32 = 1;

pub(super) fn row(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    (set, heard): ((usize, Option<usize>), SharedString),
    shared: &std::rc::Rc<Shared>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let (seq, rev) = (message.seq, message.rev);
    let pointed = chat.pointed((pane, seq));
    let actions = cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        cx.notify();
        if matches!(event, ClickEvent::Keyboard(_)) {
            chat.show_menu(pane, seq, rev, Mode::More, Spot::Keys, cx);
            return;
        }
        let tapped = Some((pane, seq));
        chat.tapped = match chat.tapped == tapped {
            true => None,
            false => tapped,
        };
    });
    let held = cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        cx.notify();
        let from = chat.layout.press_at(event.position());
        chat.show_menu(pane, seq, rev, Mode::Lifted, from, cx);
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
        super::actions::open(chat, pane, seq, own.rev, mode, window, cx);
    });
    let worn = crate::worn::worn(chat, pane, message, cx);
    let row = div()
        .id(format!("chat-message-{}-row", message.id))
        .when_some(chat.rises(pane, &message.id), |row, motion| {
            row.motion(motion)
        })
        .relative()
        .w_full()
        .flex()
        .pb(design::space::HAIR)
        .when(chat.is_lifted((pane, seq)), |row| row.opacity(0.))
        .children(super::lifted::row_heard(chat, message, pane, cx))
        .when(pointed == crate::state::Pointed::Tapped, |row| {
            row.bg(crate::threads_open::shade(chat.on_thread_shade(pane), theme).hover)
        })
        .when(
            pointed == crate::state::Pointed::Clicked || chat.message_focused(pane, seq),
            |row| row.bg(theme.accent_soft),
        )
        .role(Role::Article)
        .when(chat.message_focused(pane, seq), |row| {
            row.aria_description("Linked message")
        })
        .aria_label(heard)
        .aria_position_in_set(set.0)
        .when_some(set.1, |row, of| row.aria_size_of_set(of))
        .focusable()
        .active(|row| row.bg(theme.surface_raised))
        .on_click(actions)
        .on_aux_click(held)
        .on_key_down(keys);
    let on_the_row = theme.on_any_ground();
    let look = (&on_the_row, ladder);
    let row = match chat.full_width {
        true => full::edges(row, chat, message, pane),
        false => beside_the_face(row, chat, (message, &worn), pane, cx, look),
    };
    let in_the_margin = (chat.full_width)
        .then(|| full::in_the_margin(chat, message, pane, cx, &on_the_row, ladder))
        .flatten();
    let row = row
        .children(chat.appearance(pane, message, cx))
        .child(kept_content(chat, (message, worn), pane, shared, cx, look))
        .children(in_the_margin);
    let row = crate::swipe::shifted(chat, message, pane, row, ladder);
    let row = design::dense(row);
    let row = match message.pending {
        true => row.into_any_element(),
        false => {
            let chat = cx.weak_entity();
            row.custom_action(ACTIONS, words::MESSAGE_ACTIONS)
                .on_a11y_action(
                    view::wire::Action::CustomAction,
                    move |_: Option<&view::wire::ActionData>, _: &mut Window, app: &mut App| {
                        let _ = chat.update(app, |chat, cx| {
                            cx.notify();
                            chat.show_menu(pane, seq, rev, Mode::More, Spot::Keys, cx);
                        });
                    },
                )
                .into_any_element()
        }
    };
    crate::swipe::around(chat, message, pane, row, cx, look)
}

fn beside_the_face(
    row: Stateful<Div>,
    chat: &Conversation,
    (message, worn): (&ChatMessage, &Beside),
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let gutter = match message.show_author {
        true => None,
        false => {
            crate::ui::accessory::pressed(chat, message, Slot::Gutter, pane, cx, (theme, ladder))
        }
    };
    let gutter = in_gutter(chat, message, pane, cx, theme, ladder).or(gutter);
    let gutter = gutter.map(centred);
    let face = message.show_author.then(|| {
        let id = format!("chat-message-{}-face", message.id);
        let face = worn.clone().drawn(id, ladder.avatar, theme);
        let avatar = div()
            .id(format!("chat-message-{}-avatar", message.id))
            .h(ladder.hit)
            .w(ladder.avatar.side)
            .flex()
            .items_center()
            .child(design::network_badge(
                face,
                message.home(),
                ladder.avatar.side,
                theme,
            ));
        let avatar = profile(avatar, message, pane, cx, theme, ladder);
        let key = (message.id.as_str(), "face");
        taken(message.took.head, key, (HEAD_TAKES, Rems(0.)), avatar)
    });
    let column = div()
        .w(ladder.avatar.side)
        .flex_none()
        .children(face)
        .children(gutter)
        .when(chat.holds_a_thread_below(pane, message.seq), |column| {
            column
                .flex()
                .flex_col()
                .items_center()
                .child(crate::ui::below::down_the_row(&message.id, theme))
        });
    spaced(row, message).child(column)
}

pub(super) fn still(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let row = div().w_full().flex().pb(design::space::HAIR);
    let wearer = chat.faces().by(&message.from);
    if chat.full_width {
        let worn = Beside::still(wearer);
        let content = full::content(chat, (message, &worn), pane, cx, theme, ladder);
        return full::edges(row, chat, message, pane)
            .children(chat.appearance(pane, message, cx))
            .child(content);
    }
    let face = (message.show_author).then(|| {
        let face = design::face(wearer, ladder.avatar, theme);
        let network = message.home();
        div()
            .h(ladder.hit)
            .flex()
            .items_center()
            .child(design::network_badge(
                face,
                network,
                ladder.avatar.side,
                theme,
            ))
    });
    let gutter = in_gutter(chat, message, pane, cx, theme, ladder).map(centred);
    spaced(row, message)
        .child(
            div()
                .w(ladder.avatar.side)
                .flex_none()
                .children(face)
                .children(gutter),
        )
        .children(chat.appearance(pane, message, cx))
        .child(content(
            chat,
            message,
            Drawn::Lifted,
            pane,
            cx,
            (theme, ladder),
        ))
}

fn spaced<E: Styled>(row: E, message: &ChatMessage) -> E {
    row.gap(design::space::MD)
        .px(design::space::BLOCK)
        .pt(match message.stands_headed() {
            true => HEADED_TOP,
            false => design::space::HAIR,
        })
}

fn marks(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<view::Stateful<view::Div>> {
    let marks = crate::working::beside(chat, pane, message.seq, cx);
    if marks.is_empty() {
        return None;
    }
    let faces: Vec<_> = (marks.iter())
        .map(|shown| {
            let id = format!("chat-message-{}-mark-{}", message.id, shown.key);
            crate::working::pressable(id, shown, cx, theme, ladder)
        })
        .collect();
    let id = format!("chat-message-{}-marks", message.id);
    Some(working_view::under(id, faces))
}

// the face over a draft, in the column a post's face takes
pub(super) fn still_face(
    chat: &Conversation,
    author: &chat_contract::Principal,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .w(ladder.avatar.side)
        .flex_none()
        .child(design::network_badge(
            design::face(chat.faces().by(author), ladder.avatar, theme),
            chat.names().network(author),
            ladder.avatar.side,
            theme,
        ))
        .into_any_element()
}

fn kept_content(
    chat: &Conversation,
    (message, worn): (&ChatMessage, Beside),
    pane: Pane,
    shared: &std::rc::Rc<Shared>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let deps = RowDeps {
        seen: Seen::of(chat, pane, message, cx),
        message: message.clone(),
        pane,
        active: None,
        shared: shared.clone(),
        ladder: *ladder,
        face: worn.clone(),
        heard: None,
    };
    let id = format!("chat-message-{}-drawn", message.id);
    let (shown, theme, ladder) = (message.clone(), *theme, *ladder);
    let drawn = cx.memo(id.clone(), deps, move |chat, _, cx| {
        let content = match chat.full_width {
            true => full::content(chat, (&shown, &worn), pane, cx, &theme, &ladder),
            false => content(chat, &shown, Drawn::InTheList, pane, cx, (&theme, &ladder)),
        };
        content.id(id)
    });
    (drawn.by_deps_of(chat.files_held()))
        .by_deps_of(chat.clock_held())
        .into_any_element()
}

fn in_gutter(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let drawn = crate::ui::message::in_gutter(chat, message, theme, ladder);
    let locked = (!message.show_author)
        .then(|| lock(chat, message, pane, cx, theme, ladder))
        .flatten()
        .map(|lock| crate::ui::message::beside_the_first_line(lock, ladder));
    drawn.or(locked)
}

fn centred(gutter: AnyElement) -> Div {
    div().flex().justify_center().child(gutter)
}

pub(super) fn lock(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let lock = proof::lock(chat, message)?;
    let mark = proof::mark(&lock, message, theme, ladder);
    if !lock.opens {
        return Some(mark.into_any_element());
    }
    let (seq, rev) = (message.seq, message.rev);
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.show_menu(
            pane,
            seq,
            rev,
            crate::Mode::Proof,
            chat.layout.pressed(),
            cx,
        );
        cx.notify();
    });
    let mark = design::pressed(design::dense(mark), ladder);
    let mark = mark.role(Role::Button).focusable();
    Some(mark.on_click(open).consumes_click().into_any_element())
}

#[derive(Clone, Copy, PartialEq)]
enum Drawn {
    InTheList,
    Lifted,
}

fn content(
    chat: &Conversation,
    message: &ChatMessage,
    drawn: Drawn,
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Div {
    let says_who_wrote_it = drawn == Drawn::InTheList;
    let written_by = says_who_wrote_it
        .then(|| crate::post_debug::draw(chat, message, theme, ladder))
        .flatten();
    let byline = message.show_author.then(|| {
        let badge = says_who_wrote_it
            .then(|| badge(message, theme, ladder))
            .flatten();
        let beside = beside_the_name(chat, message, pane, cx, theme, ladder);
        let byline = byline(message, badge, pane, beside, cx, (theme, ladder));
        let key = (message.id.as_str(), "head");
        taken(message.took.head, key, (HEAD_TAKES, UNDER_HEAD), byline)
    });
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(UNDER_HEAD)
        .children(byline)
        .children(written_by)
        .child(full::parts(
            said(chat, message, pane, cx, theme, ladder),
            full::between(chat, message),
        ))
        .children(under(chat, message, pane, cx, theme, ladder))
}

pub(super) fn beside_the_name(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let look = (theme, ladder);
    let sent = crate::ui::message::delivery(chat, message, cx, theme, ladder);
    let saved = (chat.is_saved(message.seq))
        .then(|| crate::saved::saved_mark(&message.id, theme, ladder).into_any_element());
    let status = crate::statuses::draw(chat, message, pane, cx, theme, ladder);
    let status = status.map(IntoElement::into_any_element);
    let accessory = crate::ui::accessory::pressed(chat, message, Slot::Byline, pane, cx, look);
    let lock = lock(chat, message, pane, cx, theme, ladder);
    (sent.into_iter().chain(lock).chain(accessory))
        .chain(saved)
        .chain(status)
        .collect()
}

pub(super) fn said(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(Part, AnyElement)> {
    let press: crate::ui::story::Press =
        &mut |_, control, drawn, cx| crate::ui::story::pressed(control, drawn, cx);
    let story = crate::ui::story::over_the_words(chat, message, press, cx, (theme, ladder));
    let body = body(chat, message, pane, cx, theme, ladder);
    let controls = proposal_controls(chat, message, pane, cx, theme, ladder);
    let cards = crate::ui::link_card::cards(chat, message, theme, ladder);
    let linking = crate::ui::embedded::linking(chat, message, pane, cx, theme, ladder);
    let things =
        (controls.into_iter().chain(cards).chain(linking)).map(|thing| (Part::Thing, thing));
    let story = story.into_iter().map(|story| (Part::Words, story));
    story.chain(body).chain(things).collect()
}

pub(super) fn under(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let reacted = !message.deleted && !message.pending && !message.reactions.is_empty();
    let root = pane == Pane::Timeline && message.thread.is_none();
    let threaded = root && message.reply_count > 0 && !chat.flat();
    let answering = match root {
        true => chat.answering_under(message.seq),
        false => Vec::new(),
    };
    let answering = crate::ui::answering::mark(&message.id, &answering, theme)
        .map(|mark| mark.text_type(ladder.caption).into_any_element());
    let marks = match crate::ui::strip::stands(chat) {
        true => None,
        false => marks(chat, message, pane, cx, theme, ladder),
    };
    let reactions =
        reacted.then(|| reactions(chat, message, pane, cx, theme, ladder).into_any_element());
    let replies = threaded.then(|| {
        let replies = design::plural(message.reply_count, "reply", "replies");
        let mark = Replies::of(chat, message.seq);
        let count = Replies::count(chat, message.seq, replies.clone());
        thread_button(chat, message, (replies, count), mark, cx, theme, ladder)
    });
    let from_a_thread = message
        .thread
        .filter(|_| pane == Pane::Timeline && !chat.flat())
        .map(|_| {
            let said = words::IN_A_THREAD.to_owned();
            let drawn = div().id("said").child(said.clone());
            let none = Replies(None);
            thread_button(chat, message, (said, drawn), none, cx, theme, ladder)
        });
    (marks.map(IntoElement::into_any_element).into_iter())
        .chain(reactions)
        .chain(replies)
        .chain(from_a_thread)
        .chain(answering)
        .collect()
}

fn proposal_controls(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let card = chat.proposal(message)?;
    let id = format!("chat-message-{}-proposal", message.id);
    let presses: Vec<AnyElement> = (crate::ui::proposal::verbs(&card).into_iter())
        .map(|verb| {
            let click = crate::ui::message::acts(pane, message.seq, message.rev, verb.control, cx);
            let pressed = format!("{id}-{}", verb.suffix);
            design::button(pressed, verb.said, ladder, theme, click)
                .kind(verb.kind)
                .small()
                .busy(verb.busy)
                .into_any_element()
        })
        .collect();
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(presses)
        .into_any_element();
    let drawn = crate::ui::proposal::card(chat, &id, message, &card, verbs, theme, ladder);
    Some(drawn)
}

pub(super) fn profile(
    element: Stateful<Div>,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    if message.from.account().is_none() {
        return element;
    }
    let (seq, rev) = (message.seq, message.rev);
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.show_menu(
            pane,
            seq,
            rev,
            crate::Mode::Profile,
            chat.layout.pressed(),
            cx,
        );
        cx.notify();
    });
    let element = element
        .role(Role::Button)
        .aria_label(words::opens_the_card_of(&message.spoken))
        .focusable()
        .on_click(open)
        .consumes_click();
    design::focus_shown(design::pressed(element, ladder), theme, |style| style)
}

fn badge(message: &ChatMessage, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let label = message.badge.as_ref().filter(|_| message.agent)?;
    let badge = design::badge(
        format!("chat-message-{}-badge", message.id),
        label.clone(),
        ladder,
        theme.agent,
        theme.agent_soft,
    );
    Some(badge.into_any_element())
}

fn byline(
    message: &ChatMessage,
    badge: Option<AnyElement>,
    pane: Pane,
    beside: Vec<AnyElement>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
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
            pane,
            cx,
            theme,
            ladder,
        ))
        .children(crate::origins::draw(message, theme, ladder))
        .children(badge)
        .children(message.time.map(|time| {
            div()
                .id(format!("chat-message-{}-time", message.id))
                .text_type(ladder.caption)
                .map(|said| design::on_baseline(said, ladder.caption.size, ladder.body.size))
                .text_color(theme.muted)
                .whitespace_nowrap()
                .child(design::clock(time))
        }))
        .children(beside)
}

fn body(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(Part, AnyElement)> {
    let words = |line: AnyElement| vec![(Part::Words, line)];
    let said = match (&message.system, message.deleted) {
        (_, true) => words(
            div()
                .italic()
                .text_color(theme.muted)
                .child(words::MESSAGE_DELETED)
                .into_any_element(),
        ),
        (Some(post), false) => words(program_line(chat, message, post, cx, theme)),
        (None, false) => match crate::ui::joined::line(message, theme, ladder) {
            Some(line) => words(line),
            None => {
                let pieces = rich::blocks(chat, message, pane, cx, theme, ladder);
                let between = full::between(chat, message);
                let column = || div().flex().flex_col().gap(between);
                crate::folds::body(chat, pane, message, pieces, column, cx)
            }
        },
    };
    let under =
        crate::ui::accessory::pressed(chat, message, Slot::Under, pane, cx, (theme, ladder));
    let fold = crate::folds::toggle(chat, pane, message).map(|said| {
        let control = crate::Control::Fold(message.id.clone());
        let click = crate::ui::message::acts(pane, message.seq, message.rev, control, cx);
        let id = format!("chat-message-{}-fold-toggle", message.id);
        let button = design::button(id, said, ladder, theme, click)
            .kind(design::Kind::Quiet)
            .small();
        div().flex().child(button).into_any_element()
    });
    let quiet = |words: String| {
        let line = div().text_type(ladder.caption).text_color(theme.muted);
        line.child(words).into_any_element()
    };
    let note = chat.note_of(&message.id).map(|note| quiet(note.to_owned()));
    let edited = (message.edited && !message.deleted).then(|| quiet(words::EDITED.to_owned()));
    let marks = (fold.into_iter().chain(note))
        .chain(under)
        .chain(edited)
        .map(|mark| (Part::Mark, mark));
    let said = said.into_iter().chain(marks);
    match message.unconfirmed() {
        true => said
            .map(|(part, piece)| (part, full::unconfirmed(piece, theme)))
            .collect(),
        false => said.collect(),
    }
}

// A program's own post: the program in medium, what it says, and the way to where the program
// shows the room it is about.
fn program_line(
    chat: &Conversation,
    message: &ChatMessage,
    post: &SystemLine,
    cx: &mut Context<Conversation>,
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
    let target = crate::links::program_link(&chat.session.chain_id, post);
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
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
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
                chat.show_reactors((pane, seq, rev), shown.clone(), cx);
            });
            let id = format!("chat-message-{}-reaction-{}", message.id, reaction.emoji);
            let who = chat.who_chose(seq, &reaction.emoji, reaction.count);
            let presses = Presses { react, held };
            let glyph = chat.custom.glyph(&reaction.emoji, CHIP_EMOJI);
            emoji_chip(id, reaction, &who, glyph, presses, theme, ladder)
        })
        .collect();
    let add = reacts.then(|| {
        let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.show_menu(pane, seq, rev, Mode::Reactions, chat.layout.pressed(), cx);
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
    chat: &Conversation,
    message: &ChatMessage,
    (replies, count): (String, Stateful<Div>),
    mark: Replies,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let at = message.in_thread();
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.open_thread(at, cx)
    });
    let hit = design::hit(
        format!("chat-message-{}-replies", message.id),
        ladder.hit,
        THREAD_BUTTON,
        px(0.),
        ladder,
    )
    .role(Role::Button)
    .aria_label(mark.label(&replies))
    .focusable()
    .on_click(open)
    .consumes_click();
    let button = div()
        .relative()
        .h(THREAD_BUTTON)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .children(mark.dot(theme));
    let button = match chat.full_width {
        true => button.text_color(theme.muted),
        false => button
            .font_weight(FontWeight::MEDIUM)
            .child(design::icon("message-square", THREAD_ICON).text_color(theme.muted)),
    };
    let button = match full::is_own(chat, message) {
        true => button.self_end(),
        false => button.self_start(),
    };
    button
        .child(count)
        .child(design::icon("chevron-right", THREAD_ICON).text_color(theme.muted))
        .child(hit)
        .into_any_element()
}
