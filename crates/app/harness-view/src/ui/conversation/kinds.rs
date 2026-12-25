//! The kinds of step taken on some of the way, each once with how often it was.
use view::design::{rem, space};
use view::prelude::*;
use working_view::kind_drawn_as;
use working_view::story::Did;

use super::Look;
use crate::Agents;
use crate::record::State;
use crate::steps::Leg;
use crate::ui::{placeholders, toggler};

const FEW: usize = 5;

#[derive(Clone, PartialEq)]
pub(super) enum Taken {
    ToCome,
    Unread(String),
    Read(Vec<Did>),
}

/// What stands before each kind.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mark {
    Done,
    Kind,
}

impl Taken {
    pub(super) fn of(record: &State, leg: &Leg) -> Taken {
        let Some(kinds) = record.kinds(leg) else {
            return Taken::ToCome;
        };
        if let Some(refusal) = kinds.refusal() {
            return Taken::Unread(design::sentence(refusal));
        }
        match kinds.did() {
            did if did.is_empty() => Taken::ToCome,
            did => Taken::Read(did),
        }
    }
}

fn said(did: &Did) -> String {
    match did.times {
        1 => did.doing.clone(),
        times => format!("{}, {times} times", did.doing),
    }
}

pub(super) fn listed(
    key: &str,
    taken: &Taken,
    every: bool,
    mark: Mark,
    look: &Look,
    cx: &mut Context<Agents>,
) -> AnyElement {
    let Look {
        sizes,
        ladder,
        theme,
        ..
    } = look;
    let did = match taken {
        Taken::ToCome => {
            return placeholders::words(format!("{key}-kinds-loading"), theme, ladder)
                .into_any_element();
        }
        Taken::Unread(why) => {
            let again =
                cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.record_again(cx));
            let name = format!("{key}-kinds");
            return design::refused(&name, why.clone(), ladder, theme, again).into_any_element();
        }
        Taken::Read(did) => did,
    };
    let (size, line, glyph) = match mark {
        Mark::Done => (sizes.words, rem(32.), rem(16.)),
        Mark::Kind => (sizes.small, rem(25.), rem(15.)),
    };
    let is_whole = every || did.len() <= FEW + 1;
    let shown = match is_whole {
        true => did.len(),
        false => FEW,
    };
    let rows = did[..shown].iter().map(|did| {
        let icon = match mark {
            Mark::Done => design::icon("check", glyph).text_color(theme.success),
            Mark::Kind => design::icon(kind_drawn_as(did.kind), glyph),
        };
        div()
            .min_h(line)
            .flex()
            .items_center()
            .gap(space::MD)
            .child(icon.flex_none())
            .child(div().min_w_0().child(said(did)))
    });
    let more = did.len() - shown;
    let more = (more > 0).then(|| {
        let id = SharedString::from(format!("{key}-more-kinds"));
        let row = div()
            .id(id)
            .min_h(match ladder.touch {
                true => ladder.hit,
                false => line,
            })
            .pl(glyph + space::MD)
            .flex()
            .items_center()
            .text_color(theme.faint);
        design::pressed_row(row, ladder)
            .role(Role::Button)
            .focusable()
            .cursor_pointer()
            .on_click(toggler(key.to_owned(), cx))
            .child(format!("{more} more kinds"))
    });
    div()
        .id(SharedString::from(format!("{key}-kinds")))
        .flex()
        .flex_col()
        .text_type(size)
        .text_color(theme.muted)
        .children(rows)
        .children(more)
        .into_any_element()
}
