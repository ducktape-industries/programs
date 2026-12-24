//! An agent's last day as a track with a hand to drag back over it, and under it the work it had
//! moved by then.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{CursorStyle, Div, KeyDownEvent, MouseButton, MouseDownEvent, Rems, relative};
use view::{resize_handle, sensor};

use super::subject::inset;
use super::work::{called, heading, line_pair};
use crate::day::{Day, Past, hour_after, hour_before};
use crate::{Agents, work};

const TRACK: f64 = 26.;
const HAND_OVER: f64 = 5.;
const HAND_WIDTH: f64 = 2.;
const AHEAD: f32 = 0.28;

/// The round end of the hand under the track, which a finger or a pointer takes hold of.
struct Knob {
    size: Rems,
    arrows: Rems,
}

impl Knob {
    fn of(ladder: &Ladder) -> Self {
        let (size, arrows) = match ladder.touch {
            true => (28., 16.),
            false => (20., 12.),
        };
        Self {
            size: design::rem(size),
            arrows: design::rem(arrows),
        }
    }
}

fn hours(work: &work::State, day: &Day, theme: &Theme) -> Div {
    let at = day.share(work.hand_on(day));
    let parts = day.parts().into_iter().map(|part| {
        let wide = part.to - part.from;
        let past = ((at - part.from) / wide).clamp(0., 1.);
        div()
            .absolute()
            .top_0()
            .h_full()
            .left(relative(part.from))
            .w(relative(wide))
            .bg(theme.agent.opacity(AHEAD))
            .child(div().h_full().w(relative(past)).bg(theme.agent))
    });
    div()
        .relative()
        .h(design::rem(TRACK))
        .overflow_hidden()
        .bg(theme.surface)
        .children(parts)
}

fn hand(
    work: &work::State,
    day: &Day,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let Knob { size, arrows } = Knob::of(ladder);
    let wide = match ladder.touch {
        true => ladder.hit,
        false => size,
    };
    let line = div()
        .flex_none()
        .w(design::rem(HAND_WIDTH))
        .h(design::rem(HAND_OVER + TRACK) + space::XS)
        .bg(theme.foreground);
    let knob = div()
        .flex_none()
        .size(size)
        .rounded_full()
        .bg(theme.foreground)
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon("chevrons-left-right", arrows).text_color(theme.background));
    let grip = div()
        .w(wide)
        .flex()
        .flex_col()
        .items_center()
        .child(line)
        .child(knob);
    let dragged =
        cx.listener(|view: &mut Agents, by: &(Pixels, Pixels), _, cx| view.hand_dragged(by.0, cx));
    let let_go = cx.listener(|view: &mut Agents, _: &(), _, cx| view.hand_let_go(cx));
    let stepped = cx.listener(|view: &mut Agents, event: &KeyDownEvent, _, cx| {
        match event.keystroke.key.as_str() {
            "left" | "down" => view.hand_stepped(hour_before, cx),
            "right" | "up" => view.hand_stepped(hour_after, cx),
            _ => {}
        }
    });
    let (first, last) = (day.begins() as f64, day.now as f64);
    let at = work.hand_on(day);
    let grip = resize_handle("day-hand", grip)
        .on_drag(dragged)
        .on_release(let_go)
        .cursor(CursorStyle::ResizeLeftRight)
        .role(Role::Splitter)
        .aria_label(format!("The day up to {}", design::clock(at)))
        .aria_orientation(design::Orientation::Horizontal)
        .aria_numeric_value(at as f64)
        .aria_min_numeric_value(first)
        .aria_max_numeric_value(last)
        .focusable()
        .tab_stop(true)
        .on_key_down(stepped);
    div()
        .absolute()
        .top(design::rem(-HAND_OVER))
        .left(relative(day.share(at)))
        .ml(-wide / 2.)
        .child(grip)
}

pub(super) fn track(
    work: &work::State,
    day: &Day,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let held = work.held_at().map(|at| {
        let by = format!("By {}", design::clock(at));
        div().text_color(theme.foreground).child(by)
    });
    let ends = div()
        .flex()
        .justify_between()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(design::clock(day.begins()))
        .children(held)
        .child("Now");
    let pressed = cx.listener(|view: &mut Agents, event: &MouseDownEvent, _, cx| {
        view.hand_put(event.position.x, cx)
    });
    let panned =
        cx.listener(|view: &mut Agents, event: &ScrollEvent, _, cx| view.finger_panned(event, cx));
    let placed =
        cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, _, cx| view.track_at(*bounds, cx));
    let hours = sensor("day-track-sensor", hours(work, day, theme)).w_full();
    let knob = Knob::of(ladder).size;
    let at_now = work.held_at().is_none();
    let says = at_now.then_some("Drag back to see its work at an earlier time");
    let beside_the_knob = div()
        .mt(space::XS)
        .h(knob)
        .pr(knob / 2. + space::SM)
        .flex()
        .items_center()
        .justify_end()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .children(says.map(|says| div().min_w_0().truncate().child(says)));
    let track = div()
        .id("day-track")
        .role(Role::Group)
        .aria_label("The hours it worked")
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, pressed)
        .relative()
        .child(hours.on_bounds(placed))
        .child(beside_the_knob)
        .child(hand(work, day, cx, theme, ladder));
    let track = div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .py(space::SM)
        .child(ends)
        .child(track);
    let track = match ladder.touch {
        true => inset(track, ladder),
        false => track.px(knob / 2.),
    };
    let track = track
        .id("day-pan")
        .when(ladder.touch, |day| day.on_scroll_wheel(panned));
    div()
        .id("day")
        .flex()
        .flex_col()
        .child(heading("day", "Last 24 hours", theme, ladder))
        .child(track)
        .into_any_element()
}

fn row(
    view: &Agents,
    past: &Past,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let Past { about, lead, moved } = past;
    let name = view.called().name(lead.agent);
    let face = design::face(view.faces().of(lead.agent), ladder.avatar, theme);
    let (title, of_it) = called(view, about, lead);
    let below = div()
        .truncate()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(of_it.unwrap_or(name));
    let key = about.key();
    let id = SharedString::from(format!("past-{key}"));
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.open_work(Some(key.clone()), cx)
    });
    line_pair(id, face, title, design::clock(*moved), below, theme, ladder).on_click(open)
}

pub(super) fn past(
    view: &Agents,
    past: &[Past],
    more: bool,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let came = view
        .work()
        .came
        .turns(past.iter().map(|past| past.about.key()), cx);
    let rows: Vec<_> = past
        .iter()
        .map(|past| {
            let key = past.about.key();
            let motion = design::appears_in_turn(came.get(&key).copied(), design::slides());
            div()
                .id(SharedString::from(format!("past-{key}-row")))
                .motion(motion)
                .child(row(view, past, cx, theme, ladder))
        })
        .collect();
    let none = rows.is_empty().then(|| {
        inset(div(), ladder)
            .py(space::SM)
            .text_color(theme.muted)
            .child("Nothing yet by then")
    });
    let more = more.then(|| {
        let press = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.past_more(cx));
        let button = design::button("past-more", "Show more", ladder, theme, press);
        inset(div(), ladder)
            .pt(space::XS)
            .flex()
            .child(button.kind(design::Kind::Quiet))
    });
    let as_tall_as_its_pane = cx.measure(|pane| pane.height);
    div()
        .id("past")
        .min_h(as_tall_as_its_pane)
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.border)
        .children(rows)
        .children(none)
        .children(more)
        .into_any_element()
}
