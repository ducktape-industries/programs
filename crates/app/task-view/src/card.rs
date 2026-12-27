//! The opened task in a link's card, whose own lines say what the task is called and how it stands:
//! what it says of itself now over its conversation at the newest, or, of a link to one message of it,
//! that message alone. A press on the card opens the task itself, so nothing here leads back or is
//! written in.
use view::design::{Ladder, space};
use view::prelude::*;

use crate::measures::{Opened, OpenedLook};
use crate::ui::reading_line;
use crate::{Head, Tasks, detail, facts, flow};

const SHORTEST_TALK: f32 = 96.;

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
    let shown: Vec<AnyElement> = match (view.open.named, view.open.head()) {
        (Some(seq), _) => (flow::message(view, seq, cx).into_iter())
            .map(IntoElement::into_any_element)
            .collect(),
        (None, Some(task)) => whole(view, task, &look, cx),
        (None, None) if view.open.is_being_read() => {
            vec![reading_line("task-reading", theme).into_any_element()]
        }
        (None, None) => vec![detail::gone(view, id, &look, cx)],
    };
    div()
        .id("task-card")
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .children(shown)
        .into_any_element()
}

fn whole(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Vec<AnyElement> {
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
        now.into_any_element()
    });
    let talk = flow::at_its_newest(view, cx).map(|talk| {
        let talk = fitted(talk, move |size, style| {
            let left = f32::from(size.height) - over_the_talk;
            style.max_h(px(left.max(SHORTEST_TALK)))
        });
        talk.into_any_element()
    });
    now.into_iter().chain(talk).collect()
}
