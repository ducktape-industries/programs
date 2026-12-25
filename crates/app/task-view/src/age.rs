//! How long ago something was, each an element of its own: a block that moves one age's words draws
//! that age and the row it stands in, and nothing beside them.
use view::prelude::*;

use crate::ui::caption;

pub(crate) struct Age {
    since: u64,
    now: u64,
}

impl Age {
    fn words(&self) -> String {
        design::ago(self.now, self.since)
    }

    fn tell(&mut self, since: u64, now: u64, cx: &mut Context<Self>) {
        if (self.since, self.now) == (since, now) {
            return;
        }
        let said = self.words();
        (self.since, self.now) = (since, now);
        if self.words() != said {
            cx.notify();
        }
    }

    pub(crate) fn reach(&mut self, now: u64, cx: &mut Context<Self>) {
        self.tell(self.since, now, cx);
    }

    pub(crate) fn pass_unseen(&mut self, now: u64) {
        self.now = now;
    }
}

pub(crate) fn told<V: 'static>(
    held: Option<Entity<Age>>,
    since: u64,
    now: u64,
    cx: &mut Context<V>,
) -> Entity<Age> {
    let Some(age) = held else {
        return cx.new(|_| Age { since, now });
    };
    age.update(cx, |age, cx| age.tell(since, now, cx));
    age
}

impl Render for Age {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        caption(self.words(), &ladder, &theme).id("ago").flex_none()
    }
}
