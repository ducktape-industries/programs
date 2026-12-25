//! A pressed message, lifted off its room by the finger: the room steps back and the message opens
//! above into reactions and below into what is done with it, with the rest under More. It says which
//! message was pressed, so a long one shows its start alone and the room stays in reach around it.
use view::motion::{Enter, Exit, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::gpui::{linear_color_stop, linear_gradient};
use view::{Div, Point, Rems, Sensor, Stateful, StyleRefinement, TouchPhase};

use super::{actions, message};
use crate::copy_picture::Holder;
use crate::message::ChatMessage;
use crate::state::{Mode, Pane, Spot};
use crate::{Conversation, words};
use view::design::Ladder;

const CARD_TAKES: f32 = 0.75;
const MESSAGE_TAKES: f32 = 0.25;
const LEAST_MESSAGE: Rems = design::rem(72.);
const LEAST_MORE: Rems = design::rem(78.);
const ABOUT: Rems = design::rem(36.);
const GOES_ON: Rems = design::rem(42.);
const COVERED_BY: f32 = 0.7;
const INSET: Rems = design::space::SM;
const HAIRLINE: Pixels = px(1.);
const PAST_THE_ROOM: Pixels = px(-4000.);
const STEPS_BACK_LIGHT: f32 = 0.3;
const STEPS_BACK_DARK: f32 = 0.5;
const NO_SHADE: f32 = 0.004;

const OPENS: Timing = design::along(320, 0, [0.2, 0.9, 0.2, 1.0]);

/// What the card is placed by, as last laid in the view's pixels, and how far a finger has dragged.
/// Each opening is numbered and hears its own sensors: the host tells one that stands nothing twice.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lift {
    opening: u32,
    row: Option<Bounds<Pixels>>,
    message: Option<Pixels>,
    frame: Option<Bounds<Pixels>>,
    layer: Option<Point<Pixels>>,
    origin: Option<Pixels>,
    line: Option<Pixels>,
    pictures: Option<Pixels>,
    dragged: Option<Point<Pixels>>,
}

#[derive(Clone, Copy)]
struct Laid {
    row: Option<Bounds<Pixels>>,
    message: Pixels,
    frame: Bounds<Pixels>,
    layer: Point<Pixels>,
}

impl Lift {
    pub(crate) fn opened_anew(self) -> Self {
        Self {
            opening: self.opening.wrapping_add(1),
            ..Default::default()
        }
    }

    fn laid(&self) -> Option<Laid> {
        Some(Laid {
            row: self.row,
            message: self.message?,
            frame: self.frame?,
            layer: self.layer?,
        })
    }

    fn pictures_moved_by(&self) -> Pixels {
        let edges = self.line.zip(self.pictures);
        let moved_by = edges.map(|(line, pictures)| pictures - line);
        moved_by.unwrap_or_default()
    }
}

/// How tall what opens around the message is.
#[derive(Clone, Copy, Default)]
struct Around {
    above: f32,
    below: f32,
    more: f32,
}

/// The pressed message: where its row begins while the list shows it, how tall the card draws it,
/// where the finger was.
#[derive(Clone, Copy)]
struct Pressed {
    row: Option<f32>,
    tall: f32,
    finger: Option<f32>,
}

/// What the message and the rest under More keep however little room there is.
#[derive(Clone, Copy)]
struct Least {
    message: f32,
    more: f32,
}

/// Where the message stands and, where all of it shows, how far off its row is: its `home`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    top: f32,
    shown: f32,
    more: f32,
    home: Option<f32>,
}

fn message_takes((start, end): (f32, f32), least: f32) -> f32 {
    ((end - start) * MESSAGE_TAKES).max(least)
}

fn stand(pressed: Pressed, room: (f32, f32), around: Around, least: Least) -> Stand {
    let (start, end) = room;
    let most = message_takes(room, least.message);
    let left = (end - start) * CARD_TAKES - around.above - around.below;
    let beside_more = (left - around.more).max(least.message);
    let shown = pressed.tall.min(most).min(beside_more);
    let more = around.more.min((left - shown).max(least.more));
    let first = start + around.above;
    let last = end - more - around.below - shown;
    let by_the_finger = pressed.finger.map(|finger| finger - shown);
    let begins = match (pressed.row, by_the_finger) {
        (Some(row), Some(by_the_finger)) => row.max(by_the_finger),
        (row, by_the_finger) => row.or(by_the_finger).unwrap_or(first),
    };
    let top = begins.min(last).max(first);
    Stand {
        top,
        shown,
        more,
        home: (pressed.row)
            .filter(|_| pressed.tall <= most)
            .map(|row| row - top),
    }
}

impl Conversation {
    pub(crate) fn lifts(&self) -> Option<(Pane, u64)> {
        let menu = self.menu.as_ref()?;
        let opened = matches!(menu.mode, Mode::Lifted | Mode::More);
        opened.then_some((menu.pane, menu.seq))
    }

    pub(crate) fn lifted_by(&self, key: (Pane, u64)) -> Option<u32> {
        (self.lifts() == Some(key)).then_some(self.lift.opening)
    }

    pub(super) fn is_lifted(&self, key: (Pane, u64)) -> bool {
        let least = self.layout.pixels(LEAST_MESSAGE);
        let is_whole =
            |laid: Laid| f32::from(laid.message) <= message_takes(self.room_around(laid), least);
        self.lifts() == Some(key) && self.lift.laid().is_some_and(is_whole)
    }

    pub(super) fn lifts_any(&self) -> bool {
        self.lifts().is_some()
    }

    fn room_around(&self, laid: Laid) -> (f32, f32) {
        let edge = self.layout.pixels(design::space::LG);
        let (start, end) = (laid.frame.top(), laid.frame.bottom());
        (f32::from(start) + edge, f32::from(end) - edge)
    }

    fn finger(&self) -> Option<f32> {
        match self.menu.as_ref()?.spot() {
            Spot::Window((_, down)) => Some(down),
            Spot::Keys => None,
        }
    }

    /// A held message its pane no longer holds is put back, since nothing of it is drawn.
    pub(crate) fn settle_lifted(&mut self, touch: bool, cx: &mut Context<Self>) {
        let is_gone = |(pane, seq): (Pane, u64)| {
            let messages = self.messages(pane);
            !messages.iter().any(|message| message.seq == seq)
        };
        if touch && self.lifts().is_some_and(is_gone) {
            self.puts_back(cx);
        }
    }

    fn puts_back(&mut self, cx: &mut Context<Self>) {
        self.close_menu();
        cx.notify();
    }

    fn dragged(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let by = event.delta.pixel_delta(px(1.));
        let so_far = match event.touch_phase {
            TouchPhase::Started => Some(Point::default()),
            TouchPhase::Moved | TouchPhase::Ended => self.lift.dragged,
            TouchPhase::Cancelled => None,
        };
        let dragged = so_far.map(|so_far| so_far + by);
        let is_over = event.touch_phase == TouchPhase::Ended;
        self.lift.dragged = dragged.filter(|_| !is_over);
        let far = design::TOUCH.hit.to_pixels(window.rem_size());
        let went_far = |dragged: Point<Pixels>| dragged.x.abs().max(dragged.y.abs()) >= far;
        if is_over && dragged.is_some_and(went_far) {
            self.puts_back(cx);
        }
    }
}

fn lets_go<E: InteractiveElement>(over: E, cx: &mut Context<Conversation>) -> E {
    over.on_scroll_wheel(cx.listener(|chat, event: &ScrollEvent, window, cx| {
        chat.dragged(event, window, cx);
    }))
}

fn drawn(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.message = Some(bounds.size.height);
        cx.notify();
    });
    let tall = sensor("chat-lifted-tall", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    let message = &ChatMessage {
        pictures_moved_by: Some(chat.lift.pictures_moved_by()),
        ..message.clone()
    };
    div()
        .absolute()
        .top_0()
        .child(message::still(chat, message, pane, cx, theme, ladder))
        .child(tall)
}

fn hears(chat: &Conversation) -> Stateful<Div> {
    div().id(format!("chat-lift-{}", chat.lift.opening))
}

pub(super) fn row_heard(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Option<Stateful<Div>> {
    if chat.lifts() != Some((pane, message.seq)) {
        return None;
    }
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.row = Some(*bounds);
        cx.notify();
    });
    let from = sensor("lifted-from", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    Some(hears(chat).absolute().inset_0().child(from))
}

pub(crate) fn line_heard(
    chat: &Conversation,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
) -> Option<(Stateful<Div>, Stateful<Div>)> {
    let (pane, seq, _) = holder?;
    if chat.lifts() != Some((pane, seq)) {
        return None;
    }
    let line = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.line = Some(bounds.left());
        cx.notify();
    });
    let pictures = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.pictures = Some(bounds.left());
        cx.notify();
    });
    let over = |heard: Sensor| hears(chat).absolute().inset_0().child(heard);
    let line = sensor("lifted-line", div().size_full()).on_bounds(line);
    let pictures = sensor("lifted-pictures", div().size_full()).on_bounds(pictures);
    Some((
        over(line.absolute().inset_0()),
        over(pictures.absolute().inset_0()),
    ))
}

pub(super) fn frame_heard(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let (pane, seq) = chat.lifts()?;
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == seq)?;
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.frame = Some(*bounds);
        cx.notify();
    });
    let frame = sensor("chat-lifted-frame", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    let unseen = (chat.lift.message.is_none()).then(|| {
        let message = drawn(chat, message, pane, cx, theme, ladder).w_full();
        message.id("lifted-unseen").opacity(0.)
    });
    let heard = hears(chat).absolute().inset_0().overflow_hidden();
    Some(heard.child(frame).children(unseen))
}

pub(super) fn over(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let close = cx.listener(|chat, _: &(), _window, cx| chat.puts_back(cx));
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
    let shade = lets_go(shade, cx);
    let card = (chat.lift.laid()).map(|laid| card(chat, message, pane, laid, cx, theme, ladder));
    Some(
        div()
            .id("chat-lifted")
            .relative()
            .size(px(0.))
            .child(shade)
            .child(
                hears(chat)
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(sensor("chat-lifted-corner", div().size(HAIRLINE)).on_bounds(heard)),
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
        above: if reacts { pixels(ladder.row) } else { 0. },
        below: pixels(ladder.sheet_row),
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
    let pressed = Pressed {
        row: laid.row.map(|row| row.top().into()),
        tall: laid.message.into(),
        finger: chat.finger(),
    };
    let least = Least {
        message: pixels(LEAST_MESSAGE),
        more: pixels(LEAST_MORE),
    };
    let stands = stand(pressed, chat.room_around(laid), around, least);
    let across = laid.row.unwrap_or(laid.frame);
    let (inset, wide) = (px(pixels(INSET)), across.size.width);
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
    let quick = reacts.then(|| {
        let quick = actions::quick(chat, message, pane, cx, theme);
        lets_go(quick.h(ladder.row).motion(design::shuts()), cx)
    });
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.puts_back(cx));
    let cover = div()
        .id("chat-lifted-cover")
        .absolute()
        .inset_0()
        .occlude()
        .role(Role::Button)
        .aria_label(words::CLOSE_ACTIONS)
        .focusable()
        .on_click(close);
    let words = div()
        .id("chat-lifted-message")
        .relative()
        .h(px(stands.shown))
        .overflow_hidden()
        .motion(goes(stands.home))
        .child(
            drawn(chat, message, pane, cx, theme, ladder)
                .left(-inset)
                .w(wide),
        )
        .children((stands.shown < pressed.tall).then(|| goes_on(theme)))
        .child(lets_go(cover, cx));
    let done = actions::cells(chat, message, pane, unfolded, cx, theme, ladder)
        .h(ladder.sheet_row)
        .motion(design::shuts());
    let done = lets_go(done, cx);
    let more = div()
        .id("chat-lifted-more")
        .relative()
        .motion(design::folds())
        .when(unfolded, |list| {
            let about = actions::about(chat, message, theme, ladder).h(ABOUT);
            let rest = div()
                .id("chat-lifted-rest")
                .max_h(px(stands.more) - HAIRLINE)
                .overflow_y_scroll()
                .child(about)
                .children(origin)
                .children(more);
            list.border_t_1().border_color(theme.border).child(rest)
        });
    div()
        .id("chat-lifted-card")
        .absolute()
        .left(across.left() - laid.layer.x + inset)
        .top(px(stands.top - around.above) - laid.layer.y)
        .w(wide - inset * 2.)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .occlude()
        .motion(comes(stands.home))
        .child(ground)
        .children(quick)
        .child(words)
        .child(done)
        .child(more)
}

fn goes_on(theme: &Theme) -> Stateful<Div> {
    let clear = linear_color_stop(theme.background.opacity(0.), 0.);
    let covered = linear_color_stop(theme.background, COVERED_BY);
    div()
        .id("chat-lifted-goes-on")
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(GOES_ON)
        .bg(linear_gradient(180., clear, covered))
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

fn away(home: Option<f32>) -> Pose {
    home.map_or_else(clear, moved)
}

fn comes(home: Option<f32>) -> Motion {
    Motion {
        enter: from(away(home), OPENS),
        change: Some(design::FOLD),
        ..Default::default()
    }
}

fn goes(home: Option<f32>) -> Motion {
    Motion {
        exit: Some(Exit {
            pose: away(home),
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
        above: 48.,
        below: 52.,
        more: 0.,
    };
    const LEAST: Least = Least {
        message: 72.,
        more: 78.,
    };
    const ROOM: (f32, f32) = (100., 700.);

    fn pressed(row: f32, tall: f32, finger: f32) -> Pressed {
        Pressed {
            row: Some(row),
            tall,
            finger: Some(finger),
        }
    }

    fn unfolded(rows: usize, scale: f32) -> Around {
        Around {
            above: AROUND.above * scale,
            below: AROUND.below * scale,
            more: (36. + 52. * rows as f32) * scale + 1.,
        }
    }

    #[test]
    fn a_message_with_room_around_it_opens_where_it_stands() {
        let stands = stand(pressed(300., 60., 330.), ROOM, AROUND, LEAST);
        let there = Stand {
            top: 300.,
            shown: 60.,
            more: 0.,
            home: Some(0.),
        };
        assert_eq!(stands, there);
        let by_the_keys = Pressed {
            finger: None,
            ..pressed(300., 60., 0.)
        };
        assert_eq!(stand(by_the_keys, ROOM, AROUND, LEAST), there);
    }

    #[test]
    fn one_at_an_edge_moves_in_by_what_opens_past_it() {
        let under_the_head = stand(pressed(110., 60., 120.), ROOM, AROUND, LEAST);
        assert_eq!(
            (under_the_head.top, under_the_head.home),
            (148., Some(-38.))
        );
        let more = Around {
            more: 230.,
            ..AROUND
        };
        let over_the_foot = stand(pressed(600., 60., 620.), ROOM, more, LEAST);
        assert_eq!((over_the_foot.top, over_the_foot.home), (358., Some(242.)));
    }

    #[test]
    fn a_long_message_shows_its_start_by_the_finger() {
        for (finger, top) in [(120., 148.), (420., 270.), (690., 498.)] {
            let stands = stand(pressed(-200., 1200., finger), ROOM, AROUND, LEAST);
            assert_eq!((stands.top, stands.shown), (top, 150.), "{finger}");
            assert_eq!(stands.home, None, "its row holds words it does not show");
        }
        let its_own_start = stand(pressed(300., 1200., 330.), ROOM, AROUND, LEAST);
        assert_eq!(its_own_start.top, 300.);
    }

    #[test]
    fn one_whose_row_the_list_no_longer_shows_stands_by_the_finger() {
        let gone = Pressed {
            row: None,
            ..pressed(0., 60., 420.)
        };
        let stands = stand(gone, ROOM, AROUND, LEAST);
        assert_eq!((stands.top, stands.home), (360., None));
        let by_the_keys = Pressed {
            finger: None,
            ..gone
        };
        let stands = stand(by_the_keys, ROOM, AROUND, LEAST);
        assert_eq!((stands.top, stands.home), (148., None));
    }

    #[test]
    fn a_quarter_of_the_room_stays_around_it_on_every_phone_at_any_text_size() {
        let phones = [500., 560., 700., 900.];
        let messages = [40., 150., 400., 5000.];
        for (tall_room, scale) in phones
            .into_iter()
            .flat_map(|tall| [(tall, 1.), (tall, 1.4)])
        {
            let least = Least {
                message: LEAST.message * scale,
                more: LEAST.more * scale,
            };
            for (tall, rows) in messages.into_iter().flat_map(|tall| [(tall, 0), (tall, 9)]) {
                let around = match rows {
                    0 => Around {
                        more: 0.,
                        ..unfolded(0, scale)
                    },
                    rows => unfolded(rows, scale),
                };
                for finger in [101., 300., 99. + tall_room] {
                    let room = (100., 100. + tall_room);
                    let stands = stand(pressed(finger - 20., tall, finger), room, around, least);
                    let begins = stands.top - around.above;
                    let ends = stands.top + stands.shown + around.below + stands.more;
                    let case = format!("{tall_room} {scale} {tall} {rows} {finger}: {stands:?}");
                    assert!(ends - begins <= tall_room * CARD_TAKES + 0.01, "{case}");
                    assert!(begins >= room.0 - 0.01 && ends <= room.1 + 0.01, "{case}");
                    assert!(stands.shown <= tall, "{case}");
                    assert!(rows == 0 || stands.more >= least.more, "{case}");
                }
            }
        }
    }

    #[test]
    fn with_a_keyboard_up_the_message_and_more_keep_their_least() {
        let room = (100., 380.);
        let stands = stand(pressed(-50., 900., 240.), room, unfolded(7, 1.), LEAST);
        assert_eq!((stands.shown, stands.more), (72., 78.));
        assert_eq!(stands.top, 168.);
    }
}
