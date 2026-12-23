//! How what others just did is drawn (`fresh`): a light behind an edit's words with its writer's
//! name on it, a comment's words over its block, folding into the block's comment mark, and the
//! ring of the page's to-dos beside its title. Each plays once and rests.
use view::design::space;
use view::motion::{Curve, Leg, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::{CanvasCommand, CanvasSegment, CanvasShape};
use view::{Anchor, Canvas, Div, FontWeight, Stateful, StyleRefinement};

use crate::fresh::{Done, Edited, Said};
use crate::present::Person;
use crate::ui::blocks::{name_of, title_type};
use crate::{Cx, Kit, Pages, words};

const LIGHT: f32 = 0.2;
const REACH: f32 = -6.;
const BUBBLE_W: f32 = 280.;
const FOLDED_W: f32 = 34.;
const TAIL: f32 = 9.;
const RING: f32 = 18.;
const RING_ROOM: f64 = 88.;

const CLEARS: Timing = Timing {
    duration_ms: 1950,
    delay_ms: 650,
    curve: design::a_step_a_shade(LIGHT),
};
const FOLDS: Timing = Timing {
    duration_ms: 320,
    delay_ms: 2300,
    curve: Curve {
        bezier: Some([0.2, 0.0, 0.0, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

const fn springs(damping: f32, duration_ms: u32) -> Timing {
    Timing {
        duration_ms,
        delay_ms: 0,
        curve: Curve {
            bezier: None,
            spring_damping: Some(damping),
            steps: None,
        },
    }
}

fn comes(scale: f32, below: f32, timing: Timing) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: Pose {
                style: Some(StyleRefinement::default().opacity(0.)),
                scale: Some(scale),
                translate: Some([0., below]),
                ..Default::default()
            },
            timing,
            alternate: false,
        }),
        ..Default::default()
    }
}

fn seen() -> StyleRefinement {
    StyleRefinement::default().opacity(1.)
}

pub(super) fn light(edited: Edited, theme: &Theme) -> Stateful<Div> {
    let tone = theme.warning;
    let lit = StyleRefinement::default().bg(tone.opacity(LIGHT));
    div()
        .id(ElementId::Name(format!("pages-lit-{}", edited.seq).into()))
        .absolute()
        .top_0()
        .bottom_0()
        .left(px(REACH))
        .right(px(REACH))
        .rounded_sm()
        .bg(tone.opacity(0.))
        .motion(design::clears_from(lit, CLEARS))
}

pub(super) fn name_tag(
    view: &Pages,
    edited: Edited,
    people: &[Person],
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let theme = k.theme;
    let is_named = (people.iter()).any(|person| person.editing & (person.account == edited.by));
    let name = name_of(view, edited.by);
    let tag = div()
        .id("clears")
        .flex()
        .items_center()
        .gap(space::XS)
        .px(space::XS)
        .py(space::HAIR)
        .rounded_sm()
        .bg(theme.warning)
        .text_type(k.ladder.caption)
        .text_color(theme.background)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .opacity(0.)
        .motion(design::clears_from(seen(), CLEARS))
        .child(design::face(
            view.faces.of(edited.by, cx),
            k.ladder.avatar_inline,
            &theme,
        ))
        .child(name);
    div()
        .id(ElementId::Name(
            format!("pages-edited-{}", edited.seq).into(),
        ))
        .absolute()
        .top_0()
        .right_0()
        .when(is_named, |tag| tag.invisible())
        .motion(comes(1., 4., springs(0.62, 420)))
        .child(tag)
}

fn tail(tone: Hsla) -> Canvas {
    canvas()
        .size(px(TAIL))
        .mr(space::MD)
        .draw([CanvasCommand::Draw {
            shape: CanvasShape::Path(vec![
                CanvasSegment::Move([0., 0.]),
                CanvasSegment::Line([TAIL, 0.]),
                CanvasSegment::Line([TAIL, TAIL - 1.]),
                CanvasSegment::Close,
            ]),
            fill: Some(tone),
            even_odd: false,
            stroke: None,
        }])
}

pub(super) fn bubble(view: &Pages, said: &Said, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let theme = k.theme;
    let (author, said_words) = said.words.as_ref()?;
    let wearer = view.faces.by(author, cx);
    let whole = StyleRefinement::default().max_w(px(BUBBLE_W));
    let pill = div()
        .id("pill")
        .max_w(px(FOLDED_W))
        .overflow_hidden()
        .flex()
        .items_center()
        .gap(space::SM)
        .p(space::XS)
        .pr(space::MD)
        .rounded_full()
        .bg(theme.foreground)
        .text_type(k.ladder.secondary)
        .text_color(theme.background)
        .motion(design::clears_from(whole, FOLDS))
        .child(design::face(wearer, k.ladder.avatar, &theme))
        .child(div().min_w_0().truncate().child(said_words.clone()));
    let folding = div()
        .id("folds")
        .flex()
        .flex_col()
        .items_end()
        .opacity(0.)
        .motion(design::clears_from(seen(), FOLDS))
        .child(pill)
        .child(tail(theme.foreground));
    let rises = div()
        .id(ElementId::Name(format!("pages-said-{}", said.seq).into()))
        .motion(comes(0.4, 8., springs(0.5, 460)))
        .child(folding);
    let slot = div().absolute().top_0().right_0();
    Some(super::popup(slot, Anchor::BottomRight, rises))
}

pub(super) fn after_the_bubble(mark: Stateful<Div>) -> Stateful<Div> {
    mark.motion(design::clears_from(
        StyleRefinement::default().opacity(0.),
        FOLDS,
    ))
}

pub(super) fn done_after_the_titles_last_word(
    titled: Div,
    title: &str,
    done: Done,
    k: &Kit,
) -> Div {
    let room = design::rem(RING_ROOM);
    let role = title_type(&k.ladder);
    let shown = match title.is_empty() {
        true => words::UNTITLED.to_owned(),
        false => title.to_owned(),
    };
    let unseen_copy_that_wraps_alike = div()
        .min_w_0()
        .opacity(0.)
        .text_type(role)
        .font_weight(FontWeight::BOLD)
        .child(shown);
    let was = done.was.map(|was| was.share());
    let ring = design::done_ring(
        "pages-done",
        done.now.done,
        done.now.of,
        was,
        RING,
        &k.theme,
    );
    let counted = div()
        .flex_none()
        .w(room)
        .h(role.line_h())
        .pl(space::SM)
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(k.ladder.caption)
        .text_color(k.theme.muted)
        .child(ring)
        .child(format!("{}/{}", done.now.done, done.now.of));
    let over = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .items_start()
        .child(unseen_copy_that_wraps_alike)
        .child(counted);
    titled.relative().pr(room).child(over)
}
