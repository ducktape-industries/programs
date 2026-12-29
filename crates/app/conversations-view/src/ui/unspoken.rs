//! A room nobody has spoken in: the scene its pane shows until someone, or an agent at work, does,
//! and the line a link's card says it in, which would else hold nothing and be on its way for good.
use view::design::Ladder;
use view::prelude::*;

use crate::{Conversation, Pane, words};

impl Conversation {
    fn unspoken(&self, pane: Pane) -> bool {
        let Some(room) = self.room.as_ref().filter(|_| pane == Pane::Timeline) else {
            return false;
        };
        let messages = self.messages(pane);
        (self.has_a_pane() || self.inline)
            && room.filter.is_none()
            && room.messages.ready().is_some()
            && !self.opens_first(pane)
            && !room.has_older
            && messages.is_empty()
            && self.hosted_among(pane, &messages).is_empty()
            && !self.has_yet_to_show_a_row(pane)
            && self.intro.is_none()
            && self.answering(pane).is_empty()
            && !crate::working::ends(self, pane)
    }
}

pub(super) fn scene(
    chat: &Conversation,
    pane: Pane,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.unspoken(pane) || chat.floats {
        return None;
    }
    if chat.inline {
        let line = design::quiet(words::NO_MESSAGES, theme).id("chat-card-unspoken");
        return Some(line.px(chat.sides()).into_any_element());
    }
    let detail = match chat.may_write() {
        true => words::SAY_THE_FIRST_THING,
        false => words::NOTHING_SAID,
    };
    let scene = design::empty_scene(
        "chat-unspoken",
        scene_view::by_a_fire(),
        words::NO_MESSAGES,
        detail,
        ladder,
        theme,
    );
    let scene = scene.h_auto().min_h_full().flex_none();
    let pane = div().id("unspoken").flex_1().min_h_0();
    let pane = pane.flex().flex_col().overflow_y_scroll();
    Some(pane.child(scene).into_any_element())
}
