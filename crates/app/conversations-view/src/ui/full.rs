//! Words at their whole width (`Given::full_width`), under a finger and a pointer alike: the reader's
//! own words alone have a ground, at the right with their time at its left, or under it where they
//! need that room; anyone else's stand bare under a face and a name, a figure between two rules, and
//! what opens in a line. Two that stand bare one under the other are parted by a line.
use conversations_contract::MsgRow;
use fence_view::Stance;
use view::design::{Face, Ladder, space};
use view::prelude::*;
use view::{Div, Hsla, Rems, Stateful};

use super::{floating, message};
use crate::markup::{Drawn, Part, shows_a_figure};
use crate::message::{ChatMessage, Lay, Parting};
use crate::quoting::QUOTED_SOURCE;
use crate::{Conversation, Pane};

/// Under what stands beside a box, so it ends where the last line in the box does.
pub(crate) const UNDER_ASIDE: Rems = space::XXS;
pub(super) const FACE: Face = Face::of(32.);
pub(super) const NAME: Rems = design::text::SECTION;
pub(crate) const COLUMN: Rems = design::rem(768.);
pub(super) const TURN: Rems = space::LG;
/// The room over and under words that stand in a box.
pub(super) const IN_A_BOX: Rems = space::SM;

pub(crate) fn is_own(chat: &Conversation, message: &ChatMessage) -> bool {
    chat.full_width && message.is_said_by(chat.me().as_ref())
}

pub(crate) fn hands_over_at_the_right(chat: &Conversation, message: &ChatMessage) -> bool {
    is_own(chat, message) && !chat.floats
}

pub(crate) fn on_its_side(thing: Stateful<Div>, at_the_right: bool) -> Stateful<Div> {
    thing.when(at_the_right, Styled::ml_auto)
}

pub(crate) fn quote_on_its_side(
    chat: &Conversation,
    id: String,
    quoted: Option<&MsgRow>,
    at_the_right: bool,
) -> Stateful<Div> {
    let source = format!("{id}{QUOTED_SOURCE}");
    let takes_the_line = |row: &MsgRow| shows_a_figure(chat, &source, &row.blocks, &row.author);
    let hugs = at_the_right && !quoted.is_some_and(takes_the_line);
    on_its_side(div().id(id).max_w_full(), hugs)
}

impl Conversation {
    pub(crate) fn laid_out(&self, pane: Pane) -> Lay {
        if !self.full_width {
            return Lay::BesideFaces;
        }
        Lay::WholeWidth {
            reader: self.me(),
            root: pane.root(),
            has_older: self.has_older(pane),
        }
    }

    fn has_older(&self, pane: Pane) -> bool {
        self.room.as_ref().is_some_and(|room| match pane {
            Pane::Timeline => room.has_older,
            Pane::Thread(root) => (room.threads.get(root)).is_some_and(|thread| thread.has_older),
        })
    }

    fn is_read_whole(&self, pane: Pane) -> bool {
        let has_newer = self.room.as_ref().is_some_and(|room| match pane {
            Pane::Timeline => room.landed,
            Pane::Thread(root) => (room.threads.get(root)).is_some_and(|thread| thread.has_newer),
        });
        !self.has_older(pane) & !has_newer
    }

    pub(super) fn holding(&self, pane: Pane, read: usize, list: Stateful<Div>) -> Stateful<Div> {
        list.when(self.is_read_whole(pane), |list| list.aria_size_of_set(read))
    }

    pub(super) fn placed(&self, pane: Pane, at: usize, row: Stateful<Div>) -> Stateful<Div> {
        row.when(self.is_read_whole(pane), |row| {
            row.aria_position_in_set(at + 1)
        })
    }
}

pub(super) fn held_in(pane: Pane) -> &'static str {
    match pane {
        Pane::Timeline => say!(messages),
        Pane::Thread(_) => say!(replies),
    }
}

// Below a message the line begins at the replies' faces: one begun at the timeline would read as a
// branch of it.
pub(super) fn parting(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    theme: &Theme,
) -> Option<AnyElement> {
    let part = "parting";
    if chat.floats {
        return None;
    }
    let parting = div().id(format!("chat-message-{}-{part}", message.id));
    let parting = match chat.hangs(pane) {
        true => parting.ml(edge(chat, pane)),
        false => parting.w_full(),
    };
    let parting = match message.parting {
        Parting::Nothing => return None,
        Parting::Space => parting.h(space::SM),
        Parting::Line => (parting.h(space::BLOCK))
            .border_b_1()
            .border_color(theme.border_strong),
    };
    let none = (Rems(0.), Rems(0.));
    let took = message.took.head;
    Some(message::taken(took, (&message.id, part), none, parting))
}

pub(super) fn edge(chat: &Conversation, pane: Pane) -> Rems {
    if chat.floats {
        return floating::CLEAR;
    }
    match (chat.layout.narrow(), chat.hangs(pane)) {
        (true, _) => space::SM,
        (false, true) => space::LG,
        (false, false) => space::BLOCK,
    }
}

pub(super) fn far_edge(chat: &Conversation) -> Rems {
    if chat.floats {
        return floating::clear_beside_the_bar(&chat.layout.ladder);
    }
    match chat.layout.narrow() {
        true => space::SM,
        false => space::BLOCK,
    }
}

pub(super) fn inset<E: Styled>(row: E, chat: &Conversation, pane: Pane) -> E {
    row.pl(edge(chat, pane)).pr(far_edge(chat))
}

pub(super) fn edge_or(chat: &Conversation, pane: Pane, beside_faces: Rems) -> Rems {
    match chat.full_width {
        true => edge(chat, pane),
        false => beside_faces,
    }
}

pub(super) fn aside(theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .max_w_full()
        .flex_none()
        .pb(UNDER_ASIDE)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
}

pub(super) fn room_for_the_time_it_lands_with(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
) -> Vec<Div> {
    let will_land = message.time.is_none() && !message.failed;
    let messages = chat.messages(pane);
    let landed = messages.iter().rfind(|landed| landed.time.is_some());
    let Some(landed) = landed.filter(|_| will_land) else {
        return Vec::new();
    };
    let block = chat.post_debug.block(landed.height);
    let block = block.filter(|_| !chat.layout.ladder.touch);
    let time = landed.time.map(design::clock);
    let time = time.map(|time| time_before(time, block.is_some()));
    let time = time.map(|time| div().whitespace_nowrap().child(time));
    let block = block.map(|height| design::link_box(block_said(height), &chat.layout.ladder));
    let held = time.into_iter().chain(block);
    held.map(|held| held.invisible()).collect()
}

pub(super) fn time_before(time: String, a_block: bool) -> String {
    match a_block {
        true => format!("{time} ·"),
        false => time,
    }
}

pub(super) fn block_said(height: u64) -> String {
    let height = design::grouped(height);
    say!(block_height, height)
}

pub(super) fn unsent(
    chat: &Conversation,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match message::in_flight(chat, message, theme) {
        Some(_) => None,
        None => message::delivery(chat, message, cx, theme, ladder),
    }
}

pub(crate) fn between(chat: &Conversation, message: &ChatMessage) -> Rems {
    between_parts(chat, is_own(chat, message))
}

pub(super) fn between_parts(chat: &Conversation, is_own: bool) -> Rems {
    match chat.full_width && !is_own {
        true => space::SM,
        false => space::XXS,
    }
}

pub(super) fn parts(said: Vec<(Part, AnyElement)>, between: Rems) -> Div {
    let said = said.into_iter().map(|(_, piece)| piece);
    div().flex().flex_col().gap(between).children(said)
}

pub(super) fn unconfirmed(piece: AnyElement, theme: &Theme) -> AnyElement {
    let piece = div().flex().flex_col().child(piece);
    design::unconfirmed(piece, theme).into_any_element()
}

pub(super) fn own(
    chat: &Conversation,
    message: &ChatMessage,
    said: Vec<(Part, AnyElement)>,
    mut aside: Option<Div>,
    (theme, ladder): (&Theme, &Ladder),
) -> Div {
    let (marks, said): (Vec<_>, Vec<_>) =
        (said.into_iter()).partition(|(part, _)| *part == Part::Mark);
    let mut marks: Vec<AnyElement> = marks.into_iter().map(|(_, mark)| mark).collect();
    let mut runs: Vec<(Part, Vec<AnyElement>)> = Vec::new();
    for (part, piece) in said {
        match runs.last_mut() {
            Some((Part::Words, run)) if part == Part::Words => run.push(piece),
            _ => runs.push((part, vec![piece])),
        }
    }
    let is_words = |(part, _): &(Part, Vec<AnyElement>)| *part == Part::Words;
    let first_words = runs.iter().position(is_words);
    let last_words = runs.iter().rposition(is_words);
    let mut sending = message::in_flight(chat, message, theme);
    let over_the_things = match last_words {
        Some(at) => {
            runs[at].1.append(&mut marks);
            None
        }
        None => {
            let line = aside.take().unwrap_or_else(|| self::aside(theme, ladder));
            Some(line.children(sending.take()))
        }
    };
    let message = &message.id;
    let runs: Vec<Div> = (runs.into_iter().enumerate())
        .map(|(at, (part, run))| match part {
            Part::Words => {
                let id = match first_words == Some(at) {
                    true => format!("chat-message-{message}-own"),
                    false => format!("chat-message-{message}-own-{at}"),
                };
                let sending = sending.take_if(|_| last_words == Some(at));
                let words = boxed(id, run, theme).children(sending.map(in_the_lower_edge));
                beside_or_else_under(words, aside.take())
            }
            Part::File => {
                let files = run.into_iter().map(|file| div().max_w_full().child(file));
                let at_the_right = div().w_full().flex().flex_col().items_end();
                at_the_right.children(files)
            }
            Part::Over | Part::Figure | Part::Thing | Part::Mark => {
                div().w_full().min_w_0().flex().flex_col().children(run)
            }
        })
        .collect();
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_end()
        .gap(space::SM)
        .children(over_the_things)
        .children(runs)
        .children(marks)
}

fn beside_or_else_under(words: Stateful<Div>, aside: Option<Div>) -> Div {
    div()
        .w_full()
        .flex()
        .flex_row_reverse()
        .flex_wrap()
        .items_end()
        .gap_x(space::SM)
        .child(words)
        .children(aside)
}

pub(super) fn in_the_lower_edge(sending: Stateful<Div>) -> Div {
    let edge = div().absolute().bottom(space::HAIR).right(space::LG);
    edge.child(sending)
}

pub(super) fn boxed(id: String, words: Vec<AnyElement>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .min_w(px(0.))
        .max_w_full()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .px(space::LG)
        .py(IN_A_BOX)
        .bg(theme.surface_raised)
        .children(words)
}

pub(super) fn margin(message: &str, mark: AnyElement, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(format!("chat-message-{message}-margin"))
        .absolute()
        .top(space::XXS)
        .right(space::HAIR)
        .child(super::message::beside_the_first_line(mark, ladder))
}

pub(super) fn stance(chat: &Conversation) -> Stance {
    match chat.full_width {
        true => Stance::Ruled,
        false => Stance::Boxed,
    }
}

pub(super) fn set(chat: &Conversation, is_own: bool, goes_on_a_list: bool, drawn: Drawn) -> Drawn {
    if !chat.full_width {
        return drawn;
    }
    let over = match (drawn.part, goes_on_a_list && !is_own) {
        (Part::Figure, _) => space::XXS,
        (_, true) => Rems(-space::XXS.0),
        (_, false) => return drawn,
    };
    let under = match drawn.part {
        Part::Figure => space::XXS,
        _ => Rems(0.),
    };
    let piece = div().mt(over).mb(under).child(drawn.piece);
    Drawn {
        piece: piece.into_any_element(),
        ..drawn
    }
}

pub(super) fn in_a_line(chat: &Conversation, theme: &Theme) -> Hsla {
    match chat.full_width {
        true => theme.background,
        false => theme.surface,
    }
}

pub(super) fn code(
    chat: &Conversation,
    key: &str,
    (lang, text): (&str, &str),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let copy = format!("{key}-copy");
    let copy = super::snippet::copy(chat, copy, text, ladder.code.size, cx, theme, ladder);
    let copy = Some(copy.into_any_element());
    markdown::ruled::code(key, lang, text, copy, ladder, theme)
}

pub(super) fn names_its_code(chat: &Conversation, lang: &str) -> bool {
    lang.contains('.') || (!chat.full_width && !lang.is_empty())
}

/// What stands outside a list's rows keeps the room their bar takes, so one column runs down both.
pub(super) fn beside_the_bar(chat: &Conversation, pane: Pane, ladder: &Ladder) -> Div {
    let under = div();
    match chat.full_width && !chat.hangs(pane) {
        true => under.mr(design::bar_room(ladder.touch)),
        false => under,
    }
}

pub(super) fn in_column(chat: &Conversation, drawn: AnyElement) -> AnyElement {
    if !chat.full_width {
        return drawn;
    }
    let column = div().w_full().max_w(COLUMN).child(drawn);
    let row = div().w_full().flex().justify_center();
    row.child(column).into_any_element()
}
