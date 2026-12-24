//! A pressed message, lifted off its room where it stands: the room steps back and the message opens
//! above into reactions and below into what is done with it, with the rest under More. Its row stays
//! in the list, unseen, so what the list holds never moves.
use view::motion::{Enter, Exit, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, Point, Rems, Stateful, StyleRefinement};

use super::{actions, message};
use crate::message::ChatMessage;
use crate::state::{Mode, Pane};
use crate::{Conversation, words};
use view::design::Ladder;

const ABOVE: Rems = design::rem(54.);
const BELOW: Rems = design::rem(64.);
const ABOUT: Rems = design::rem(36.);
const LEAST: Rems = design::rem(72.);
const INSET: Rems = design::space::SM;
const HAIRLINE: Pixels = px(1.);
const PAST_THE_ROOM: Pixels = px(-4000.);
const STEPS_BACK_LIGHT: f32 = 0.3;
const STEPS_BACK_DARK: f32 = 0.5;
const NO_SHADE: f32 = 0.004;

const OPENS: Timing = design::along(320, 0, [0.2, 0.9, 0.2, 1.0]);

/// Where the pressed row, the conversation and the layer a dialog covers were last laid, and how tall
/// what is said of the message's origin is, all in the view's pixels: what the card is placed by.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lift {
    row: Option<Bounds<Pixels>>,
    frame: Option<Bounds<Pixels>>,
    layer: Option<Point<Pixels>>,
    origin: Option<Pixels>,
}

#[derive(Clone, Copy)]
struct Laid {
    row: Bounds<Pixels>,
    frame: Bounds<Pixels>,
    layer: Point<Pixels>,
}

impl Lift {
    fn laid(&self) -> Option<Laid> {
        Some(Laid {
            row: self.row?,
            frame: self.frame?,
            layer: self.layer?,
        })
    }
}

/// How tall what opens around the message is.
#[derive(Clone, Copy, Default)]
struct Around {
    above: f32,
    below: f32,
    more: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    top: f32,
    shown: f32,
    drawn_up: f32,
    from: f32,
}

fn stand((row, tall): (f32, f32), (start, end): (f32, f32), around: Around, least: f32) -> Stand {
    let room = end - start - around.above - around.below - around.more;
    let shown = tall.min(room.max(least));
    let first = start + around.above;
    let last = end - around.more - around.below - shown;
    let top = row.min(last).max(first);
    let drawn_up = (row - top).clamp(shown - tall, 0.);
    Stand {
        top,
        shown,
        drawn_up,
        from: row - top - drawn_up,
    }
}

impl Conversation {
    fn lifts(&self) -> Option<(Pane, u64)> {
        let menu = self.menu.as_ref()?;
        let opened = matches!(menu.mode, Mode::Lifted | Mode::More);
        opened.then_some((menu.pane, menu.seq))
    }

    pub(super) fn is_lifted(&self, key: (Pane, u64)) -> bool {
        (self.lifts() == Some(key)) & self.lift.laid().is_some()
    }

    pub(super) fn lifts_any(&self) -> bool {
        self.lifts().is_some()
    }
}

pub(super) fn row_heard(
    chat: &Conversation,
    key: (Pane, u64),
    cx: &mut Context<Conversation>,
) -> Option<AnyElement> {
    (chat.lifts() == Some(key)).then(|| {
        let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
            chat.lift.row = Some(*bounds);
            cx.notify();
        });
        sensor("lifted-from", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard)
            .into_any_element()
    })
}

pub(super) fn frame_heard(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
) -> Option<AnyElement> {
    chat.lifts_any().then(|| {
        let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
            chat.lift.frame = Some(*bounds);
            cx.notify();
        });
        sensor("chat-lifted-frame", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(heard)
            .into_any_element()
    })
}

pub(super) fn over(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let lifted = layer(chat, cx, theme, ladder);
    modal_overlay(
        "chat-lifted-overlay",
        words::MESSAGE_ACTIONS,
        screen,
        lifted,
    )
    .fit_base(chat.fits_frame())
    .backdrop(hsla(0., 0., 0., NO_SHADE))
    .on_dismiss(close)
    .into_any_element()
}

fn layer(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let (pane, seq) = chat.lifts()?;
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == seq)?;
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.layer = Some(bounds.origin);
        cx.notify();
    });
    let steps_back = match theme.dark {
        true => STEPS_BACK_DARK,
        false => STEPS_BACK_LIGHT,
    };
    let shade = div()
        .id("chat-lifted-shade")
        .absolute()
        .inset(PAST_THE_ROOM)
        .bg(hsla(0., 0., 0., steps_back))
        .motion(fades(OPENS));
    let card = (chat.lift.laid()).map(|laid| card(chat, message, pane, laid, cx, theme, ladder));
    Some(
        div()
            .id("chat-lifted")
            .relative()
            .size(px(0.))
            .child(shade)
            .child(
                sensor("chat-lifted-corner", div().size(HAIRLINE))
                    .absolute()
                    .top_0()
                    .left_0()
                    .on_bounds(heard),
            )
            .children(card),
    )
}

fn card(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    laid: Laid,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let unfolded = (chat.menu.as_ref()).is_some_and(|menu| menu.mode == Mode::More);
    let reacts = chat.offered(pane, message.seq).react;
    let more = actions::more(chat, message, pane, cx, theme, ladder);
    let origin = origin(chat, message, cx, theme, ladder);
    let origin_tall = (origin.is_some())
        .then_some(chat.lift.origin)
        .flatten()
        .map_or(0., f32::from);
    let pixels = |size: Rems| chat.layout.pixels(size);
    let around = Around {
        above: if reacts { pixels(ABOVE) } else { 0. },
        below: pixels(BELOW),
        more: match unfolded {
            true => {
                pixels(ABOUT)
                    + origin_tall
                    + pixels(ladder.sheet_row) * more.len() as f32
                    + f32::from(HAIRLINE)
            }
            false => 0.,
        },
    };
    let edge = pixels(design::space::LG);
    let (start, end) = (laid.frame.top(), laid.frame.bottom());
    let stands = stand(
        (laid.row.top().into(), laid.row.size.height.into()),
        (f32::from(start) + edge, f32::from(end) - edge),
        around,
        pixels(LEAST),
    );
    let (inset, wide) = (px(pixels(INSET)), laid.row.size.width);
    let ground = div()
        .id("ground")
        .absolute()
        .top(px(0.))
        .right(px(0.))
        .bottom(px(0.))
        .left(px(0.))
        .bg(theme.background)
        .shadow_lg()
        .motion(opens_from(&around, inset));
    let words = div()
        .id("chat-lifted-message")
        .relative()
        .h(px(stands.shown))
        .overflow_hidden()
        .motion(goes_home(stands.from))
        .child(
            div()
                .absolute()
                .top(px(stands.drawn_up))
                .left(-inset)
                .w(wide)
                .child(message::still(chat, message, pane, cx, theme, ladder)),
        )
        .child(div().id("chat-lifted-cover").absolute().inset_0().occlude());
    let quick = reacts.then(|| {
        actions::quick(chat, message, pane, cx, theme)
            .h(ABOVE)
            .motion(design::shuts())
    });
    let done = actions::cells(chat, message, pane, unfolded, cx, theme, ladder)
        .h(BELOW)
        .motion(design::shuts());
    let more = div()
        .id("chat-lifted-more")
        .relative()
        .motion(design::folds())
        .when(unfolded, |list| {
            let about = actions::about(chat, message, theme, ladder).h(ABOUT);
            list.border_t_1()
                .border_color(theme.border)
                .child(about)
                .children(origin)
                .children(more)
        });
    div()
        .id("chat-lifted-card")
        .absolute()
        .left(laid.row.left() - laid.layer.x + inset)
        .top(px(stands.top - around.above) - laid.layer.y)
        .w(wide - inset * 2.)
        .occlude()
        .motion(comes_from(stands.from))
        .child(ground)
        .children(quick)
        .child(words)
        .child(done)
        .child(more)
}

fn origin(
    chat: &Conversation,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let has_no_name_to_press = chat.full_width && !message.show_author;
    if !has_no_name_to_press {
        return None;
    }
    let about = crate::post_debug::about(chat, message, theme, ladder)?;
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.origin = Some(bounds.size.height);
        cx.notify();
    });
    let tall = sensor("chat-lifted-origin-tall", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    let origin = div().id("chat-lifted-origin").relative().flex_none();
    Some(origin.child(about).child(tall))
}

fn from(pose: Pose, timing: Timing) -> Option<Enter> {
    Some(Enter {
        pose,
        timing,
        ..Default::default()
    })
}

fn clear() -> Pose {
    Pose {
        style: Some(StyleRefinement::default().opacity(0.)),
        ..Default::default()
    }
}

fn moved(by: f32) -> Pose {
    Pose {
        translate: Some([0., by]),
        ..Default::default()
    }
}

fn fades(timing: Timing) -> Motion {
    Motion {
        enter: from(clear(), timing),
        ..design::shuts()
    }
}

fn opens_from(around: &Around, inset: Pixels) -> Motion {
    let shut = StyleRefinement::default()
        .top(px(around.above))
        .right(-inset)
        .bottom(px(around.below))
        .left(-inset);
    Motion {
        enter: from(
            Pose {
                style: Some(shut),
                ..Default::default()
            },
            OPENS,
        ),
        ..design::shuts()
    }
}

fn comes_from(by: f32) -> Motion {
    Motion {
        enter: from(moved(by), OPENS),
        change: Some(design::FOLD),
        ..Default::default()
    }
}

fn goes_home(by: f32) -> Motion {
    Motion {
        exit: Some(Exit {
            pose: moved(by),
            timing: design::SHUTS,
            ..Default::default()
        }),
        change: Some(design::FOLD),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AROUND: Around = Around {
        above: 54.,
        below: 64.,
        more: 0.,
    };
    const ROOM: (f32, f32) = (100., 700.);

    #[test]
    fn a_message_with_room_around_it_opens_where_it_stands() {
        let stands = stand((300., 60.), ROOM, AROUND, 72.);
        let there = Stand {
            top: 300.,
            shown: 60.,
            drawn_up: 0.,
            from: 0.,
        };
        assert_eq!(stands, there);
    }

    #[test]
    fn one_at_an_edge_moves_in_by_what_opens_past_it() {
        let under_the_head = stand((110., 60.), ROOM, AROUND, 72.);
        assert_eq!((under_the_head.top, under_the_head.from), (154., -44.));
        let more = Around {
            more: 230.,
            ..AROUND
        };
        let over_the_foot = stand((600., 60.), ROOM, more, 72.);
        assert_eq!((over_the_foot.top, over_the_foot.from), (346., 254.));
    }

    #[test]
    fn a_message_taller_than_the_room_keeps_its_words_where_they_were() {
        let stands = stand((-200., 1200.), ROOM, AROUND, 72.);
        assert_eq!((stands.top, stands.shown), (154., 482.));
        assert_eq!((stands.drawn_up, stands.from), (-354., 0.));
    }
}
