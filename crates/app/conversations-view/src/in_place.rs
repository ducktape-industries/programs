//! What a reader opens in a list that rests at its end. Pressed in the upper half of its pane it
//! opens down from where it stands, so its own title never leaves by the top; in the lower half,
//! where it might open out of sight, the list keeps its end and what is above makes room.
//! So does the field a message is edited in, which takes its height from the list over it: over one
//! that let go of its end it stands at its full height at once, since a list still at its end as the
//! field begins to open would go on to that end with it.
//! An app that keeps AX-140 (app docs/ax.md) does it by itself for every control that says
//! `aria_expanded`, in either half: what stands here for those is for the apps before, and goes with
//! the last of them. It stays for what says none: the line under a story's cards, which goes as it is
//! pressed, and that field.
use view::prelude::*;

use crate::{Conversation, Pane, Spot};

pub(crate) fn toggles(
    toggle: impl Fn(&mut Conversation, &mut Context<Conversation>) -> bool + 'static,
    cx: &mut Context<Conversation>,
) -> impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static {
    cx.listener(move |chat, click: &ClickEvent, window, cx| {
        let opens = toggle(chat, cx);
        let from = chat.layout.pressed_by(click);
        chat.stands_as_it_opens(opens, from, window);
    })
}

impl Conversation {
    pub(crate) fn stands_as_it_opens(&self, opens: bool, from: Spot, window: &Window) {
        let Spot::Window((_, pressed)) = from else {
            return;
        };
        if !opens {
            return;
        }
        let whole = 0.0..f32::from(window.viewport_size().height);
        let scrolls = |pane: &Pane| !self.laid_out_whole(*pane);
        for pane in self.panes().into_iter().filter(scrolls) {
            let drawn = self.drawn(pane);
            let drawn = drawn.borrow();
            let of_it = self.box_of(pane).unwrap_or(&whole);
            let upper_half = of_it.start..(of_it.start + of_it.end) / 2.;
            let list = drawn.list.as_ref();
            if let Some((_, list)) = list.filter(|_| upper_half.contains(&pressed)) {
                list.pause_following_tail();
            }
        }
    }
}
