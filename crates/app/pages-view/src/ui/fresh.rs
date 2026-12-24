//! How what others just did is drawn (`fresh`): a light behind an edit's words with its writer's
//! name on it, a comment's opening by its block's comment mark, folding into it once read, and
//! the ring of the page's to-dos beside its title. Each plays once and rests.
use pages_contract::BlockId;
use view::design::space;
use view::motion::{Curve, Leg, Motion, Pose, Timing};
use view::prelude::*;
use view::{
    Anchor, Div, FontWeight, HighlightStyle, Stateful, StyleRefinement, StyledText, relative,
};

use crate::fresh::{self, Done, Edited, Said};
use crate::present::Person;
use crate::ui::blocks::title_type;
use crate::{Cx, Kit, Pages, words};

const LIGHT: f32 = 0.2;
const REACH: f32 = -6.;
pub(super) const BUBBLE_W: f32 = design::width::SIDE as f32;
const FOLDED_W: f32 = 44.;
const BORDERS: f32 = 2.;
const ROUND: f32 = 10.;
const ROUND_BY_THE_MARK: f32 = 2.;
const OVER_THE_MARK: f32 = 14.;
const RISES_FROM: f32 = 0.8;
const RING: f32 = 18.;
const RING_ROOM: f64 = 88.;

const CLEARS: Timing = Timing {
    duration_ms: 1950,
    delay_ms: 650,
    curve: design::a_step_a_shade(LIGHT),
};
const NOTICED_MS: usize = 1800;
const READ_MS_PER_COLUMN: usize = 50;

fn folds_once_read(words: &str) -> Timing {
    let read = NOTICED_MS + READ_MS_PER_COLUMN * fresh::columns(words);
    Timing {
        duration_ms: 320,
        delay_ms: u32::try_from(read).unwrap_or(u32::MAX),
        curve: Curve {
            bezier: Some([0.2, 0.0, 0.0, 1.0]),
            spring_damping: None,
            steps: None,
        },
    }
}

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

fn comes(scale: f32, from: [f32; 2], timing: Timing) -> Motion {
    Motion {
        enter: Some(Leg {
            pose: Pose {
                style: Some(StyleRefinement::default().opacity(0.)),
                scale: Some(scale),
                translate: Some(from),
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
    let name = view.name_of(edited.by);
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
            view.faces().of(edited.by, cx),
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
        .motion(comes(1., [0., 4.], springs(0.62, 420)))
        .child(tag)
}

pub(super) fn bubble(
    view: &Pages,
    block: BlockId,
    said: &Said,
    opens_right: bool,
    cx: Cx,
    k: &Kit,
) -> Option<AnyElement> {
    let theme = k.theme;
    let (author, opening) = said.opening.as_ref()?;
    let name = view.accounts.names().member(author);
    let strong = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let name_first = StyledText::new(format!("{name}  {opening}"));
    let words = name_first.with_highlights([(0..name.len(), strong)]);
    let role = k.ladder.secondary;
    let face_size = match k.ladder.touch {
        true => k.ladder.avatar_inline,
        false => k.ladder.avatar,
    };
    let face = design::face(view.faces().by(author, cx), face_size, &theme);
    let on_the_first_line = div()
        .flex_none()
        .h(role.line_h())
        .flex()
        .items_center()
        .child(face);
    let laid_out_whole_while_it_folds = div()
        .flex_none()
        .max_w(px(BUBBLE_W - BORDERS))
        .flex()
        .items_start()
        .gap(space::SM)
        .px(space::MD)
        .py(space::SM)
        .child(on_the_first_line)
        .child(div().min_w_0().child(words));
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.show_comments(block);
        cx.notify();
    });
    let stands = seen().flex().max_w(px(BUBBLE_W));
    let card = div()
        .id(ElementId::Name(
            format!("pages-said-{}-opens", said.seq).into(),
        ))
        .max_w(px(FOLDED_W))
        .overflow_hidden()
        .rounded(px(ROUND))
        .map(|card| match opens_right {
            true => card.rounded_bl(px(ROUND_BY_THE_MARK)),
            false => card.rounded_br(px(ROUND_BY_THE_MARK)),
        })
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .shadow_md()
        .text_type(role)
        .text_color(theme.foreground)
        .occlude()
        .cursor_pointer()
        .role(Role::Button)
        .focusable()
        .aria_label(words::COMMENTS)
        .on_click(opens)
        .opacity(0.)
        .hidden()
        .motion(design::clears_from(stands, folds_once_read(opening)))
        .child(laid_out_whole_while_it_folds);
    let toward_the_mark = BUBBLE_W * (1. - RISES_FROM) / 2.;
    let (slot, anchor, across) = match opens_right {
        true => (div().left_0(), Anchor::BottomLeft, -toward_the_mark),
        false => (div().right_0(), Anchor::BottomRight, toward_the_mark),
    };
    let rises = div()
        .id(ElementId::Name(format!("pages-said-{}", said.seq).into()))
        .motion(comes(RISES_FROM, [across, 8.], springs(0.5, 460)))
        .child(card);
    let mark_middle = slot.absolute().top(relative(0.5));
    let clear = px(OVER_THE_MARK);
    Some(super::popup_clear_of(mark_middle, anchor, clear, rises))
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
