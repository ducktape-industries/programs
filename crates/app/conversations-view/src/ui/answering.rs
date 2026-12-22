//! Human live presence and explicit hold presentation in the current pane.
use chat_contract::Principal;
use conversations_contract::Holder;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::listing::answering_key;
use crate::typing::Typist;
use crate::{Conversation, Pane, words};

pub(crate) fn name(chat: &Conversation, author: &Principal) -> String {
    match (chat.names.ready(), author) {
        (Some(names), author) => names.member(author),
        (None, Principal::Account(_)) => String::new(),
        (None, Principal::Root) => "the system".to_owned(),
    }
}

pub(crate) fn agent(chat: &Conversation, author: &Principal) -> bool {
    chat.names
        .ready()
        .is_some_and(|names| crate::message::agent(names, author))
}

// who is answering under the root `id`, on its reply row in the channel; none when nobody is
pub(crate) fn mark(id: &str, names: &[String], theme: &Theme) -> Option<Stateful<Div>> {
    let (names, doing) = words::answering_under(names)?;
    let breathes = div().id("doing").child(doing);
    let mark = div()
        .id(format!("chat-message-{id}-answering"))
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(format!("{names} {doing}"))
        .flex()
        .gap(design::space::XXS)
        .child(names)
        .child(design::breathing(breathes, theme.foreground, theme));
    Some(mark)
}

pub(crate) fn row(
    chat: &Conversation,
    draft: &Typist,
    (theme, ladder): (&Theme, &Ladder),
    frame: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    face: AnyElement,
    held: Option<Stateful<Div>>,
) -> AnyElement {
    let name = name(chat, &draft.author);
    let doing = words::TYPING;
    let label = format!("{name} {doing}");
    let key = format!("chat-{}", answering_key(draft));
    let typing = design::dots_after(
        div()
            .id("typing")
            .text_type(ladder.caption)
            .map(|said| design::on_baseline(said, ladder.caption.size, ladder.body.size))
            .text_color(theme.muted)
            .child(doing),
        doing,
        theme,
    );
    let author = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .text_type(ladder.body)
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .child(typing);
    let column = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(author)
        .children(held);
    let row = div()
        .id(key)
        .w_full()
        .flex()
        .gap(design::space::MD)
        .py(design::space::SM)
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(label);
    frame(row).child(face).child(column).into_any_element()
}

pub(crate) fn busy(
    chat: &Conversation,
    pane: Pane,
    holder: &Holder,
    (theme, ladder): (&Theme, &Ladder),
    frame: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let who = name(chat, &holder.principal);
    frame(hold(chat, pane, holder, Some(&who), (theme, ladder), cx)).into_any_element()
}

pub(crate) fn hold(
    chat: &Conversation,
    pane: Pane,
    holder: &Holder,
    who: Option<&str>,
    (theme, ladder): (&Theme, &Ladder),
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    let said = words::busy(who, chat.post_debug.block(holder.height));
    let (id, thread) = match pane {
        Pane::Timeline => ("chat-busy-timeline", None),
        Pane::Thread(root) => ("chat-busy-thread", Some(root)),
    };
    let line = div()
        .id(id)
        .w_full()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .py(design::space::SM)
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(said.clone())
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(said),
        );
    if !chat.may_write() {
        return line;
    }
    let channel_id = chat.room_id();
    let broke = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        let channel_id = channel_id.clone();
        chat.submit(
            conversations_contract::Op::Break {
                resource: crate::place::resource(&channel_id),
                thread,
            },
            cx,
        );
    });
    let button = design::button(format!("{id}-break"), words::BREAK, ladder, theme, broke);
    line.child(button.small())
}
