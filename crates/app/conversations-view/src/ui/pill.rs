//! A mention as a pill with the face of whom it names, the same in a draft (where the app draws a
//! field's tokens) and in what was posted (where it draws a text's ranges); the one just picked turns
//! into it from the name it was typed as.
use std::collections::BTreeMap;

use view::design::{CHANGE, Ladder, TAP, rem};
use view::faces::{Faces, Wearer};
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, FontWeight, HighlightStyle, Rems, StyleRefinement};

use crate::Conversation;
use crate::composer::Draft;
use crate::state::Layout;

const BESIDE_THE_FACE: Rems = rem(3.);
const AFTER_THE_FACE: Rems = rem(5.);
const AFTER_THE_NAME: Rems = rem(8.);
const AN_AT_SIGN: f32 = 0.95;
const TURNS_MS: u32 = 220;
const AT_SIGN_LEAVES_MS: u32 = 130;
const GROUND_GROWS: f32 = 0.1;
const FACE_GROWS_FROM: f32 = 0.05;
const FACE_SPRINGS: f32 = 0.5;

const BESIDE_THE_PILL: Rems = rem(1.);

#[derive(Clone, Copy)]
struct Size {
    tall: Rems,
    face: Rems,
}

const AS_TALL_AS_A_LINE: Size = Size {
    tall: rem(21.),
    face: rem(17.),
};
const FOR_A_FINGER: Size = Size {
    tall: rem(26.),
    face: rem(20.),
};

const fn in_a_draft(touch: bool) -> Size {
    match touch {
        true => FOR_A_FINGER,
        false => AS_TALL_AS_A_LINE,
    }
}

pub(crate) const fn tall(touch: bool) -> Rems {
    in_a_draft(touch).tall
}

struct Named {
    name: String,
    wearer: Wearer,
    was_just_picked: bool,
    found: Option<HighlightStyle>,
}

/// A mention of what was posted, drawn once it is known whether find's words are in it.
pub(crate) struct Tag {
    whom: Named,
    layout: Layout,
    theme: Theme,
}

impl Tag {
    pub(crate) fn pill(self, found: Option<HighlightStyle>) -> Div {
        let whom = Named { found, ..self.whom };
        let drawn = pill(whom, AS_TALL_AS_A_LINE, &self.layout, &self.theme);
        div().flex().px(BESIDE_THE_PILL).child(drawn.min_w_0())
    }
}

/// What draws the mentions of what was posted; none where the app draws no text's ranges.
#[derive(Clone)]
pub(crate) struct Posted {
    faces: Faces,
    layout: Layout,
    theme: Theme,
}

impl Posted {
    pub(crate) fn of(chat: &Conversation, theme: &Theme) -> Option<Self> {
        chat.host_draws_ranges.then(|| Self {
            faces: chat.faces().clone(),
            layout: chat.layout,
            theme: *theme,
        })
    }

    pub(crate) fn tag(&self, target: &str, shown: &str) -> Option<Tag> {
        let name = shown
            .strip_prefix('@')
            .filter(|name| !name.contains('\n'))?;
        let account = target.parse().ok()?;
        let whom = Named {
            name: name.to_owned(),
            wearer: self.faces.of(account),
            was_just_picked: false,
            found: None,
        };
        Some(Tag {
            whom,
            layout: self.layout,
            theme: self.theme,
        })
    }
}

pub(crate) fn pills(
    chat: &Conversation,
    draft: &Draft,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(String, Div)> {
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
            wearer: chat.faces().of(account),
            was_just_picked: draft.picked.as_ref() == Some(&token.id),
            found: None,
        };
        named.entry(token.id).or_insert(whom);
    }
    let size = in_a_draft(ladder.touch);
    (named.into_iter())
        .map(|(id, whom)| (id, pill(whom, size, &chat.layout, theme)))
        .collect()
}

fn enters(from: Pose, duration_ms: u32, curve: Curve) -> Motion {
    Motion {
        enter: Some(Enter {
            pose: from,
            timing: Timing {
                duration_ms,
                delay_ms: 0,
                curve,
            },
            ..Default::default()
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

fn pill(whom: Named, size: Size, layout: &Layout, theme: &Theme) -> Div {
    let pixels = |size: Rems| layout.pixels(size);
    let (tall, side, body) = (size.tall, size.face, layout.ladder.body);
    let face = design::face(whom.wearer, side, theme);
    let picked = whom.was_just_picked;
    let clear = StyleRefinement::default().bg(view::Hsla::transparent_black());
    let low = px(pixels(tall) * GROUND_GROWS);
    let found = whom.found.unwrap_or_default();
    let ground = div()
        .id("ground")
        .absolute()
        .inset_0()
        .rounded_full()
        .bg(found.background_color.unwrap_or(theme.accent_soft))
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
    let at_sign = px(pixels(body.size) * AN_AT_SIGN);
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
    let underline = found.underline.and_then(|underline| underline.color);
    let name = div()
        .min_w_0()
        .truncate()
        .when_some(underline, |name, color| {
            name.underline().text_decoration_color(color)
        })
        .child(whom.name);
    div()
        .relative()
        .h(tall)
        .max_w_full()
        .flex()
        .items_center()
        .pl(BESIDE_THE_FACE)
        .pr(AFTER_THE_NAME)
        .text_type(body)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.accent)
        .child(ground)
        .child(slot)
        .children(sign)
        .child(name)
}
