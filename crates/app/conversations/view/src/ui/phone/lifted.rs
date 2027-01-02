//! A pressed message stays where it stands, sharp, under a veil of the room's own ground that lies
//! over all the rest. Its reactions and what is done with it float apart from it, with the rest under
//! More, and are placed by where the host laid the message and the list it stands in.
use view::methods::FrameLayout;
use view::motion::{Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, Point, Rems, Size, Stateful, StyleRefinement, TouchPhase};

use super::actions;
use crate::message::ChatMessage;
use crate::state::{Mode, Pane};
use crate::{Conversation, words};
use view::design::Ladder;

const MOST_OF_THE_ROOM: f32 = 0.75;
const ENOUGH_OF_THE_ROOM: f32 = 0.4;
const LEAST_MORE: Rems = design::rem(78.);
const ABOUT: Rems = design::rem(36.);
const ROWS_OF_MORE_UNDER_IT: f32 = 3.;
const GAP: Rems = design::space::SM;
const HAIRLINE: Pixels = px(1.);
const EDGES: f32 = 2.;
const VEIL_REACHES: Pixels = px(4000.);
const VEILED: f32 = 0.76;
const NO_SHADE: f32 = 0.004;
const COMES_FROM: f32 = 8.;

const OPENS: Timing = design::along(320, 0, [0.2, 0.9, 0.2, 1.0]);

/// What the host last laid for this opening, in the view's pixels, and how far a finger dragged.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lift {
    opening: u32,
    row: Option<Bounds<Pixels>>,
    list: Option<Bounds<Pixels>>,
    room: Option<Bounds<Pixels>>,
    /// A hairline down the side of all the modal lies over: what floats is placed from its head.
    over: Option<Bounds<Pixels>>,
    dragged: Option<Point<Pixels>>,
}

impl Lift {
    pub(crate) fn opened_anew(self) -> Self {
        Self {
            opening: self.opening.wrapping_add(1),
            ..Default::default()
        }
    }
}

/// What the room shows of the pressed message: none where the list has it out of sight. What floats
/// stands in `room`, or in `covered`, all the modal lies over in that width, where the room is lower
/// than its folded panel.
#[derive(Clone, Copy)]
struct Laid {
    message: Option<Bounds<Pixels>>,
    room: Bounds<Pixels>,
    covered: Bounds<Pixels>,
    layer: Point<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: f32,
    end: f32,
}

impl Span {
    fn down(bounds: Bounds<Pixels>) -> Self {
        Self {
            start: bounds.top().into(),
            end: bounds.bottom().into(),
        }
    }

    fn tall(self) -> f32 {
        self.end - self.start
    }

    fn within(self, edge: f32) -> Self {
        Self {
            start: self.start + edge,
            end: self.end - edge,
        }
    }

    fn foot(self) -> Self {
        Self {
            start: self.end,
            end: self.end,
        }
    }

    fn up_to(self, end: f32) -> Self {
        Self {
            start: self.start,
            end: self.end.min(end).max(self.start),
        }
    }

    fn down_from(self, start: f32) -> Self {
        Self {
            start: self.start.max(start).min(self.end),
            end: self.end,
        }
    }
}

/// How tall what opens is, the reactions only where the reader may react.
#[derive(Clone, Copy)]
struct Parts {
    quick: Option<f32>,
    done: f32,
    more: f32,
    is_unfolded: bool,
}

impl Parts {
    fn quick_alone(&self) -> f32 {
        self.quick.map_or(0., |quick| quick + EDGES)
    }

    fn done_alone(&self) -> f32 {
        self.done + EDGES
    }

    fn together(&self) -> f32 {
        self.quick.unwrap_or_default() + self.done + EDGES
    }

    fn unfolded(&self) -> f32 {
        match self.is_unfolded {
            true => self.more,
            false => 0.,
        }
    }
}

/// How far what floats stands from the message, and how much of More has to show.
#[derive(Clone, Copy)]
struct Keeps {
    gap: f32,
    more_under_it: f32,
    more: f32,
}

/// Where the reactions stand if apart, where the panel does, and what the veil leaves out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    quick: Option<f32>,
    top: f32,
    most: f32,
    more: f32,
    is_one_scroller: bool,
    sharp: Span,
}

/// Around the message where there is room for that, else all of it in one panel on the side that has
/// enough. Where neither has, the panel stands at the end of the room where it hides less of the
/// message, and at the foot beside one that begins where the room does. Folded it is cut only in a room
/// lower than it is.
fn stand(message: Span, room: Span, parts: Parts, keeps: Keeps) -> Stand {
    let above = message.start - keeps.gap - room.start;
    let below = room.end - keeps.gap - message.end;
    let under_it = message.end + keeps.gap;
    let asked_under_it = parts.done_alone() + parts.more.min(keeps.more_under_it);
    let stands_around_it = (above >= parts.quick_alone()) & (below >= asked_under_it);
    if stands_around_it {
        let over_it = message.start - keeps.gap - parts.quick_alone();
        return Stand {
            quick: parts.quick.map(|_| over_it),
            top: under_it,
            most: below,
            more: parts.unfolded().min(below - parts.done_alone()),
            is_one_scroller: false,
            sharp: message,
        };
    }
    let whole = parts.together() + parts.unfolded();
    let least = parts.together() + parts.more.min(keeps.more);
    let uncut = Some(parts.together()).filter(|folded| *folded <= room.tall());
    let uncut = uncut.unwrap_or_default();
    let enough = least.min((room.tall() * ENOUGH_OF_THE_ROOM).max(uncut));
    let (top, most, sharp) = match (above >= enough, below >= enough) {
        (true, _) => (message.start - keeps.gap - whole.min(above), above, message),
        (false, true) => (under_it, below, message),
        (false, false) => {
            let most = (room.tall() * MOST_OF_THE_ROOM).max(uncut);
            let tall = whole.min(most);
            match (above > 0.) & (above > below) {
                true => {
                    let top = (message.start - keeps.gap - tall).max(room.start);
                    (top, most, message.down_from(top + tall))
                }
                false => {
                    let top = under_it.min(room.end - tall);
                    (top, most, message.up_to(top))
                }
            }
        }
    };
    let left_for_more = most - parts.together();
    Stand {
        quick: None,
        top,
        most,
        more: parts.unfolded().min(left_for_more.max(0.)),
        is_one_scroller: left_for_more < parts.unfolded().min(keeps.more),
        sharp,
    }
}

impl Conversation {
    pub(crate) fn lifts(&self) -> Option<(Pane, u64)> {
        let menu = self.menu.as_ref()?;
        let opened = matches!(menu.mode, Mode::Lifted | Mode::More);
        opened.then_some((menu.pane, menu.seq))
    }

    pub(super) fn is_lifted(&self, key: (Pane, u64)) -> bool {
        self.lifts() == Some(key)
    }

    pub(super) fn lifts_any(&self) -> bool {
        self.lifts().is_some()
    }

    pub(crate) fn keeps_the_rows_it_laid(&self, pane: Pane, touch: bool) -> bool {
        let is_laid = self.drawn(pane).borrow().listing.is_some();
        touch & is_laid & self.lifts_any()
    }

    fn laid(&self) -> Option<Laid> {
        let (room, over) = self.lift.room.zip(self.lift.over)?;
        let (wide, tall) = self.layout.window;
        let window = Bounds {
            origin: Point::default(),
            size: Size {
                width: px(wide),
                height: px(tall),
            },
        };
        let laid_out = self.laid_out_as();
        let on_screen = |bounds: Bounds<Pixels>| match laid_out {
            FrameLayout::Flow => bounds.intersect(&window),
            FrameLayout::Fill | FrameLayout::Fit => bounds,
        };
        let covered = on_screen(Bounds {
            origin: Point {
                x: room.origin.x,
                y: over.origin.y,
            },
            size: Size {
                width: room.size.width,
                height: over.size.height,
            },
        });
        let room = on_screen(room);
        let list = self.lift.list.unwrap_or(room).intersect(&room);
        let shown = self.lift.row.map(|row| row.intersect(&list));
        Some(Laid {
            message: shown.filter(|shown| !shown.is_empty()),
            room: match laid_out {
                FrameLayout::Fill => room,
                FrameLayout::Fit | FrameLayout::Flow => covered,
            },
            covered,
            layer: over.origin,
        })
    }

    pub(crate) fn settle_lifted(&mut self, touch: bool, cx: &mut Context<Self>) {
        let is_gone = |(pane, seq): (Pane, u64)| {
            let messages = self.fold(pane);
            !messages.iter().any(|message| message.seq == seq)
        };
        if touch && self.lifts().is_some_and(is_gone) {
            self.puts_back(cx);
        }
    }

    fn brings_the_lifted_into_sight(&self) {
        let laid = self.lift.row.zip(self.lift.list);
        let shows = laid.is_some_and(|(row, list)| !row.intersect(&list).is_empty());
        let Some((pane, seq)) = self.lifts().filter(|_| !shows) else {
            return;
        };
        let id = self.message_id_at(pane, seq);
        let drawn = self.drawn(pane);
        let drawn = drawn.borrow();
        let row = (drawn.keys.iter()).position(|key| id.as_ref() == Some(key));
        if let Some(((_, state), row)) = drawn.list.as_ref().zip(row) {
            state.scroll_to_reveal_item(row);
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

fn lets_go_unless<E: InteractiveElement>(
    it_scrolls: bool,
    over: E,
    cx: &mut Context<Conversation>,
) -> E {
    match it_scrolls {
        true => over,
        false => lets_go(over, cx),
    }
}

fn hears(chat: &Conversation) -> Stateful<Div> {
    div().id(format!("chat-lift-{}", chat.lift.opening))
}

pub(super) fn row_heard(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    begins: Rems,
    cx: &mut Context<Conversation>,
) -> Option<Stateful<Div>> {
    if !chat.is_lifted((pane, message.seq)) {
        return None;
    }
    let heard = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.lift.row = Some(*bounds);
        cx.notify();
    });
    let row = sensor("chat-lifted-row", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    Some(hears(chat).absolute().inset_0().top(begins).child(row))
}

pub(super) fn list_heard_after_its_rows(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Option<Stateful<Div>> {
    let (lifted, _) = chat.lifts()?;
    let holds_it = pane == lifted;
    let is_the_room = pane.root() == chat.thread_alone();
    let id = match (is_the_room, holds_it) {
        (true, _) => "chat-lifted-room",
        (false, true) => "chat-lifted-list",
        (false, false) => return None,
    };
    let heard = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, cx| {
        if holds_it {
            chat.lift.list = Some(*bounds);
        }
        if is_the_room {
            chat.lift.room = Some(*bounds);
            chat.brings_the_lifted_into_sight();
        }
        cx.notify();
    });
    let list = sensor(id, div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(heard);
    Some(hears(chat).absolute().inset_0().child(list))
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
        chat.lift.over = Some(*bounds);
        cx.notify();
    });
    let side = hears(chat)
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(HAIRLINE)
        .child(
            sensor("chat-lifted-side", div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(heard),
        );
    let laid = chat.laid();
    let opened = laid.map(|laid| opened(chat, message, pane, laid, cx, theme, ladder));
    Some(
        div()
            .id("chat-lifted")
            .relative()
            .w(px(0.))
            .flex_1()
            .child(side)
            .children(opened.into_iter().flatten()),
    )
}

fn opened(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    laid: Laid,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<Stateful<Div>> {
    let pixels = |size: Rems| chat.layout.pixels(size);
    let on_the_strip = &theme.on_any_ground();
    let is_unfolded = (chat.menu.as_ref()).is_some_and(|menu| menu.mode == Mode::More);
    let across = laid.message.unwrap_or(laid.room);
    let inset = px(pixels(match chat.layout.narrow() {
        true => design::space::SM,
        false => design::space::BLOCK,
    }));
    let wide = across.size.width - inset * 2.;
    let within = f32::from(wide) - EDGES;
    let reacts = chat.offered(pane, message.seq).react;
    let quick = reacts.then(|| actions::quick(chat, message, pane, within, cx, on_the_strip));
    let quick = quick.map(|quick| (ladder.row * quick.count as f32, quick.drawn));
    let asked = (is_unfolded, within);
    let (done, selects) = actions::cells(chat, message, pane, asked, cx, on_the_strip, ladder);
    let done_tall = ladder.sheet_row * done.count as f32;
    let more = actions::more(chat, message, pane, selects, cx, on_the_strip, ladder);
    let more_tall = ladder.sheet_row * more.len() as f32;
    let parts = Parts {
        quick: quick.as_ref().map(|(tall, _)| pixels(*tall)),
        done: pixels(done_tall),
        more: pixels(ABOUT) + pixels(more_tall) + f32::from(HAIRLINE),
        is_unfolded,
    };
    let keeps = Keeps {
        gap: pixels(GAP),
        more_under_it: pixels(ABOUT) + pixels(ladder.sheet_row) * ROWS_OF_MORE_UNDER_IT,
        more: pixels(LEAST_MORE),
    };
    let inside = |room: Bounds<Pixels>| Span::down(room).within(pixels(GAP));
    let room = Some(inside(laid.room)).filter(|room| room.tall() >= parts.together());
    let room = room.unwrap_or_else(|| inside(laid.covered));
    let pressed = laid.message.map_or(room.foot(), Span::down);
    let stands = stand(pressed, room, parts, keeps);
    let left = across.left() - laid.layer.x;
    let down = |at: f32| px(at) - laid.layer.y;
    let strip = |id: &'static str, top: f32| {
        let from = match top >= pressed.end {
            true => -COMES_FROM,
            false => COMES_FROM,
        };
        div()
            .id(id)
            .absolute()
            .left(left + inset)
            .top(down(top))
            .w(wide)
            .bg(theme.surface_raised)
            .border_1()
            .border_color(theme.border_strong)
            .shadow_lg()
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .occlude()
            .motion(comes(from))
    };
    let quick =
        quick.map(|(tall, quick)| lets_go_unless(stands.is_one_scroller, quick.h(tall), cx));
    let (apart, joined) = match stands.quick {
        Some(top) => (quick.map(|quick| (top, quick)), None),
        None => (None, quick),
    };
    let apart = apart.map(|(top, quick)| strip("chat-lifted-reactions", top).child(quick));
    let joined = joined.map(|quick| quick.border_b_1().border_color(theme.border_strong));
    let done = lets_go_unless(stands.is_one_scroller, done.drawn.h(done_tall), cx);
    let more = div()
        .id("chat-lifted-more")
        .relative()
        .motion(design::folds())
        .when(is_unfolded, |list| {
            let about = actions::about(message, theme, ladder).h(ABOUT);
            let rest = div()
                .id("chat-lifted-rest")
                .when(!stands.is_one_scroller, |rest| {
                    (rest.max_h(px(stands.more) - HAIRLINE)).overflow_y_scroll()
                })
                .child(about)
                .children(more);
            (list.border_t_1().border_color(theme.border_strong)).child(rest)
        });
    let panel = strip("chat-lifted-card", stands.top)
        .when(stands.is_one_scroller, |panel| {
            panel.max_h(px(stands.most)).overflow_y_scroll()
        })
        .children(joined)
        .child(done)
        .child(more);
    let sharp = Bounds {
        origin: Point {
            x: left,
            y: down(stands.sharp.start),
        },
        size: Size {
            width: across.size.width,
            height: px(stands.sharp.tall()),
        },
    };
    let veil = veil(sharp, cx, theme);
    let cover = cover(sharp, cx);
    ([veil].into_iter().chain(apart))
        .chain([cover, panel])
        .collect()
}

fn veil(sharp: Bounds<Pixels>, cx: &mut Context<Conversation>, theme: &Theme) -> Stateful<Div> {
    let both_ways = VEIL_REACHES * 2.;
    let veil = div()
        .id("chat-lifted-veil")
        .absolute()
        .left(sharp.left() - VEIL_REACHES)
        .top(sharp.top() - VEIL_REACHES)
        .w(sharp.size.width + both_ways)
        .h(sharp.size.height + both_ways)
        .border(VEIL_REACHES)
        .border_color(theme.background.opacity(VEILED))
        .motion(comes(0.));
    lets_go(veil, cx)
}

fn cover(sharp: Bounds<Pixels>, cx: &mut Context<Conversation>) -> Stateful<Div> {
    let close = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.puts_back(cx));
    let cover = div()
        .id("chat-lifted-cover")
        .absolute()
        .left(sharp.left())
        .top(sharp.top())
        .w(sharp.size.width)
        .h(sharp.size.height)
        .occlude()
        .role(Role::Button)
        .aria_label(words::CLOSE_ACTIONS)
        .focusable()
        .on_click(close);
    lets_go(cover, cx)
}

fn comes(from: f32) -> Motion {
    let unseen = Pose {
        style: Some(StyleRefinement::default().opacity(0.)),
        translate: Some([0., from]),
        ..Default::default()
    };
    Motion {
        change: Some(design::FOLD),
        exit: design::shuts().exit,
        ..design::comes_from(unseen, OPENS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Span = Span {
        start: 8.,
        end: 532.,
    };
    const KEEPS: Keeps = Keeps {
        gap: 8.,
        more_under_it: 192.,
        more: 78.,
    };
    const FOLDED: Parts = Parts {
        quick: Some(48.),
        done: 52.,
        more: 401.,
        is_unfolded: false,
    };
    const UNFOLDED: Parts = Parts {
        is_unfolded: true,
        ..FOLDED
    };

    fn message(start: f32, tall: f32) -> Span {
        Span {
            start,
            end: start + tall,
        }
    }

    fn panel(stands: Stand, parts: Parts) -> Span {
        let first = match stands.quick {
            Some(_) => parts.done_alone(),
            None => parts.together(),
        };
        message(stands.top, (first + stands.more).min(stands.most))
    }

    #[test]
    fn one_with_room_around_it_has_its_reactions_over_it_and_the_rest_under_it() {
        let words = message(200., 60.);
        let stands = stand(words, ROOM, FOLDED, KEEPS);
        assert_eq!((stands.quick, stands.top), (Some(142.), 268.));
        assert_eq!((stands.sharp, stands.more), (words, 0.));
        let unfolded = stand(words, ROOM, UNFOLDED, KEEPS);
        assert_eq!((unfolded.quick, unfolded.top), (Some(142.), 268.));
        assert_eq!(panel(unfolded, UNFOLDED).end, ROOM.end);
    }

    #[test]
    fn one_right_over_the_field_has_all_of_it_in_one_panel_over_it() {
        let words = message(470., 60.);
        for parts in [FOLDED, UNFOLDED] {
            let stands = stand(words, ROOM, parts, KEEPS);
            assert_eq!((stands.quick, stands.sharp), (None, words));
            assert_eq!(panel(stands, parts).end, words.start - KEEPS.gap);
        }
    }

    #[test]
    fn one_at_the_top_has_all_of_it_in_one_panel_under_it() {
        let words = message(0., 60.);
        for parts in [FOLDED, UNFOLDED] {
            let stands = stand(words, ROOM, parts, KEEPS);
            assert_eq!((stands.quick, stands.sharp), (None, words));
            assert_eq!(stands.top, words.end + KEEPS.gap);
        }
    }

    #[test]
    fn one_that_fills_the_room_is_sharp_as_far_as_the_panel_at_the_foot() {
        let words = message(0., 540.);
        let folded = stand(words, ROOM, FOLDED, KEEPS);
        assert_eq!(panel(folded, FOLDED), message(430., 102.));
        assert_eq!(folded.sharp, message(0., 430.));
        let unfolded = stand(words, ROOM, UNFOLDED, KEEPS);
        assert_eq!(panel(unfolded, UNFOLDED), message(139., 393.));
        assert_eq!(unfolded.sharp, message(0., 139.));
        let laid = message(56.2, 300.2);
        let stands = stand(laid, laid.within(8.), FOLDED, KEEPS);
        assert_eq!(stands.sharp.start, laid.start, "at a part of a pixel");
        assert_eq!(stands.sharp.end, stands.top);
    }

    #[test]
    fn a_low_room_shows_the_panel_whole_where_it_hides_less_of_the_message() {
        let room = Span {
            start: 8.,
            end: 193.,
        };
        let last = stand(message(104., 89.), room, FOLDED, KEEPS);
        assert_eq!(panel(last, FOLDED), message(8., 102.));
        assert_eq!(last.sharp, message(110., 83.));
        let first = stand(message(8., 89.), room, FOLDED, KEEPS);
        assert_eq!(panel(first, FOLDED), message(91., 102.));
        assert_eq!(first.sharp, message(8., 83.));
        assert!(!last.is_one_scroller & !first.is_one_scroller);
        let lower = room.up_to(98.);
        let words = message(60., 38.);
        let cut = stand(words, lower, FOLDED, KEEPS);
        assert!(cut.is_one_scroller);
        assert_eq!((panel(cut, FOLDED), cut.sharp), (message(8., 44.), words));
    }

    #[test]
    fn one_out_of_sight_leaves_the_panel_at_the_foot() {
        let stands = stand(ROOM.foot(), ROOM, FOLDED, KEEPS);
        assert_eq!(panel(stands, FOLDED).end, ROOM.end - KEEPS.gap);
    }

    #[test]
    fn a_panel_too_low_to_show_more_is_one_scroller() {
        let room = Span {
            start: 8.,
            end: 238.,
        };
        let words = message(160., 60.);
        assert!(!stand(words, room, FOLDED, KEEPS).is_one_scroller);
        let unfolded = stand(words, room, UNFOLDED, KEEPS);
        assert!(unfolded.is_one_scroller);
        assert_eq!(panel(unfolded, UNFOLDED), message(8., 144.));
    }

    #[test]
    fn wherever_a_message_stands_what_floats_keeps_its_side_and_stays_in_the_room() {
        let rooms = [130., 255., 304., 524., 900.];
        let messages = [24., 60., 150., 400., 2000.];
        for (room, tall) in (rooms.into_iter()).flat_map(|room| messages.map(|tall| (room, tall))) {
            let room = message(8., room);
            let mut start = 9. - tall;
            while start < room.end {
                let shown = Span {
                    start: start.max(0.),
                    end: (start + tall).min(room.end + 8.),
                };
                let folded = stand(shown, room, FOLDED, KEEPS);
                let unfolded = stand(shown, room, UNFOLDED, KEEPS);
                let case = format!("{room:?} {shown:?} {folded:?} {unfolded:?}");
                assert_eq!(folded.quick, unfolded.quick, "{case}");
                for (stands, parts) in [(folded, FOLDED), (unfolded, UNFOLDED)] {
                    let panel = panel(stands, parts);
                    let top = stands.quick.unwrap_or(panel.start);
                    assert!(top >= room.start - 0.01, "{case}");
                    assert!(panel.end <= room.end + 0.01, "{case}");
                    let is_over_it = panel.end <= stands.sharp.start;
                    let is_under_it = panel.start >= stands.sharp.end;
                    let is_all_veiled = stands.sharp.tall() == 0.;
                    assert!(is_over_it | is_under_it | is_all_veiled, "{case}");
                    let hides_some = stands.sharp != shown;
                    let most = (room.tall() * MOST_OF_THE_ROOM).max(parts.together());
                    assert!(!hides_some | (panel.tall() <= most + 0.01), "{case}");
                    let is_whole = stands.quick.is_some() | (stands.most >= parts.together());
                    assert!(is_whole, "{case}");
                }
                assert!(!folded.is_one_scroller, "{case}");
                start += 7.;
            }
        }
    }
}
