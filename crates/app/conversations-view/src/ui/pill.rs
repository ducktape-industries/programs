//! A mention in a draft as a pill with the face of whom it names, where the app draws a field's
//! tokens; the one just picked turns into it from the name it was typed as.
use std::collections::BTreeMap;

use view::design::{CHANGE, Ladder, TAP, rem};
use view::motion::{Curve, Leg, Motion, Pose, Timing};
use view::prelude::*;
use view::{FontWeight, Rems, StyleRefinement};

use crate::Conversation;
use crate::composer::Draft;

const BESIDE_THE_FACE: Rems = rem(3.);
const AFTER_THE_FACE: Rems = rem(5.);
const AFTER_THE_NAME: Rems = rem(8.);
const AN_AT_SIGN: f32 = 0.95;
const TURNS_MS: u32 = 220;
const AT_SIGN_LEAVES_MS: u32 = 130;
const GROUND_GROWS: f32 = 0.1;
const FACE_GROWS_FROM: f32 = 0.05;
const FACE_SPRINGS: f32 = 0.5;

pub(crate) const fn tall(touch: bool) -> Rems {
    match touch {
        true => rem(26.),
        false => rem(21.),
    }
}

const fn face_side(touch: bool) -> Rems {
    match touch {
        true => rem(20.),
        false => rem(17.),
    }
}

struct Named {
    name: String,
    account: u64,
    was_just_picked: bool,
}

pub(crate) fn pills(
    chat: &Conversation,
    draft: &Draft,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(String, AnyElement)> {
    if !chat.host_draws_tokens {
        return Vec::new();
    }
    let text = draft.field.text();
    let mut named = BTreeMap::new();
    for token in draft.field.tokens() {
        let shown = text.get(token.range.range());
        let Some((account, shown)) = crate::names::mentioned(&token.id).zip(shown) else {
            continue;
        };
        let whom = Named {
            name: shown.trim_start_matches('@').to_owned(),
            account,
            was_just_picked: draft.picked.as_ref() == Some(&token.id),
        };
        named.entry(token.id).or_insert(whom);
    }
    (named.into_iter())
        .map(|(id, whom)| (id, pill(chat, whom, cx, theme, ladder)))
        .collect()
}

fn enters(from: Pose, duration_ms: u32, curve: Curve) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: from,
            timing: Timing {
                duration_ms,
                delay_ms: 0,
                curve,
            },
            alternate: false,
        }),
        ..Motion::default()
    }
}

fn looks(style: StyleRefinement) -> Pose {
    Pose {
        style: Some(style),
        ..Pose::default()
    }
}

fn pill(
    chat: &Conversation,
    whom: Named,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let pixels = |size: Rems| chat.layout.pixels(size);
    let (tall, side) = (tall(ladder.touch), face_side(ladder.touch));
    let face = design::face(chat.faces().of(whom.account, cx), side, theme);
    let picked = whom.was_just_picked;
    let clear = StyleRefinement::default().bg(view::Hsla::transparent_black());
    let low = px(pixels(tall) * GROUND_GROWS);
    let ground = div()
        .id("ground")
        .absolute()
        .inset_0()
        .rounded_full()
        .bg(theme.accent_soft)
        .when(picked, |ground| {
            let from = looks(clear.top(low).bottom(low));
            ground.motion(enters(from, TURNS_MS, CHANGE.curve))
        });
    let small = Pose {
        style: Some(StyleRefinement::default().opacity(0.)),
        scale: Some(FACE_GROWS_FROM),
        ..Pose::default()
    };
    let spring = Curve {
        spring_damping: Some(FACE_SPRINGS),
        ..Curve::default()
    };
    let face = div()
        .id("face")
        .size(side)
        .child(face)
        .when(picked, |face| {
            face.motion(enters(small, TAP.duration_ms, spring))
        });
    let at_sign = px(pixels(ladder.body.size) * AN_AT_SIGN);
    let slot = div()
        .id("slot")
        .w(px(pixels(side + AFTER_THE_FACE)))
        .flex_none()
        .child(face)
        .when(picked, |slot| {
            let from = looks(StyleRefinement::default().w(at_sign));
            slot.motion(enters(from, TURNS_MS, CHANGE.curve))
        });
    let sign = picked.then(|| {
        let lit = looks(StyleRefinement::default().opacity(1.));
        div()
            .id("at-sign")
            .absolute()
            .left(BESIDE_THE_FACE)
            .opacity(0.)
            .motion(enters(lit, AT_SIGN_LEAVES_MS, CHANGE.curve))
            .child("@")
    });
    div()
        .relative()
        .h(tall)
        .max_w_full()
        .flex()
        .items_center()
        .pl(BESIDE_THE_FACE)
        .pr(AFTER_THE_NAME)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.accent)
        .child(ground)
        .child(slot)
        .children(sign)
        .child(div().min_w_0().truncate().child(whom.name))
        .into_any_element()
}
