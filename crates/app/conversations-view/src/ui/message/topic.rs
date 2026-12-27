//! A topic's row where a room is laid out as the list of its topics (`topics.rs`): whose it is, how what
//! it links stands, its first words and its newest answer. The whole row is one press, which opens the
//! topic beside the list; what else can be done with it stands there and in the row's menu.
use conversations_contract::frame::Slot;
use view::design::{Face, Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems};

use super::{Cells, accessory, in_flight, press, with_its_menu};
use crate::message::ChatMessage;
use crate::topics::{Newest, Says, Topic};
use crate::ui::full;
use crate::{Conversation, Pane, words};

const FACE: Face = Face::of(20.);
const EDGE: Rems = space::BLOCK;
const WORDS_IN_LINES: usize = 2;

pub(crate) fn card(
    chat: &Conversation,
    message: &ChatMessage,
    topic: Topic,
    (active, heard): (Option<usize>, SharedString),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let pane = Pane::Timeline;
    let (id, seq) = (message.id.as_str(), message.seq);
    let cells = Cells::of(chat, message, pane, active);
    let is_acted_on = !message.pending && !message.deleted && seq > 0;
    let opens = chat.topic_pressed(pane, seq).is_some();
    let is_taken = is_acted_on && chat.copy.is_some_and(|range| range.holds(pane, seq));
    let cell = div()
        .id(format!("chat-message-{id}"))
        .absolute()
        .inset_0()
        .role(view::Role::GridCell)
        .aria_label(heard)
        .aria_selected(topic.is_open || is_taken)
        .when(!opens, |cell| cell.cursor_default())
        .when(cells.on_the_words(), |cell| cell.aria_active_descendant())
        .on_click(press(pane, seq, cx));
    let cell = match is_acted_on && chat.opens_over() {
        true => with_its_menu(cell, pane, seq, cx),
        false => cell,
    };
    let has_the_menu = is_acted_on && chat.has_the_menu((pane, seq));
    let is_found = seq > 0 && chat.find_current() == Some(seq);
    let on_the_row = theme.on_any_ground();
    let theme = &on_the_row;
    let ground = if has_the_menu || chat.message_focused(pane, seq) {
        Some(theme.accent_soft)
    } else if topic.is_open {
        Some(theme.background)
    } else {
        (is_taken || is_found).then_some(theme.sidebar_raised)
    };
    let lit = theme.sidebar_raised;
    let under_the_bar = -design::bar_room(ladder.touch);
    let laid = div().id(format!("chat-message-{id}-ground"));
    let laid = laid.absolute().inset_0().right(under_the_bar);
    let laid = match ground {
        Some(ground) => laid.bg(ground),
        None => laid.group_hover(format!("chat-message-{id}-row"), move |laid| laid.bg(lit)),
    };
    let opened = topic.is_open.then(|| {
        let edge = div().absolute().left_0().top_0().bottom_0().w(px(2.));
        edge.bg(theme.accent)
    });
    let rule = div().absolute().left(EDGE).right(EDGE).bottom_0().h(px(1.));
    let on_its_way = in_flight(chat, message, theme).map(IntoElement::into_any_element);
    let head = head(message, &topic, on_its_way, theme, ladder);
    let weight = weight(topic.is_new);
    let words = div()
        .id(format!("chat-message-{id}-contents"))
        .text_type(ladder.body)
        .line_clamp(WORDS_IN_LINES)
        .font_weight(weight)
        .when(message.deleted || message.joined, |words| {
            words.text_color(theme.muted)
        })
        .child(topic.words);
    let newest = topic.newest.map(|newest| {
        let line = answered(newest, topic.is_new, theme, ladder);
        line.id(format!("chat-message-{id}-newest"))
    });
    let look = (theme, ladder);
    let under = accessory(chat, message, Slot::Under, pane, &cells, cx, look);
    let unsent = full::unsent(chat, message, cx, theme, ladder);
    div()
        .id(format!("chat-message-{id}-card"))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .px(EDGE)
        .py(space::MD)
        .child(laid)
        .children(opened)
        .child(cell)
        .child(head)
        .child(words)
        .children(newest)
        .children(under)
        .children(unsent)
        .child(rule.bg(theme.border))
        .into_any_element()
}

fn head(
    message: &ChatMessage,
    topic: &Topic,
    on_its_way: Option<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let face = design::face(topic.face.clone(), FACE, theme);
    let face = design::network_badge(face, message.home(), FACE.side, theme);
    let name = div()
        .flex_initial()
        .min_w_0()
        .font_weight(FontWeight::MEDIUM);
    let name = design::one_line(name.child(message.author.clone()), ladder);
    let said_at = message.time.map(|at| {
        let time = div().flex_none().text_type(ladder.secondary);
        time.text_color(theme.muted).child(design::clock(at))
    });
    let begins_new = topic.is_new && topic.newest.is_none();
    let begins_new = begins_new.then(|| new_mark(theme, ladder));
    let stands = topic.stands.as_ref().map(|stands| {
        let word = div().flex_none().text_type(ladder.secondary);
        word.text_color(stands.colour(theme))
            .child(stands.word.clone())
    });
    let ends = div().flex_none().ml_auto().flex().gap(space::SM);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.body)
        .child(face)
        .child(name)
        .children(said_at)
        .children(on_its_way)
        .child(ends.children(stands).children(begins_new))
}

fn answered(newest: Newest, is_new: bool, theme: &Theme, ladder: &Ladder) -> Div {
    let in_words = words::replies(newest.replies);
    let count = design::grouped(newest.replies);
    let (says, count) = match newest.says {
        Says::This { by, words } => (format!("{by}: {words}"), Some(count)),
        Says::Awaited => ("\u{200b}".to_owned(), Some(count)),
        Says::Nothing => (in_words, None),
    };
    let says = div().flex_1().min_w_0().child(says);
    let count = count.map(|count| div().flex_none().child(count));
    let ends = match is_new {
        true => Some(new_mark(theme, ladder)),
        false => count,
    };
    div()
        .w_full()
        .flex()
        .gap(space::LG)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(design::one_line(says, ladder))
        .children(ends)
}

fn new_mark(theme: &Theme, ladder: &Ladder) -> Div {
    let mark = div().flex_none().text_type(ladder.secondary);
    let mark = mark.font_weight(weight(true)).text_color(theme.accent);
    mark.child(words::NEW_TOPIC)
}

fn weight(is_new: bool) -> FontWeight {
    match is_new {
        true => FontWeight::MEDIUM,
        false => FontWeight::NORMAL,
    }
}
