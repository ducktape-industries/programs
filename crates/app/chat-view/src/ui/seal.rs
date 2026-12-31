//! What a room shows of its seal, alike on a desktop and a phone: the line over its conversation, and
//! with an agent, in the details, who can read it and what the agent noted.
use chat_contract::{Kind, Principal};
use sealed_talk_trait::NotAnswered;
use view::accounts::Holder;
use view::design::{Kind as Look, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::button;
use crate::state::Press;
use crate::talk::{Computer, Talk};
use crate::{Chat, words};

fn muted(said: impl Into<SharedString>, theme: &Theme) -> Div {
    let said: SharedString = said.into();
    div()
        .min_w_0()
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(said)
}

fn agent(chat: &Chat, talk: &Talk) -> String {
    chat.names().member(&Principal::Account(talk.stands.agent))
}

/// What the line offers beside its words.
enum Offers {
    Nothing,
    ToAskAgain,
    WhoReads,
}

fn said(chat: &Chat) -> Option<(String, Offers)> {
    if let Some(said) = crate::sealing::header_line(chat) {
        return Some((said, Offers::Nothing));
    }
    let talk = chat.talk()?;
    let Some(why) = &talk.stands.stopped else {
        return Some((words::SEALED_TALK.to_owned(), Offers::WhoReads));
    };
    let offers = match why {
        NotAnswered::Failed(_) => Offers::ToAskAgain,
        _ => Offers::Nothing,
    };
    Some((words::has_no_answer(&agent(chat, talk), why), offers))
}

pub(crate) fn line(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let (said, offers) = said(chat)?;
    Some(drawn(chat, said, &offers, cx, theme, ladder))
}

/// The line as a phone's room has it, between two rules. The press that shows who reads is as tall as a
/// finger there, which is room enough around its words; whatever else the line ends on has none of its own.
pub(crate) fn band(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let (said, offers) = said(chat)?;
    let under = match offers {
        Offers::WhoReads => rems(0.),
        Offers::Nothing | Offers::ToAskAgain => design::space::SM,
    };
    let line = drawn(chat, said, &offers, cx, theme, ladder);
    let line = line.px(design::space::BLOCK).pt(design::space::SM);
    let line = line.gap_y(under).pb(under);
    Some(line.border_b_1().border_color(theme.border))
}

fn drawn(
    chat: &Chat,
    said: String,
    offers: &Offers,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let press = match offers {
        Offers::Nothing => None,
        Offers::ToAskAgain => Some(ask_again(chat, cx, theme, ladder).into_any_element()),
        Offers::WhoReads => Some(who_reads(cx, theme, ladder).into_any_element()),
    };
    div()
        .id("chat-room-seal")
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(muted(said, theme))
        .children(press)
}

fn who_reads(cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> impl IntoElement + use<> {
    let who = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        if chat.details.is_none() {
            chat.toggle_details(cx);
        }
        cx.notify();
    });
    let who = button("chat-room-who", words::WHO_CAN_READ, ladder, theme, who);
    who.kind(Look::Quiet).flush().small()
}

fn ask_again(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let again = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.ask_the_agent_again(cx));
    let again = button(
        "chat-room-ask-again",
        words::ASK_AGAIN,
        ladder,
        theme,
        again,
    );
    again.small().busy(chat.is_on_its_way(Press::AskAgain))
}

/// Whose a computer is: its owner's, or the manager's of an account that is the computer itself.
fn whose(chat: &Chat, computer: &Computer) -> Option<u64> {
    let owner = computer.owner?;
    if chat.names().holder(&computer.node) != Holder::Account(owner) {
        return Some(owner);
    }
    match chat.names().kind(&Principal::Account(owner)) {
        Some(Kind::Program { manager, .. }) => Some(*manager).filter(|manager| *manager != owner),
        _ => None,
    }
}

/// Empty until its names are read, so that no line moves as they come.
fn named(chat: &Chat, computer: &Computer) -> String {
    let member = |account| {
        let name = chat.names().member(&Principal::Account(account));
        Some(name).filter(|name| !name.is_empty())
    };
    let name = match chat.names().holder(&computer.node) {
        Holder::Coming => None,
        Holder::Account(account) => member(account),
        Holder::Nobody => Some(design::short_hex(&abi::hex(&computer.node))),
    };
    let owner = whose(chat, computer);
    let owned = owner.map(member);
    match (name, owned) {
        (Some(name), None) => words::computer(None, &name),
        (Some(name), Some(Some(owner))) => words::computer(Some(&owner), &name),
        (None, _) | (_, Some(None)) => String::new(),
    }
}

fn head(id: &'static str, said: Words, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
    design::row_title(said, ladder, theme)
        .id(id)
        .font_weight(FontWeight::MEDIUM)
        .role(Role::Heading)
        .aria_level(2)
}

fn who_can_read(chat: &Chat, talk: &Talk, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let agent = agent(chat, talk);
    let reader = |title: SharedString, about: Vec<SharedString>| {
        let about = about.into_iter().map(|about| muted(about, theme));
        div()
            .flex()
            .flex_col()
            .child(design::row_title(title, ladder, theme))
            .children(about)
    };
    let computers = talk.computers.iter();
    let computers = computers.map(|computer| named(chat, computer).into());
    let how = match talk.computers.is_empty() {
        true => words::NO_COMPUTER_ANSWERS,
        false => words::READS_WHILE_IT_WORKS,
    };
    let how = SharedString::from(how.said());
    let title = "chat-details-readers-title";
    design::section(theme)
        .id("chat-details-readers")
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(head(title, words::WHO_CAN_READ, ladder, theme))
        .child(reader(
            words::YOU_READ.said().into(),
            vec![words::on_your_devices(&agent).into()],
        ))
        .child(reader(
            words::COMPUTER_THAT_ANSWERS.said().into(),
            computers.chain([how]).collect(),
        ))
        .child(reader(
            talk.stands.provider.clone().into(),
            vec![words::runs_the_model(&agent).into()],
        ))
        .child(muted(words::EVERYONE_ELSE_SEES, theme))
        .child(muted(words::everyone_still_reads(&agent), theme))
}

fn notes(
    chat: &Chat,
    talk: &Talk,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let notes = talk.stands.notes.as_ref()?;
    let clear = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.clear_notes(cx));
    let id = "chat-details-clear-notes";
    let clear = button(id, words::CLEAR_NOTES, ladder, theme, clear);
    let clear = clear.small().busy(chat.is_on_its_way(Press::ClearNotes));
    let lines = notes.lines().map(|line| div().child(line.to_owned()));
    let lines = div()
        .flex()
        .flex_col()
        .text_type(ladder.body)
        .children(lines);
    let notes = design::section(theme)
        .id("chat-details-notes")
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(head(
            "chat-details-notes-title",
            words::NOTES,
            ladder,
            theme,
        ))
        .child(muted(words::notes_about(&agent(chat, talk)), theme))
        .child(lines)
        .child(div().flex().child(clear));
    Some(notes)
}

/// Who can read the open room, one by one, and what its agent noted, where it is one with an agent.
pub(crate) fn readers(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let Some(talk) = chat.talk() else {
        return Vec::new();
    };
    let who = who_can_read(chat, talk, theme, ladder);
    let noted = notes(chat, talk, cx, theme, ladder);
    let sections = std::iter::once(who).chain(noted);
    sections.map(IntoElement::into_any_element).collect()
}
