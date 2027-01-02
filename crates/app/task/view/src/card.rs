//! The opened task in a link's card, whose own lines say what the task is called and how it stands:
//! what it says of itself now over its conversation at the newest, or, of a link to one message of it,
//! that message alone. It opens once, with its conversation in it.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{FrameStopped, Linked, frame_is_open};

use crate::measures::{Opened, OpenedLook};
use crate::{Head, Tasks, detail, facts, flow};

const SHORTEST_TALK: f32 = 96.;
const AS_TALL_AS_NOTHING: Pixels = px(1.);

impl Tasks {
    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let shows_the_task = self.in_a_card & self.shown().is_some() & self.open.named.is_none();
        if !shows_the_task {
            return;
        }
        let linked = match self.open.head() {
            Some(_) if self.open.talk_stands => Linked::Read,
            None if !self.open.is_being_read() => Linked::Missing,
            Some(_) | None => Linked::ToBeRead,
        };
        (self.open.card).settle(linked, |view: &mut Self| Some(&mut view.open.card), cx);
    }

    fn talk_stands(&mut self, cx: &mut Context<Self>) {
        if !self.open.talk_stands {
            self.open.talk_stands = true;
            cx.notify();
        }
    }
}

pub(crate) fn card(
    view: &Tasks,
    id: u32,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let look = OpenedLook {
        sizes: Opened::of(ladder),
        ladder: *ladder,
        theme: *theme,
    };
    let is_on_its_way = view.open.named.is_none() && view.open.card.is_on_its_way();
    let shown: Vec<AnyElement> = match (view.open.named, view.open.head()) {
        (Some(seq), _) => (flow::message(view, seq, cx).into_iter())
            .map(IntoElement::into_any_element)
            .collect(),
        (None, Some(task)) => whole(view, task, &look, cx),
        (None, None) if is_on_its_way => Vec::new(),
        (None, None) => vec![detail::gone(view, id, &look, cx)],
    };
    div()
        .id("task-card")
        .w_full()
        .flex()
        .flex_col()
        .when(is_on_its_way, |card| {
            card.relative().h(AS_TALL_AS_NOTHING).overflow_hidden()
        })
        .bg(theme.background)
        .text_color(theme.foreground)
        .children(shown)
        .into_any_element()
}

fn whole(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Vec<AnyElement> {
    let is_on_its_way = view.open.card.is_on_its_way();
    let says_something = !task.now.trim().is_empty();
    let over_the_talk = match says_something {
        true => view.open.now_h,
        false => 0.,
    };
    let now = says_something.then(|| {
        let laid = cx.listener(|view: &mut Tasks, laid: &Bounds<Pixels>, _, cx| {
            let now_h = f32::from(laid.size.height);
            if view.open.now_h != now_h {
                view.open.now_h = now_h;
                cx.notify();
            }
        });
        let now = facts::as_written(view, "task-card-words", &task.now, look);
        let now = div()
            .w_full()
            .pb(space::MD)
            .border_b_1()
            .border_color(look.theme.border)
            .text_type(look.sizes.said)
            .child(now);
        let now = sensor("task-card-now", now).on_bounds(laid);
        let now = now.when(is_on_its_way, |now| now.absolute().top_0().w_full());
        now.into_any_element()
    });
    let talk = flow::at_its_newest(view, cx).map(|talk| {
        let stopped = cx.listener(|view: &mut Tasks, _: &FrameStopped, _, cx| view.talk_stands(cx));
        let laid = cx.listener(|view: &mut Tasks, talk: &Bounds<Pixels>, _, cx| {
            if frame_is_open(talk) {
                view.talk_stands(cx);
            }
        });
        let talk = fitted(talk.on_stopped(stopped), move |size, style| {
            let left = f32::from(size.height) - over_the_talk;
            style.max_h(px(left.max(SHORTEST_TALK)))
        });
        let talk = sensor("task-card-talk", talk).w_full().flex_none();
        let has_yet_to_stand = !view.open.talk_stands;
        talk.when(has_yet_to_stand, |talk| talk.on_bounds(laid))
            .into_any_element()
    });
    now.into_iter().chain(talk).collect()
}
