//! The composer's field where words take the whole width: one line on a soft ground, what attaches
//! at its left and the microphone or Send at its right, growing with what is written. A thread's
//! offers its share to the channel once it holds the keyboard or something to send.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::composer::{Around, Draft, bare_box, field_box, text_and_files};
use crate::threads_open::Share;

const LINES: f32 = 5.;
const EDGES: Rems = design::rem(2.);

/// What stands in the field's box.
pub(super) struct Parts {
    pub(super) field: Textarea,
    pub(super) strip: Option<AnyElement>,
    pub(super) files: Option<Stateful<Div>>,
    pub(super) tick: Option<Stateful<Div>>,
    pub(super) attach: Option<AnyElement>,
    pub(super) send: AnyElement,
    pub(super) share: Share,
    pub(super) stacked: bool,
    /// The ground under it is another's, and so is the room round it.
    pub(super) is_bare: bool,
    pub(super) corners: [Stateful<Div>; 2],
}

pub(super) fn soft(
    draft: &Draft,
    key: &str,
    label: &str,
    parts: Parts,
    edge: Rems,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let ground = theme.surface_raised;
    let border = match draft.note.is_empty() {
        true => ground,
        false => theme.danger,
    };
    let card = match parts.is_bare {
        true => bare_box(draft, key, label),
        false => field_box(draft, key, label, border, theme).bg(ground),
    };
    let line = ladder.body.line.unwrap_or(ladder.body.size);
    let around = Rems((ladder.hit.0 - line.0) / 2.);
    let field = parts
        .field
        .min_h(ladder.hit)
        .max_h(line * LINES + around * 2.)
        .py(around);
    let files_stand = Around {
        over: space::LG,
        beside: space::XS,
    };
    let holds_files = parts.files.is_some();
    let text = text_and_files(
        key,
        field,
        parts.strip,
        parts.files,
        files_stand,
        parts.share,
        ladder,
    );
    if parts.stacked {
        let share = parts.tick.map(|tick| {
            tick.px(space::SM)
                .py(space::XS)
                .text_type(ladder.small)
                .text_color(theme.muted)
        });
        let acts = div()
            .flex()
            .items_center()
            .child(div().flex_1().children(parts.attach))
            .child(parts.send);
        let card = card
            .child(div().px(space::SM).child(text))
            .children(share)
            .child(acts);
        return placed(card, edge, space::SM);
    }
    let Some(tick) = parts.tick else {
        let card = card.child(
            div()
                .flex()
                .items_end()
                .when(parts.attach.is_none(), |row| row.pl(space::LG))
                .children(parts.attach)
                .child(text.flex_1().min_w_0())
                .child(parts.send),
        );
        return match parts.is_bare {
            true => div().child(card),
            false => placed(card, edge, space::BLOCK),
        };
    };
    let holds = [
        draft.holds_something(),
        draft.to_channel,
        holds_files,
        draft.saying.is_some(),
    ];
    let is_open = holds.contains(&true);
    let share = tick
        .flex_none()
        .h(ladder.hit)
        .px(ladder.hit - space::LG)
        .text_type(ladder.small)
        .text_color(theme.muted);
    let [left, right] = (parts.corners).map(|corner| corner.absolute().bottom_0().occlude());
    let card = card
        .relative()
        .child(text.flex_none())
        .child(share)
        .children(parts.attach.map(|attach| left.left_0().child(attach)))
        .child(right.right_0().child(parts.send));
    let card = match is_open {
        true => card.px(space::LG),
        false => {
            let one_line = card.h(ladder.hit + EDGES).px(ladder.hit).overflow_hidden();
            design::field_focus_within(one_line, theme, |lit| lit.h_auto().px(space::LG))
        }
    };
    placed(card, edge, space::BLOCK)
}

fn placed(card: Stateful<Div>, near: Rems, far: Rems) -> Div {
    div().pl(near).pr(far).py(space::XS).child(card)
}
