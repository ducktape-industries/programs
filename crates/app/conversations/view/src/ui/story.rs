//! An agent's part of a conversation as a story (`crate::story`), the same parts on both designs:
//! over an answer's words the line its steps fold into and what it made as cards, after its writer's
//! name how the agent stands until the message lands, and at the timeline's end an agent at work, how it
//! stands and its steps with the one under way last.
use agents_trait::Work;
use view::design::{Ladder, Rim, Stirs, Type};
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Rems, Stateful};
use working_view::{Doing, Shown, steps};

use crate::message::ChatMessage;
use crate::origins::WIDEST;
use crate::story::Led;
use crate::ui::columns::ORIGIN_YIELDS;
use crate::{Control, Conversation, Pane, words};

const CARDS: usize = 3;
/// The least a head keeps of how an agent stands: "Writing" is still read whole.
const STANDS_IN: Rems = design::rem(48.);

/// Makes one control of a message's story pressable, as its row's design does.
pub(crate) type Press<'a> =
    &'a mut dyn FnMut(String, Control, Stateful<Div>, &mut Context<Conversation>) -> AnyElement;

type Look<'a> = (&'a Theme, &'a Ladder);

fn steps_key(id: &str) -> String {
    format!("{id}-steps")
}

pub(crate) fn steps_open(chat: &Conversation, message: &str) -> bool {
    chat.opened(&steps_key(&format!("chat-message-{message}")))
}

fn cards_key(id: &str) -> String {
    format!("{id}-made")
}

fn message_id(message: &ChatMessage) -> String {
    format!("chat-message-{}", message.id)
}

fn log_of(led: &Led) -> Control {
    Control::Work {
        agent: led.agent,
        conversation: led.conversation,
    }
}

/// The links of what an agent made on its way to this message, each drawn as a card.
pub(crate) fn made<'a>(chat: &Conversation, message: &'a ChatMessage) -> &'a [String] {
    let embeds = crate::markup::embeds_links(Some(&message.from), chat.host_draws_embeds);
    match message.led.as_ref().filter(|_| embeds) {
        Some(led) => &led.made,
        None => &[],
    }
}

fn cards_folded(chat: &Conversation, message: &ChatMessage) -> usize {
    let key = cards_key(&message_id(message));
    match chat.opened(&key) {
        true => 0,
        false => made(chat, message).len().saturating_sub(CARDS),
    }
}

/// The controls of a message's story, in the order they are drawn.
pub(crate) fn controls(chat: &Conversation, message: &ChatMessage) -> Vec<Control> {
    let mut controls = Vec::new();
    let Some(led) = &message.led else {
        return controls;
    };
    let id = message_id(message);
    if led.taken > 0 {
        let key = steps_key(&id);
        let open = chat.opened(&key);
        controls.push(Control::Unfold(key));
        controls.extend(open.then(|| log_of(led)));
    }
    let more = cards_folded(chat, message) > 0;
    controls.extend(more.then(|| Control::Unfold(cards_key(&id))));
    controls
}

/// What stands over a message's words: the steps that led to them and what those made.
pub(crate) fn over_the_words(
    chat: &Conversation,
    message: &ChatMessage,
    press: Press,
    cx: &mut Context<Conversation>,
    look: Look,
) -> Vec<AnyElement> {
    let Some(led) = &message.led else {
        return Vec::new();
    };
    let id = message_id(message);
    (folded(chat, &id, led, press, cx, look).into_iter())
        .chain(cards(chat, message, press, cx, look))
        .collect()
}

/// How the agent stands whose answer is being written here, as a head says it right after its name, on
/// the baseline of a text as large as `beside`. Where the agent wrote from takes that place with the
/// message, so no line goes from over the words, and what a phone's head says last may lie under the
/// quickchat circle. It is cut as those words are, so a head is as tall however long it is.
pub(crate) fn by_the_name(
    chat: &Conversation,
    message: &ChatMessage,
    beside: Rems,
    (theme, ladder): Look,
) -> Option<Stateful<Div>> {
    let led = message.led.as_ref().filter(|_| message.is_written())?;
    let (said, ink) = writes(chat, message, led, theme);
    let said = stands(&message_id(message), said, ink, ladder.secondary);
    let said = design::on_baseline(said, ladder.secondary.size, beside);
    let said = said.min_w(STANDS_IN).max_w(WIDEST);
    Some(said.flex_shrink(ORIGIN_YIELDS).truncate())
}

/// How the agent that writes a message stands. Words that may give way stay while it does something
/// else, which is said then.
fn writes(chat: &Conversation, message: &ChatMessage, led: &Led, theme: &Theme) -> (String, Hsla) {
    let writing = || (words::WRITING.to_owned(), theme.highlight);
    if !message.may_give_way() {
        return writing();
    }
    match crate::working::doing(chat, led.conversation) {
        None | Some(Doing::Writing) => writing(),
        Some(doing) => held_up(chat, led.conversation, &doing, theme)
            .unwrap_or_else(|| (design::capital(&doing.act()), theme.highlight)),
    }
}

/// How an agent stands that can't go on by itself.
pub(super) fn held_up(
    chat: &Conversation,
    conversation: u64,
    doing: &Doing,
    theme: &Theme,
) -> Option<(String, Hsla)> {
    match doing {
        Doing::Unanswered | Doing::Reaching { .. } => {
            Some((design::capital(&doing.words()), theme.muted))
        }
        Doing::Waiting => Some((waiting(chat, conversation), theme.muted)),
        Doing::Stopped => Some((words::STOPPED.to_owned(), theme.danger)),
        _ => None,
    }
}

fn stands(id: &str, said: String, ink: Hsla, of: Type) -> Stateful<Div> {
    div()
        .id(format!("{id}-stands"))
        .text_type(of)
        .text_color(ink)
        .child(said)
}

fn folded(
    chat: &Conversation,
    id: &str,
    led: &Led,
    press: Press,
    cx: &mut Context<Conversation>,
    (theme, ladder): Look,
) -> Option<AnyElement> {
    if led.taken == 0 {
        return None;
    }
    let key = steps_key(id);
    let open = chat.opened(&key);
    let said = steps::said(led.taken, led.took);
    let line = steps::folded(key.clone(), said.clone(), open, theme, ladder)
        .aria_label(said)
        .aria_expanded(open);
    let held = format!("{key}-held");
    let line = press(key.clone(), Control::Unfold(key), line, cx);
    let under = open.then(|| {
        let log = format!("{id}-log");
        let link = steps::log(log.clone(), theme, ladder);
        div()
            .pt(design::space::XXS)
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .child(steps::all(&led.steps, theme, ladder))
            .child(as_wide_as_it_is(press(log, log_of(led), link, cx)))
    });
    let drawn = div()
        .flex()
        .flex_col()
        .child(as_wide_as_it_is(line))
        .child(design::unfolded(held, under));
    Some(drawn.into_any_element())
}

fn cards(
    chat: &Conversation,
    message: &ChatMessage,
    press: Press,
    cx: &mut Context<Conversation>,
    (theme, ladder): Look,
) -> Option<AnyElement> {
    let made = made(chat, message);
    if made.is_empty() {
        return None;
    }
    let key = cards_key(&message_id(message));
    let more = cards_folded(chat, message);
    let shown = made.iter().take(made.len() - more).enumerate();
    let shown: Vec<AnyElement> = shown
        .map(|(at, link)| {
            let id = format!("{key}-{at}");
            let under = super::embedded::Under::default();
            super::embedded::view(chat, id, link.clone(), under, cx, theme, ladder)
        })
        .collect();
    let more = (more > 0).then(|| {
        let line = div()
            .id(key.clone())
            .text_type(ladder.secondary)
            .text_color(theme.foreground)
            .child(words::more_made(more));
        as_wide_as_it_is(press(key.clone(), Control::Unfold(key), line, cx))
    });
    let drawn = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(shown)
        .children(more);
    Some(drawn.into_any_element())
}

/// An agent at work here as the message it is about to write, none where its mark stands as a chip.
pub(crate) fn at_work(
    chat: &Conversation,
    pane: Pane,
    (work, shown): (&Work, &Shown),
    cx: &mut Context<Conversation>,
    look: Look,
) -> Option<AnyElement> {
    let now = chat.now(pane, work)?;
    let (theme, ladder) = look;
    let id = format!("chat-work-{}", shown.key);
    let agent = conversations_contract::Principal::Account(shown.agent);
    let stands_still = matches!(
        shown.doing,
        Doing::Unanswered | Doing::Waiting | Doing::Stopped
    );
    let under_way = !stands_still;
    let face = {
        let size = match cx.touch() {
            true => ladder.avatar,
            false => super::message::corners(),
        };
        let stirs = under_way.then_some(Stirs::AtWork { called: false });
        let worn = chat.faces().stirring(shown.agent, stirs);
        let face = design::stirring(worn, size, theme);
        let rim = under_way.then_some(Rim::Runs);
        let face = design::rimmed(format!("{id}-face"), face, size, rim, theme);
        div()
            .flex_none()
            .when(cx.touch(), |face| face.h(ladder.hit))
            .flex()
            .items_center()
            .child(face)
    };
    let name = div()
        .id(format!("{id}-name"))
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(shown.name.clone());
    let badge = chat.names().badge(&agent).map(|label| {
        let id = format!("{id}-badge");
        design::badge(id, label, ladder, theme.highlight, theme.highlight_soft)
    });
    let (said, ink) = held_up(chat, shown.conversation, &shown.doing, theme)
        .unwrap_or_else(|| (words::working_since(now.since, cx), theme.highlight));
    let press: Press = &mut |_, control, drawn, cx| pressed(chat, control, drawn, cx);
    let steps = match under_way {
        true => Some(steps_under_way(&id, shown, &now, press, cx, look)),
        false => folded(chat, &id, &now.led, press, cx, look),
    };
    let stopped = (shown.doing == Doing::Stopped)
        .then(|| stopped(chat, &id, shown.agent, shown.conversation, cx, look));
    let column = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(design::space::SM)
                .child(name)
                .children(badge),
        )
        .child(stands(&id, said, ink, ladder.secondary))
        .children(steps)
        .children(stopped);
    let row = div()
        .id(id)
        .role(Role::Group)
        .aria_label(shown.said())
        .w_full()
        .flex()
        .gap(design::space::MD)
        .pt(design::space::MD)
        .child(face)
        .child(column);
    Some(row.into_any_element())
}

fn waiting(chat: &Conversation, conversation: u64) -> String {
    match hold_of(chat, conversation) {
        Some(hold) => words::waiting(&hold),
        None => words::WAITING.to_owned(),
    }
}

fn hold_of(chat: &Conversation, conversation: u64) -> Option<String> {
    let mut holds = chat.holds_here();
    let (_, hold) = holds.find(|(held, _)| *held == conversation)?;
    Some(chat.hold_said(&hold))
}

/// What the agent waits for whose answer is being written here, as its head says it (`by_the_name`).
pub(crate) fn waits_for(chat: &Conversation, message: &ChatMessage) -> Option<String> {
    let led = message.led.as_ref().filter(|_| message.is_written())?;
    hold_of(chat, led.conversation)
}

fn steps_under_way(
    id: &str,
    shown: &Shown,
    now: &crate::story::Now,
    press: Press,
    cx: &mut Context<Conversation>,
    (theme, ladder): Look,
) -> AnyElement {
    let key = steps_key(id);
    let (taken, doing) = (&now.led.steps, &shown.doing);
    let drawn = steps::under_way(taken, doing, None, now.watched, theme, ladder);
    let drawn = div().id(key.clone()).aria_label(steps::LOG).child(drawn);
    as_wide_as_it_is(press(key, log_of(&now.led), drawn, cx)).into_any_element()
}

/// That its model did not answer, and the press to its conversation, where it is asked again.
pub(super) fn stopped(
    chat: &Conversation,
    id: &str,
    agent: u64,
    conversation: u64,
    cx: &mut Context<Conversation>,
    (theme, ladder): Look,
) -> AnyElement {
    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.open_work(agent, conversation, cx);
    });
    let open = design::button(
        format!("{id}-again"),
        words::OPEN_TO_TRY_AGAIN,
        ladder,
        theme,
        open,
    )
    .small()
    .leads_to(chat.work_link(agent, conversation));
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(design::space::SM)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::MODEL_DID_NOT_ANSWER),
        )
        .child(open)
        .into_any_element()
}

// a press is the width of what it says, in a column that stretches what it holds
pub(super) fn as_wide_as_it_is(pressed: AnyElement) -> Div {
    div().flex().max_w_full().child(pressed)
}

/// The agent's work a press of a story opens.
pub(crate) fn leads_to(chat: &Conversation, control: &Control) -> Option<String> {
    match control {
        Control::Work {
            agent,
            conversation,
        } => chat.work_link(*agent, *conversation),
        _ => None,
    }
}

pub(crate) fn pressed(
    chat: &Conversation,
    control: Control,
    drawn: Stateful<Div>,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let link = leads_to(chat, &control);
    let press = cx.listener(move |chat, click: &ClickEvent, window, cx| match &control {
        Control::Unfold(key) => {
            let opens = chat.toggle_opened(key, cx);
            let from = chat.layout.pressed_by(click);
            chat.stands_as_it_opens(opens, from, window);
        }
        Control::Work {
            agent,
            conversation,
        } => chat.open_work(*agent, *conversation, cx),
        _ => {}
    });
    drawn
        .min_w_0()
        .role(Role::Button)
        .focusable()
        .when_some(link, |drawn, link| drawn.resource(link))
        .on_click(press)
        .consumes_click()
        .into_any_element()
}
