//! A message a finger pulls aside to answer it: the row goes with the finger as far as a control is
//! wide and catches there, and letting go past that opens the reply. The host draws the way back.
use crate::message::ChatMessage;
use crate::{Conversation, InThread, Pane};
use view::design::Ladder;
use view::prelude::*;
use view::wire::Pans;
use view::{Div, Rems, Stateful, TouchPhase};

#[derive(Default)]
pub(crate) struct Swipe {
    is_heard: bool,
    pull: Pull,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Pull {
    #[default]
    Rests,
    /// How far left the finger is from where it began, in rems.
    Held { seq: u64, across: f32 },
    /// Let go of, the row on its way back.
    Returns { seq: u64 },
}

impl Pull {
    fn next(self, seq: u64, phase: TouchPhase, by: f32) -> Pull {
        match (phase, self) {
            (TouchPhase::Started, _) => Pull::Held { seq, across: by },
            (TouchPhase::Moved | TouchPhase::Ended, Pull::Held { seq: held, across })
                if held == seq =>
            {
                let across = across + by;
                Pull::Held { seq, across }
            }
            _ => self,
        }
    }

    fn shift(self, seq: u64, reach: f32) -> f32 {
        match self {
            Pull::Held { seq: held, across } if held == seq => across.clamp(0., reach),
            _ => 0.,
        }
    }

    fn answers(self, seq: u64, reach: f32) -> bool {
        self.shift(seq, reach) >= reach
    }
}

impl Conversation {
    pub(crate) fn hears_pulls(&mut self, is_heard: bool) {
        self.swipe.is_heard = is_heard;
    }

    pub(crate) fn lets_go_of_a_pull(&mut self) {
        self.swipe.pull = Pull::Rests;
    }

    fn takes_a_pull(&self, message: &ChatMessage, pane: Pane) -> bool {
        let stands = !message.deleted && !message.pending && message.thread.is_none();
        let has_threads = crate::place::threads(&self.room_id()) && self.takes_thread_replies();
        self.swipe.is_heard && pane == Pane::Timeline && stands && has_threads
    }

    fn pull_on(&self, message: &ChatMessage, pane: Pane) -> Pull {
        match self.takes_a_pull(message, pane) {
            true => self.swipe.pull,
            false => Pull::Rests,
        }
    }

    fn pulled(&mut self, seq: u64, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let reach = design::ladder(window.touch()).hit.0;
        let moved = f32::from(event.delta.pixel_delta(px(1.)).x);
        let by = -moved / f32::from(window.rem_size());
        let phase = event.touch_phase;
        let was = self.swipe.pull;
        let pull = was.next(seq, phase, by);
        let answers = pull.answers(seq, reach);
        if answers && !was.answers(seq, reach) {
            cx.haptic(Haptic::Catch);
        }
        let is_held = matches!(pull, Pull::Held { .. });
        let lets_go = is_held && matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled);
        self.swipe.pull = match lets_go {
            true => Pull::Returns { seq },
            false => pull,
        };
        if lets_go && answers && phase == TouchPhase::Ended {
            self.reply_in_thread(InThread::under(seq), cx);
        }
        let is_drawn_anew = lets_go || pull.shift(seq, reach) != was.shift(seq, reach);
        if is_drawn_anew {
            cx.notify();
        }
    }
}

pub(crate) fn shifted(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    row: Stateful<Div>,
    ladder: &Ladder,
) -> Stateful<Div> {
    let seq = message.seq;
    let pull = chat.pull_on(message, pane);
    match pull {
        Pull::Held { seq: held, .. } if held == seq => row
            .left(Rems(-pull.shift(seq, ladder.hit.0)))
            .motion(design::stands()),
        Pull::Returns { seq: held } if held == seq => row.motion(design::slides()),
        _ => row,
    }
}

pub(crate) fn around(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    row: AnyElement,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let seq = message.seq;
    let shift = chat.pull_on(message, pane).shift(seq, ladder.hit.0);
    let takes = chat.takes_a_pull(message, pane);
    div()
        .id(format!("chat-message-{}-pull", message.id))
        .relative()
        .w_full()
        .when(takes, |around| {
            let panned = cx.listener(move |chat, event: &ScrollEvent, window, cx| {
                chat.pulled(seq, event, window, cx);
            });
            around.on_scroll_wheel(panned).pans(Pans::Left)
        })
        .child(row)
        .when(shift > 0., |around| {
            around.child(hint(&message.id, shift, theme, ladder))
        })
        .into_any_element()
}

fn hint(id: &str, shift: f32, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let ink = match shift >= ladder.hit.0 {
        true => theme.primary,
        false => theme.muted,
    };
    div()
        .id(format!("chat-message-{id}-pull-hint"))
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(Rems(shift))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon("corner-up-left", ladder.icon).text_color(ink))
}
