//! The line over a pane's field while no AI account answers what is asked in it: why, and a press that
//! opens what ends it. It keeps its room, for it stands until somebody acts. The press comes right after
//! the words: the far end of a pane is where a view over the whole window may float.
use view::Stateful;
use view::design::{Ladder, space};
use view::prelude::*;

use super::{floating, full};
use crate::standstill::{Told, told};
use crate::{Conversation, Pane};

pub(crate) fn lines(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let told = told(chat, pane, cx);
    if told.is_empty() {
        return None;
    }
    let edge = full::edge_or(chat, pane, space::MD);
    let far_edge = match chat.floats {
        true => full::far_edge(chat),
        false => edge,
    };
    let lines = told.into_iter().map(|told| line(told, cx, theme, ladder));
    let lines: Vec<_> = lines.collect();
    let lines = div()
        .flex_none()
        .pl(edge)
        .pr(far_edge)
        .pt(space::SM)
        .when(chat.floats, |lines| lines.pt_0().pb(floating::UNDER))
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(lines);
    Some(lines.into_any_element())
}

fn line(
    told: Told,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let Told {
        provider,
        said,
        step,
        link,
    } = told;
    let id = format!("chat-standstill-{provider}");
    let step = link.map(|link| {
        let opens = link.clone();
        let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.open_in_pane(opens.clone(), cx);
        });
        design::button(format!("{id}-step"), step, ladder, theme, open).leads_to(Some(link))
    });
    div()
        .id(id)
        .p(space::SM)
        .bg(theme.warning_soft)
        .text_color(theme.warning)
        .text_type(ladder.secondary)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(div().min_w_0().child(said))
        .children(step)
}
