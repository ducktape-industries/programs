//! Human live presence and explicit hold presentation in the current pane.
use conversations_contract::Holder;
use conversations_contract::Principal;
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use crate::listing::answering_key;
use crate::typing::Typist;
use crate::ui::columns::Told;
use crate::{Conversation, Pane, words};

pub(crate) fn name(chat: &Conversation, author: &Principal) -> String {
    chat.names().member(author)
}

// who is answering under the root `id`, on its reply row in the channel; none when nobody is
pub(crate) fn mark(id: &str, names: &[String], theme: &Theme) -> Option<Stateful<Div>> {
    let (names, doing) = words::answering_under(names)?;
    let lit = div().id("doing").child(doing);
    let mark = div()
        .id(format!("chat-message-{id}-answering"))
        .role(Role::Group)
        .aria_label(format!("{names} {doing}"))
        .flex()
        .gap(design::space::XXS)
        .child(names)
        .child(design::gleams(lit, theme.foreground, theme));
    Some(mark)
}

/// The head the post they type will have.
pub(crate) struct Head {
    pub(crate) face: AnyElement,
    pub(crate) name: Type,
    pub(crate) least_height: Rems,
    pub(crate) told: Told,
}

impl Head {
    pub(crate) fn beside_the_words(face: AnyElement, name: Type) -> Self {
        Self {
            face,
            name,
            least_height: Rems(0.),
            told: Told::BesideTheName,
        }
    }
}

pub(crate) fn row(
    chat: &Conversation,
    draft: &Typist,
    (theme, ladder): (&Theme, &Ladder),
    frame: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    head: Head,
    held: Option<Stateful<Div>>,
) -> AnyElement {
    let name = name(chat, &draft.author);
    let doing = words::TYPING;
    let label = words::typing(&name);
    let key = format!("chat-{}", answering_key(draft));
    let typing = div()
        .id("typing")
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(doing);
    let name = div()
        .text_type(head.name)
        .font_weight(FontWeight::MEDIUM)
        .child(name);
    let author = div().min_h(head.least_height).flex();
    let author = match head.told {
        Told::BesideTheName => {
            let typing = design::on_baseline(typing, ladder.caption.size, head.name.size);
            (author.flex_wrap().items_center().gap(design::space::SM))
                .child(name)
                .child(design::dots_after(typing, theme))
        }
        Told::UnderTheName => (author.flex_col())
            .child(name)
            .child(design::dots_after(typing, theme)),
    };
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
        .role(Role::Group)
        .aria_label(label);
    frame(row).child(head.face).child(column).into_any_element()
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
        .role(Role::Group)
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
