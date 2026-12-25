//! How long ago something was, each an element of its own: a block that moves one age's words draws
//! that age and the row it stands in, and nothing beside them. It reads in the ink around it.
use view::prelude::*;

/// How an age is worded: `words::ago` beside a row, `words::long_ago` in a sentence.
pub(crate) type Worded = fn(u64, u64) -> String;

pub(crate) struct Age {
    since: u64,
    now: u64,
    worded: Worded,
}

impl Age {
    fn words(&self) -> String {
        (self.worded)(self.now, self.since)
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
    worded: Worded,
    cx: &mut Context<V>,
) -> Entity<Age> {
    let Some(age) = held else {
        return cx.new(|_| Age { since, now, worded });
    };
    age.update(cx, |age, cx| age.tell(since, now, cx));
    age
}

impl Render for Age {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("ago")
            .flex_none()
            .whitespace_nowrap()
            .child(self.words())
    }
}
