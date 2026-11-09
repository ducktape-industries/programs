//! A row a finger drags sideways: where it is held, where it was let go, and UIKit's default
//! spring (mass 3, stiffness 1000, damping 500) that carries it the rest of the way.
use crate::Telegram;
use crate::chats::Peer;
use view::prelude::*;
use view::wire::interactivity::TouchPhase;
use view::{AnimationFrame, Window};

const SPRING_RATE: f32 = 18.257_418;
const SPRING_SETTLED_AFTER: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Chat(Peer),
    Message(i32),
}

pub(crate) enum Pan {
    Began,
    Held,
    LetGo(f32),
}

struct Held {
    row: Row,
    from: f32,
    across: f32,
    down: f32,
}

struct Settling {
    row: Row,
    from: f32,
    to: f32,
    seconds: f32,
}

#[derive(Default)]
pub(crate) struct Swipe {
    held: Option<Held>,
    settling: Option<Settling>,
    frame_asked: bool,
}

impl Held {
    fn at(&self) -> f32 {
        match self.across.abs() > self.down.abs() {
            true => self.from + self.across,
            false => self.from,
        }
    }
}

impl Swipe {
    pub(crate) fn offset(&self, row: Row, rest: f32) -> f32 {
        if let Some(held) = self.held.as_ref().filter(|held| held.row == row) {
            return held.at();
        }
        match self
            .settling
            .as_ref()
            .filter(|settling| settling.row == row)
        {
            Some(settling) => {
                let t = settling.seconds * SPRING_RATE;
                let left = (-t).exp() * (1. + t);
                settling.to + (settling.from - settling.to) * left
            }
            None => rest,
        }
    }

    fn pan(&mut self, row: Row, rest: f32, event: &ScrollWheelEvent) -> Pan {
        let delta = event.delta.pixel_delta(px(1.));
        let (across, down) = (f32::from(delta.x), f32::from(delta.y));
        match TouchPhase::from(event.touch_phase) {
            TouchPhase::Started => {
                let from = self.offset(row, rest);
                self.settling = self.settling.take().filter(|settling| settling.row != row);
                self.held = Some(Held {
                    row,
                    from,
                    across,
                    down,
                });
                Pan::Began
            }
            TouchPhase::Moved => {
                if let Some(held) = self.held.as_mut().filter(|held| held.row == row) {
                    held.across += across;
                    held.down += down;
                }
                Pan::Held
            }
            TouchPhase::Cancelled => match self.held.take_if(|held| held.row == row) {
                Some(held) => Pan::LetGo(held.from),
                None => Pan::Held,
            },
            TouchPhase::Ended => match self.held.take_if(|held| held.row == row) {
                Some(mut held) => {
                    held.across += across;
                    held.down += down;
                    Pan::LetGo(held.at())
                }
                None => Pan::Held,
            },
        }
    }

    fn advance(&mut self, elapsed: f32) -> bool {
        let Some(settling) = self.settling.as_mut() else {
            return false;
        };
        settling.seconds += elapsed;
        if settling.seconds >= SPRING_SETTLED_AFTER {
            self.settling = None;
        }
        self.settling.is_some()
    }
}

pub(crate) fn chat_actions_width(ladder: &design::Ladder) -> f32 {
    2. * ladder.row_tall.0 * design::ROOT as f32
}

pub(crate) fn reply_reach(ladder: &design::Ladder) -> f32 {
    ladder.hit.0 * design::ROOT as f32
}

impl Telegram {
    pub(crate) fn chat_row_rest(&self, peer: Peer, reach: f32) -> f32 {
        match self.chats.revealed == Some(peer) {
            true => -reach,
            false => 0.,
        }
    }

    pub(crate) fn chat_row_panned(
        &mut self,
        peer: Peer,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reach = chat_actions_width(&design::ladder(window.touch()));
        let row = Row::Chat(peer);
        let rest = self.chat_row_rest(peer, reach);
        match self.swipe.pan(row, rest, event) {
            Pan::Began if self.chats.revealed != Some(peer) => self.chats.revealed = None,
            Pan::Began | Pan::Held => {}
            Pan::LetGo(at) => {
                let at = at.clamp(-reach, 0.);
                let revealed = at < -reach / 2.;
                self.chats.revealed = revealed.then_some(peer);
                let to = match revealed {
                    true => -reach,
                    false => 0.,
                };
                self.settle(row, at, to, window, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn chat_row_clicked(
        &mut self,
        peer: Peer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(revealed) = self.chats.revealed.take() else {
            self.open_chat(peer, cx);
            return;
        };
        let reach = chat_actions_width(&design::ladder(window.touch()));
        self.settle(Row::Chat(revealed), -reach, 0., window, cx);
        cx.notify();
    }

    pub(crate) fn message_panned(
        &mut self,
        id: i32,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reach = reply_reach(&design::ladder(window.touch()));
        let row = Row::Message(id);
        if let Pan::LetGo(at) = self.swipe.pan(row, 0., event) {
            let at = at.clamp(-reach, 0.);
            if at <= -reach {
                self.reply_to_message(id, window, cx);
            }
            self.settle(row, at, 0., window, cx);
        }
        cx.notify();
    }

    fn settle(
        &mut self,
        row: Row,
        from: f32,
        to: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.swipe.settling = (from != to).then_some(Settling {
            row,
            from,
            to,
            seconds: 0.,
        });
        let frame_is_needed = self.swipe.settling.is_some() && !self.swipe.frame_asked;
        if frame_is_needed {
            self.ask_swipe_frame(window, cx);
        }
    }

    fn ask_swipe_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.swipe.frame_asked = true;
        window.request_animation_frame(cx.listener(
            |view: &mut Telegram, frame: &AnimationFrame, window, cx| {
                view.swipe.frame_asked = false;
                if view.swipe.advance(frame.elapsed.as_secs_f32()) {
                    view.ask_swipe_frame(window, cx);
                }
                cx.notify();
            },
        ));
    }
}
