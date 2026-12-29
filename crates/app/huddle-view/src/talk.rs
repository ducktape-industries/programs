//! The key that holds the microphone open for as long as it is down, for somebody muted in a call, who is
//! muted again as it comes up.
use view::prelude::*;
use view::{Div, Keystroke, ModifiersChangedEvent, Stateful};

use crate::shortcuts::TALK;
use crate::ui::ROOM;
use crate::words::{self, Device};
use crate::{Huddle, trouble};

impl Huddle {
    pub(crate) fn sends_voice(&self) -> bool {
        !self.muted || self.key_held_to_talk().is_some()
    }

    pub(crate) fn is_drawn_muted(&self) -> bool {
        let is_microphone_open = self.mic_state.status == MediaStatus::Live;
        let is_held_open = self.key_held_to_talk().is_some() && is_microphone_open;
        self.muted && !is_held_open
    }

    fn key_held_to_talk(&self) -> Option<&Keystroke> {
        self.call.as_ref()?.key_held_to_talk.as_ref()
    }

    pub(crate) fn lets_go_of_key_held_to_talk(&mut self) -> Option<Keystroke> {
        self.call.as_mut()?.key_held_to_talk.take()
    }

    fn talks(&mut self, press: &KeyDownEvent, cx: &mut Context<Self>) {
        let opens = self.call.is_some() && !self.sends_voice() && !press.is_held;
        if !opens {
            return;
        }
        self.acted();
        if trouble(&self.mic_state) {
            self.retry(Device::Microphone, cx);
        }
        if let Some(call) = &mut self.call {
            call.key_held_to_talk = Some(press.keystroke.clone());
        }
        self.telling.results.say(words::muted_now(false));
        cx.notify();
    }

    fn talks_no_more(&mut self, cx: &mut Context<Self>) {
        if self.lets_go_of_key_held_to_talk().is_some() {
            self.telling.results.say(words::muted_now(true));
            cx.notify();
        }
    }

    fn key_came_up(&mut self, up: &KeyUpEvent, cx: &mut Context<Self>) {
        let is_held_to_talk = |held: &Keystroke| held.key == up.keystroke.key;
        if self.key_held_to_talk().is_some_and(is_held_to_talk) {
            self.talks_no_more(cx);
        }
    }
}

pub(crate) fn heard(element: Stateful<Div>, cx: &mut Context<Huddle>) -> Stateful<Div> {
    let may_come_up_as_another_key_or_untold =
        cx.listener(|view: &mut Huddle, _: &ModifiersChangedEvent, _, cx| view.talks_no_more(cx));
    element
        .on_own_shortcut(
            TALK,
            cx.listener(|view: &mut Huddle, press: &KeyDownEvent, _, cx| view.talks(press, cx)),
        )
        .on_key_up(
            cx.listener(|view: &mut Huddle, up: &KeyUpEvent, _, cx| view.key_came_up(up, cx)),
        )
        .on_modifiers_changed(may_come_up_as_another_key_or_untold)
}

pub(crate) fn heard_in_room(room: Stateful<Div>, cx: &mut Context<Huddle>) -> Stateful<Div> {
    let keeps_the_held_key_from_pressing_a_control =
        cx.listener(|view: &mut Huddle, press: &KeyDownEvent, window, cx| {
            let is_in_a_control = window.key_from_inside() && TALK.is_pressed(&press.keystroke, cx);
            let is_held_to_talk = view.key_held_to_talk().is_some();
            if is_in_a_control & is_held_to_talk {
                window.focus(ROOM);
            }
        });
    heard(room, cx).on_key_down(keeps_the_held_key_from_pressing_a_control)
}
