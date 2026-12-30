//! Phone message rows: sender profile controls, blocks, reactions and threads, beside the sender's
//! face or, where words take the whole width, as `full.rs` lays them out. A body tap stays in the
//! room; a long press opens message actions.
use view::Rems;
use view::prelude::*;
use view::{Div, Stateful};
use view::{FontWeight, HighlightStyle, UnderlineStyle};

use super::parts::HAIRLINE;
use super::{full, lifted, rich};
use crate::in_place::says_it_shows_more;
use crate::markup::Part;
use crate::message::{ChatMessage, SystemLine};
use crate::shortcuts::{DELETE, EDIT};
use crate::state::Spot;
use crate::ui::columns::Head;
use crate::ui::message::{RowDeps, Seen, Shared, taken};
use crate::ui::proof;
use crate::ui::reply_mark::ThreadButton;
use crate::words;
use crate::{Conversation, Mode, Pane};
use conversations_contract::Reaction;
use conversations_contract::frame::Slot;
use view::design::{Face, Ladder};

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
const BADGE: Rems = design::rem(20.);
/// The least a badge and a status are cut to: "Agent" is still read whole.
const CUT_TO: Rems = design::rem(56.);
/// A row shares what it lacks by these, a name's being 1, so the badge is at its least before the
/// words after a name lose a hair of their width, and they are gone before the name does.
const BADGE_YIELDS: f32 = 1e10;
const ORIGIN_YIELDS: f32 = 1e5;

pub(super) fn row(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    (at, heard): (usize, SharedString),
    shared: &std::rc::Rc<Shared>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let seq = message.seq;
    let actions = cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        if matches!(event, ClickEvent::Keyboard(_)) {
            chat.show_menu(pane, seq, Mode::More, Spot::Keys, cx);
            cx.notify();
        }
    });
    let held = cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        cx.notify();
        let from = chat.layout.press_at(event.position());
        chat.show_menu(pane, seq, Mode::Lifted, from, cx);
    });
    let own = |mode: Mode| {
        cx.listener(move |chat, _: &KeyDownEvent, window, cx| {
            let own = {
                let messages = chat.messages(pane);
                let message = messages.iter().find(|message| message.seq == seq);
                message.and_then(|message| chat.own_message(pane, message))
            };
            if own.is_none_or(|own| !own.offers(mode)) {
                return;
            }
            cx.notify();
            super::actions::open(chat, pane, seq, mode, window, cx);
        })
    };
    let (edits, deletes) = (own(Mode::Editing), own(Mode::Delete));
    let is_lifted = chat.is_lifted((pane, seq));
    let is_chosen = chat.has_the_menu((pane, seq)) || chat.marked_as_linked(pane, seq);
    let is_lit = is_chosen && !is_lifted;
    let begins = match chat.full_width {
        true => full::TOP,
        false => top(chat, message, pane),
    };
    let row = div()
        .id(format!("chat-message-{}-row", message.id))
        .when_some(chat.rises(pane, &message.id), |row, motion| {
            row.motion(motion)
        })
        .relative()
        .w_full()
        .flex()
        .pb(design::space::HAIR)
        .children(lifted::row_heard(chat, message, pane, begins, cx))
        .when(is_lit, |row| row.bg(theme.accent_soft))
        .role(Role::Article)
        .when(chat.marked_as_linked(pane, seq), |row| {
            row.aria_description(say!(linked_message))
        })
        .aria_label(heard)
        .map(|row| chat.placed(pane, at, row))
        .focusable()
        .when(!is_lifted, |row| {
            row.active(|row| row.bg(theme.surface_raised))
        })
        .on_click(actions)
        .when(chat.opens_over(), |row| row.on_aux_click(held))
        .on_shortcut(EDIT, edits)
        .on_shortcut(DELETE, deletes);
    let on_the_row = theme.on_any_ground();
    let look = (&on_the_row, ladder);
    let row = match chat.full_width {
        true => full::edges(row, chat, pane),
        false => beside_the_face(row, chat, message, pane, cx, look),
    };
    let has_a_margin = chat.full_width && !chat.floats;
    let in_the_margin = has_a_margin
        .then(|| full::in_the_margin(chat, message, pane, cx, &on_the_row, ladder))
        .flatten();
    let row = row
        .children(chat.appearance(pane, message, cx))
        .child(kept_content(chat, message, pane, shared, cx, look))
        .children(in_the_margin);
    let row = crate::swipe::shifted(chat, message, pane, row, ladder);
    let row = design::dense(row);
    let row = match !message.pending && chat.opens_over() {
        false => row.into_any_element(),
        true => {
            let chat = cx.weak_entity();
            row.custom_action(ACTIONS, words::MESSAGE_ACTIONS)
                .on_a11y_action(
                    view::wire::Action::CustomAction,
                    move |_: Option<&view::wire::ActionData>, _: &mut Window, app: &mut App| {
                        let _ = chat.update(app, |chat, cx| {
                            cx.notify();
                            chat.show_menu(pane, seq, Mode::More, Spot::Keys, cx);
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
    message: &ChatMessage,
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
    let gutter = gutter.map(|mark| crate::ui::below::beside_the_words(chat, pane, mark));
    let gutter = gutter.map(centred);
    let look = Head::of(chat, pane, ladder).face;
    let face = message.show_author.then(|| {
        let avatar = avatar(chat, message, pane, cx, (theme, ladder));
        let key = (message.id.as_str(), "face");
        taken(message.took.head, key, (HEAD_TAKES, Rems(0.)), avatar)
    });
    let column = div()
        .w(look.side)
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
    row.gap(design::space::MD)
        .px(design::space::BLOCK)
        .pt(top(chat, message, pane))
        .child(column)
}

// kept by itself: an agent called to work, or done with it, moves its face alone
fn avatar(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Memo {
    let id = format!("chat-message-{}-avatar", message.id);
    let works_elsewhere = crate::worn::works_elsewhere(chat, pane, message);
    let names = chat.names().clone();
    let look = Head::of(chat, pane, ladder).face;
    let deps = (message.clone(), pane, works_elsewhere, names, look, *ladder);
    let (message, theme, ladder) = (message.clone(), *theme, *ladder);
    cx.memo(id.clone(), deps, move |chat, _, cx| {
        let worn = crate::worn::worn(chat, pane, &message, cx);
        let face = format!("chat-message-{}-face", message.id);
        let face = worn.drawn(face, look, &theme);
        let avatar = div()
            .id(id.clone())
            .h(ladder.hit)
            .w(look.side)
            .flex()
            .items_center()
            .child(design::network_badge(
                face,
                message.home(),
                look.side,
                &theme,
            ));
        profile(avatar, &message, pane, cx, &theme, &ladder)
    })
}

fn top(chat: &Conversation, message: &ChatMessage, pane: Pane) -> Rems {
    match message.stands_headed() {
        true => HEADED_TOP,
        false => design::space::HAIR + crate::ui::below::over_a_bubble(chat, pane),
    }
}

fn marks(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Memo> {
    let look = (theme, ladder);
    crate::working::marks(
        chat,
        (pane, message),
        None,
        cx,
        look,
        |chat, under, cx, look| {
            let (theme, ladder) = look;
            let mark = crate::working::pressable(chat, under.id, under.shown, cx, theme, ladder);
            mark.into_any_element()
        },
    )
}

// the face over a draft, in the column a post's face takes
pub(super) fn still_face(
    chat: &Conversation,
    author: &conversations_contract::Principal,
    look: Face,
    theme: &Theme,
) -> AnyElement {
    let face = crate::ui::message::still_face(chat, author, look, theme);
    let column = div().w(look.side).flex_none();
    column.child(face).into_any_element()
}

fn kept_content(
    chat: &Conversation,
    message: &ChatMessage,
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
        works_elsewhere: crate::worn::works_elsewhere(chat, pane, message),
        heard: None,
    };
    let id = format!("chat-message-{}-drawn", message.id);
    let (shown, theme, ladder) = (message.clone(), *theme, *ladder);
    let drawn = cx.memo(id.clone(), deps, move |chat, _, cx| {
        let content = match chat.full_width {
            true => {
                let worn = crate::worn::worn(chat, pane, &shown, cx);
                full::content(chat, (&shown, &worn), pane, cx, &theme, &ladder)
            }
            false => content(chat, &shown, pane, cx, &theme, &ladder),
        };
        content.id(id.clone())
    });
    drawn.by_deps_of(chat.files_held()).into_any_element()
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
    let seq = message.seq;
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.show_menu(pane, seq, crate::Mode::Proof, chat.layout.pressed(), cx);
        cx.notify();
    });
    let mark = design::pressed(design::dense(mark), ladder);
    let mark = mark.role(Role::Button).focusable();
    Some(mark.on_click(open).consumes_click().into_any_element())
}

fn content(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let written_by = crate::post_debug::draw(chat, message, theme, ladder);
    let name = Head::of(chat, pane, ladder).name;
    let byline = message.show_author.then(|| {
        let badge = badge(chat, pane, message, theme, ladder);
        let beside = beside_the_name(chat, message, pane, cx, theme, ladder);
        let byline = byline(message, (name, badge), pane, beside, cx, (theme, ladder));
        let byline = (chat.accounts).once_named(byline, [message.author.as_str()]);
        let key = (message.id.as_str(), "head");
        taken(message.took.head, key, (HEAD_TAKES, UNDER_HEAD), byline)
    });
    let said = said(chat, message, pane, cx, theme, ladder);
    div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(UNDER_HEAD)
        .children(byline)
        .children(written_by)
        .children(crate::ui::below::said(chat, message, pane, said, theme))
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
    let status = status.map(|status| {
        (div().flex_1().min_w(CUT_TO).h(ladder.caption.line_h()))
            .flex()
            .items_center()
            .child(status)
    });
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
        &mut |_, control, drawn, cx| crate::ui::story::pressed(chat, control, drawn, cx);
    let story = crate::ui::story::over_the_words(chat, message, press, cx, (theme, ladder));
    let body = body(chat, message, pane, cx, theme, ladder);
    let controls = proposal_controls(chat, message, pane, cx, theme, ladder);
    let cards = crate::ui::link_card::cards(chat, message, cx, theme, ladder);
    let linking = crate::ui::embedded::linking(chat, message, pane, cx, theme, ladder);
    let things =
        (controls.into_iter().chain(cards).chain(linking)).map(|thing| (Part::Thing, thing));
    let story = story.into_iter().map(|story| (Part::Over, story));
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
    let thread = ThreadButton::on(chat, message, pane)
        .map(|thread| thread_button(chat, message, thread, cx, theme, ladder));
    (marks.map(IntoElement::into_any_element).into_iter())
        .chain(reactions)
        .chain(thread)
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
            let click = crate::ui::message::acts(pane, message.seq, verb.control, cx);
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
    let seq = message.seq;
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.show_menu(pane, seq, crate::Mode::Profile, chat.layout.pressed(), cx);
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

fn badge(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let label = crate::ui::message::badge_said(chat, pane, message).filter(|_| message.agent)?;
    let badge = design::badge(
        format!("chat-message-{}-badge", message.id),
        label.to_owned(),
        ladder,
        theme.highlight,
        theme.highlight_soft,
    );
    let badge = match ladder.narrow {
        true => badge,
        false => (badge.block().flex_shrink(BADGE_YIELDS).min_w(CUT_TO))
            .truncate()
            .line_height(BADGE)
            .text_center(),
    };
    Some(badge.into_any_element())
}

fn byline(
    message: &ChatMessage,
    (name, badge): (design::Type, Option<AnyElement>),
    pane: Pane,
    beside: Vec<AnyElement>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let who = div()
        .id(format!("chat-message-{}-author", message.id))
        .flex_shrink_1()
        .min_w(px(0.))
        .truncate()
        .text_type(name)
        .font_weight(FontWeight::MEDIUM)
        .child(message.author.clone());
    let who = profile(design::dense(who), message, pane, cx, theme, ladder);
    let time = message.time.map(|time| {
        div()
            .id(format!("chat-message-{}-time", message.id))
            .text_type(ladder.caption)
            .map(|said| design::on_baseline(said, ladder.caption.size, name.size))
            .text_color(theme.muted)
            .whitespace_nowrap()
            .child(design::clock(time))
    });
    let is_titled = (message.origin.as_ref()).is_some_and(|origin| origin.title.is_some());
    let has_room = badge.is_none() && !is_titled;
    let origin = crate::origins::draw(message, pane, cx, theme, ladder).map(|origin| {
        let origin = origin.flex_shrink(ORIGIN_YIELDS);
        match crate::origins::control(message) {
            Some(_) => design::focus_shown(
                design::pressed(design::dense(origin).focusable(), ladder),
                theme,
                |style| style,
            ),
            None => origin,
        }
    });
    div()
        .id(format!("chat-message-{}-header", message.id))
        .flex()
        .when(has_room | ladder.narrow, Styled::flex_wrap)
        .items_center()
        .gap(design::space::SM)
        .child(who)
        .children(origin)
        .children(badge)
        .children(time)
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
    let fold = crate::folds::toggle(chat, pane, message).map(|(said, is_open)| {
        let control = crate::Control::Fold(message.id.clone());
        let click = crate::ui::message::acts(pane, message.seq, control, cx);
        let id = format!("chat-message-{}-fold-toggle", message.id);
        let button = design::button(id, said, ladder, theme, click)
            .kind(design::Kind::Quiet)
            .small();
        let button = says_it_shows_more(chat, Some(pane), button, is_open);
        div().flex().child(button).into_any_element()
    });
    let quiet = |words: String| {
        let line = div().text_type(ladder.caption).text_color(theme.muted);
        line.child(words).into_any_element()
    };
    let edited = message.edited.then(|| quiet(words::EDITED.to_owned()));
    let marks = (fold.into_iter())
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
    let seq = message.seq;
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
                chat.show_reactors((pane, seq), shown.clone(), cx);
            });
            let id = format!("chat-message-{}-reaction-{}", message.id, reaction.emoji);
            let who = chat.who_chose(seq, &reaction.emoji, reaction.count);
            let presses = Presses { react, held };
            let glyph = chat.custom.glyph(&reaction.emoji, CHIP_EMOJI);
            emoji_chip(id, reaction, &who, glyph, presses, theme, ladder)
        })
        .collect();
    let picks = reacts && chat.opens_over();
    let add = picks.then(|| {
        let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.show_menu(pane, seq, Mode::Reactions, chat.layout.pressed(), cx);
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
    thread: ThreadButton,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let at = message.in_thread();
    let press = cx.listener(move |chat, _: &ClickEvent, _window, cx| chat.toggle_thread(at, cx));
    let hit = design::hit(
        format!("chat-message-{}-replies", message.id),
        ladder.hit,
        THREAD_BUTTON,
        px(0.),
        ladder,
    )
    .role(Role::Button)
    .aria_label(thread.name.clone())
    .focusable()
    .on_click(press)
    .consumes_click();
    if thread.hides {
        let hung = (message.seq, thread);
        return crate::ui::below::label(chat, hung, None, theme, ladder)
            .h(THREAD_BUTTON)
            .child(hit)
            .into_any_element();
    }
    let button = div()
        .relative()
        .h(THREAD_BUTTON)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .children(thread.unread.dot(theme));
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
        .child(thread.said)
        .child(design::fold_mark(false, THREAD_ICON).text_color(theme.muted))
        .child(hit)
        .into_any_element()
}
