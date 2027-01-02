//! Every trigger that stands: those that are met now, then each layer's four questions over the
//! triggers that answer them, so that one nobody asks is seen.
use triggers_contract::{Asks, Card, Layer, Question};
use view::design;
use view::prelude::*;

use super::parts::{Listed, Piece, Row, pressed};
use super::{LIST_W, Look, empty};
use crate::{Route, Triggers, words};

/// Whether every trigger was read and there is none.
pub(super) fn has_none(view: &Triggers) -> bool {
    view.triggers.as_ref().is_some_and(|triggers| {
        let is_read = !triggers.is_loading() & triggers.failed().is_none();
        is_read & triggers.rows().is_empty()
    })
}

pub(super) fn none(look: Look) -> AnyElement {
    let (title, hint) = (say!(nothing_is_watched_yet), say!(tell_an_agent_to_notice));
    empty("triggers-none", title, hint, look)
}

pub(super) fn beside(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let rows = div()
        .id("triggers-list")
        .size_full()
        .overflow_y_scroll()
        .py(design::space::SM)
        .child(rows(view, look, cx));
    div()
        .flex_none()
        .w(LIST_W)
        .h_full()
        .bg(look.theme.sidebar)
        .child(rows)
        .into_any_element()
}

pub(super) fn alone(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    match has_none(view) {
        true => none(look),
        false => rows(view, look, cx),
    }
}

fn rows(view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> AnyElement {
    let list = Listed {
        id: "triggers-rows",
        more: "triggers-more",
        named: say!(triggers),
        held: |view| view.triggers.as_mut(),
        stands: |view| &mut view.stand,
        refused: |why| say!(triggers_did_not_read, why),
    };
    let held = view.triggers.as_ref();
    let is_whole = held.is_some_and(|held| !held.goes_on());
    let pieces = |cards: &[Card], cx: &mut Context<Triggers>| {
        let (met, watching) = cards.iter().partition(|card| card.trigger.open.is_some());
        let stood = Stood {
            met,
            watching,
            is_whole,
        };
        stood.pieces(view, look, cx)
    };
    list.drawn(held, &view.stand, pieces, look, cx)
}

/// The triggers that were read, and whether that is all there are.
struct Stood<'a> {
    met: Vec<&'a Card>,
    watching: Vec<&'a Card>,
    is_whole: bool,
}

impl Stood<'_> {
    /// Where nobody said of any what it answers, they are one list, the ones that are met first.
    fn pieces(&self, view: &Triggers, look: Look, cx: &mut Context<Triggers>) -> Vec<Piece> {
        let rows = |cards: &[&Card], cx: &mut Context<Triggers>| -> Vec<Piece> {
            let cards = cards.iter();
            cards.map(|card| Piece::Row(row(view, card, cx))).collect()
        };
        let mut pieces = Vec::new();
        let mut every = self.met.iter().chain(&self.watching);
        if every.all(|card| card.question.0.is_none()) {
            pieces.extend(rows(&self.met, cx));
            pieces.extend(rows(&self.watching, cx));
            return pieces;
        }
        if !self.met.is_empty() {
            pieces.push(group("triggers-met", say!(met_now), true, look));
            pieces.extend(rows(&self.met, cx));
        }
        for layer in Layer::ALL {
            let id = format!("triggers-layer-{}", layer as u8);
            let is_first = pieces.is_empty();
            pieces.push(group(&id, words::layer(layer), is_first, look));
            for asks in Asks::ALL {
                let question = Question { layer, asks };
                let answers = |card: &&&Card| card.question.0 == Some(question);
                let watching: Vec<&Card> = self.watching.iter().filter(answers).copied().collect();
                if watching.is_empty() & !self.is_whole {
                    continue;
                }
                let id = format!("{id}-{}", asks as u8);
                let asked = design::section_head(id, words::asks(asks), look.ladder, look.theme);
                pieces.push(Piece::Between(asked.aria_level(3).into_any_element()));
                if watching.is_empty() {
                    let is_met = self.met.iter().any(|card| answers(&card));
                    let nobody = words::nobody_asks(question, is_met);
                    pieces.push(said_under(nobody, look));
                }
                pieces.extend(rows(&watching, cx));
            }
        }
        let others = self.watching.iter().copied();
        let others: Vec<&Card> = others.filter(|card| card.question.0.is_none()).collect();
        if !others.is_empty() {
            pieces.push(group("triggers-others", say!(other_triggers), false, look));
            pieces.extend(rows(&others, cx));
        }
        pieces
    }
}

/// The head of a group, under a line that parts it from what is above.
fn group(id: &str, said: &'static str, is_first: bool, look: Look) -> Piece {
    let theme = look.theme;
    let head = design::heading(id.to_owned(), said, 2, theme)
        .text_type(look.ladder.body)
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .when(!is_first, |head| {
            head.mt(design::space::MD)
                .border_t_1()
                .border_color(theme.border)
        });
    Piece::Between(head.into_any_element())
}

fn said_under(said: &'static str, look: Look) -> Piece {
    let said = design::quiet(said, look.theme)
        .text_type(look.ladder.secondary)
        .px(design::space::BLOCK)
        .pb(design::space::SM);
    Piece::Between(said.into_any_element())
}

fn row(view: &Triggers, card: &Card, cx: &mut Context<Triggers>) -> Row {
    let id = card.trigger.id;
    let says = (!words::only_watches(card)).then(|| stands(view, card, cx));
    Row {
        id: id.to_string(),
        title: card.trigger.terms.words.clone(),
        about: says.into_iter().collect(),
        is_open: view.route.trigger() == Some(id),
        address: view.link_to(Route::Trigger(id)),
        press: Some(pressed(cx, move |view, cx| view.go(Route::Trigger(id), cx))),
    }
}

/// How a trigger stands, in a line.
pub(super) fn stands(view: &Triggers, card: &Card, cx: &mut Context<Triggers>) -> words::Said {
    let holder = card.last.as_ref().map(|last| view.holder(last));
    let holder = holder.unwrap_or_default();
    let ended = card.trigger.ended.map(|ended| view.named(ended.at.by));
    let ender = ended.unwrap_or_default();
    let card = card.clone();
    let said = cx.timed(move |now| words::stands(&card, &holder, &ender, now));
    said.unwrap_or_default()
}
