//! The line a folded run of messages stands behind, one press from the messages themselves: a program's run is a
//! quiet button, and what agents said to one another a line in the words' column, their faces before their names and
//! under them, as far as it fits, the last that was said, which tells how it came out; and who saw that line has read
//! what is behind it.
use conversations_contract::Principal;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Rems};

use super::columns::Columns;
use crate::bursts::{Burst, Of};
use crate::in_place::toggles;
use crate::{Conversation, Pane, words};

const SMALL_FACE: Rems = design::rem(18.);
const FACES_LAP: Rems = design::rem(-6.);
const MOST_FACES: usize = 4;

pub(crate) fn said(chat: &Conversation, burst: &Burst, unfolded: bool) -> String {
    match &burst.of {
        Of::Program { name, failures } => {
            words::program_burst(name, burst.count, *failures, unfolded)
        }
        Of::Agents { who, until } => {
            let names: Vec<String> = who.iter().map(|one| chat.names().member(one)).collect();
            words::agents_burst(&names, burst.count, *until)
        }
    }
}

fn last_said(chat: &Conversation, pane: Pane, burst: &Burst) -> Option<String> {
    let messages = chat.messages(pane);
    let last = messages
        .iter()
        .rfind(|message| message.seq == *burst.held.end())?;
    let words = crate::message::quoted(last, chat.names());
    let on_one_line: Vec<&str> = words.split_whitespace().collect();
    (!on_one_line.is_empty()).then(|| words::last_said(&last.author, &on_one_line.join(" ")))
}

pub(crate) fn row(
    chat: &Conversation,
    pane: Pane,
    burst: Burst,
    original: Option<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = burst.id.clone();
    let click = toggles(move |chat, cx| chat.toggle_burst(pane, &id, cx), cx);
    let label = said(chat, &burst, burst.expanded);
    let toggle = format!("chat-burst-{}-toggle", burst.id);
    let is_folded_talk = matches!(burst.of, Of::Agents { .. }) && !burst.expanded;
    let read = is_folded_talk
        .then(|| chat.reads_on_sight(pane, &burst.id, (pane.root(), burst.held.clone()), cx))
        .flatten();
    let disclosure = match &burst.of {
        Of::Program { .. } => {
            let button = design::button(toggle, label, ladder, theme, click)
                .kind(design::Kind::Quiet)
                .small();
            let line = div().flex().items_start().px(space::BLOCK).child(button);
            line.into_any_element()
        }
        Of::Agents { who, .. } => {
            let columns = Columns::of(chat, pane, ladder);
            let last = is_folded_talk
                .then(|| last_said(chat, pane, &burst))
                .flatten();
            let heard = words::with_state(&label, last.as_deref());
            let who_talked = div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(small_faces(chat, who, theme))
                .child(div().min_w_0().child(label))
                .child(design::drop_mark(burst.expanded, ladder.icon_row));
            let line = div()
                .id(toggle)
                .w_full()
                .flex()
                .flex_col()
                .justify_center()
                .gap(space::XXS)
                .pl(columns.words())
                .pr(columns.edge)
                .py(space::XS)
                .when(ladder.touch, |line| line.min_h(ladder.hit))
                .role(Role::Button)
                .aria_label(heard)
                .aria_expanded(burst.expanded)
                .focusable()
                .on_click(click)
                .consumes_click()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(who_talked)
                .children(last.map(|last| div().truncate().child(last)));
            design::pressed_row(line, ladder).into_any_element()
        }
    };
    div()
        .id(format!("chat-burst-{}", burst.id))
        .role(Role::Group)
        .aria_expanded(burst.expanded)
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .children(read)
        .child(disclosure)
        .children(original)
        .into_any_element()
}

pub(crate) fn beside_the_line(
    chat: &Conversation,
    pane: Pane,
    message: AnyElement,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let held = div()
        .w_full()
        .border_l_1()
        .border_color(theme.border_strong)
        .child(message);
    div()
        .w_full()
        .pl(Columns::of(chat, pane, ladder).under_the_face())
        .child(held)
        .into_any_element()
}

pub(super) fn small_faces(chat: &Conversation, who: &[Principal], theme: &Theme) -> Div {
    let faces = who.iter().take(MOST_FACES).enumerate().map(|(at, one)| {
        div()
            .flex_none()
            .when(at > 0, |held| held.ml(FACES_LAP))
            .child(design::face(chat.faces().by(one), SMALL_FACE, theme))
    });
    div().flex_none().flex().items_center().children(faces)
}
