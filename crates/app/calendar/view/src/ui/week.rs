//! Days beside each other with their hours: what lasts whole days lies over them, and what has a
//! clock stands in them, to be pressed, taken elsewhere or drawn out by hand.
use view::design::{self, SidePane, placeholder, space};
use view::prelude::*;
use view::wire::gpui::point;
use view::{Bounds, CursorStyle, Pixels, Rems, ScrollHandle, relative};

use super::{Look, block, here};
use crate::days::{At, Day, FULL, HOUR, Minute, date, is_weekend};
use crate::drawn::Drawn;
use crate::held::{Of, Thing};
use crate::laid::{InHours, in_day, in_hours, opens_at, over_days};
use crate::moves::{Drag, Went, dragged};
use crate::offers::On;
use crate::{Calendar, words};

/// How high an hour is drawn.
const HOUR_H: f64 = 56.;
const CLOCKS_W: f64 = 56.;
const HEAD_H: f64 = 36.;
const OVER_H: f64 = 24.;
/// Space for the day heading and for one name wherever meetings overlap.
const LANE_W: f64 = 88.;
/// The same beside an event that is open: the whole week stays in sight, and the event says the rest.
const LANE_BESIDE_W: f64 = 56.;

/// The empty hours, by which they are given the keys.
const EMPTY: &str = "calendar-empty-hours";

fn shares(placed: &[InHours], first: Day, last: Day) -> Vec<f32> {
    let mut shares = vec![1_f32; (last - first + 1) as usize];
    for one in placed {
        let share = &mut shares[(one.day - first) as usize];
        *share = share.max(one.lanes as f32);
    }
    shares
}

/// Where some days stand among the shares of all: how far in they begin and how wide they are.
fn place(shares: &[f32], first: usize, last: usize) -> (f32, f32) {
    let all: f32 = shares.iter().sum();
    let before: f32 = shares[..first].iter().sum();
    let wide: f32 = shares[first..=last].iter().sum();
    (before / all, wide / all)
}

fn height(minutes: Minute) -> Rems {
    design::rem(f64::from(minutes) / f64::from(HOUR) * HOUR_H)
}

/// The upper edge of an hour's name, whose middle stands on the hour. The hours are scrolled to it
/// too, so that the first name in sight is read whole.
fn top_of_name(hour: Minute) -> Rems {
    height(hour) - design::text::SECONDARY.line_h() / 2.
}

/// The last place asked for, and where the layout put it. A redraw alone must not undo a scroll
/// by hand. An hour or a day asked for before the days arrive is brought into sight as they draw.
#[derive(Default)]
pub(crate) struct Sight {
    request: Request,
    to: Option<(At, Option<Of>)>,
    drawn: Option<(Pixels, Option<Minute>)>,
    across: ScrollHandle,
    down: ScrollHandle,
}

#[derive(Default)]
enum Request {
    #[default]
    Still,
    Bring,
    Pressed,
}

impl Sight {
    pub(crate) fn bring(&mut self, at: At, of: Option<Of>) {
        self.to = Some((at, of));
        self.request = Request::Bring;
    }

    pub(crate) fn pressed(&mut self, day: Day, of: Option<Of>) {
        self.to = Some((At::whole(day), of));
        self.request = Request::Pressed;
    }

    /// Other days stand there now, at the hours that are in sight.
    pub(crate) fn turned(&mut self) {
        self.to = None;
        self.request = Request::Still;
    }

    /// Whether the hours are on the screen.
    pub(super) fn stands(&self) -> bool {
        self.drawn.is_some()
    }

    pub(super) fn redraw(&mut self) {
        self.drawn = None;
    }
}

/// Show the whole day, or the lane itself if even the day is wider than what is left of the window.
fn reveal(
    view: &mut Calendar,
    placed: &[InHours],
    (width, bar): (Pixels, Pixels),
    side: Option<SidePane>,
    cx: &Context<Calendar>,
) {
    let (first, last) = view.window();
    let target = view
        .held
        .sight
        .to
        .as_ref()
        .filter(|(at, _)| (first..=last).contains(&at.day));
    let day = target.map_or_else(|| view.day(), |(at, _)| at.day);
    let index = (day - first) as usize;
    let (before, share) = place(&view.hour_grid.shares, index, index);
    let left_of = move |all: Pixels| match side {
        Some(side) => all - px(side.width(all)),
        None => all,
    };
    let room = cx.measure(move |size| left_of(size.width).min(width)) - bar;
    let clocks = design::rem(CLOCKS_W).to_pixels(cx.rem_size());
    let days = width - clocks - bar;
    let mut left = clocks + days * before;
    let mut wide = days * share;
    let of = target.and_then(|(_, of)| of.as_ref());
    let lane = of.and_then(|of| {
        placed
            .iter()
            .find(|one| one.day == day && Of::item(&view.held.items()[one.at]) == *of)
    });
    if let Some(one) = lane.filter(|_| wide > room) {
        wide *= 1. / one.lanes as f32;
        left += wide * one.lane;
    }
    let x = (left + wide - room).max(px(0.)).min(left);
    let minute = match target {
        Some((_, Some(_))) => lane.map(|one| one.from),
        Some((at, None)) => at.minute,
        None => None,
    };
    let drawn = (x, minute);
    let opening = opens_at(view.held.items(), placed);
    let sight = &mut view.held.sight;
    let was = sight.drawn.replace(drawn);
    let request = std::mem::take(&mut sight.request);
    // what was pressed is in sight already, but where the event beside the days took its place
    let is_covered = side.is_some() & was.is_some_and(|(stood, _)| stood != x);
    match request {
        Request::Pressed if was.is_some() & !is_covered => return,
        Request::Still if was == Some(drawn) => return,
        _ => {}
    }
    sight.across = ScrollHandle::new();
    sight.across.set_offset(point(-x, px(0.)));
    let keeps_hour = match request {
        Request::Pressed => was.is_some(),
        Request::Still => was.and_then(|(_, at)| at) == minute,
        Request::Bring => false,
    };
    // hours that were not on the screen stand at midnight until they are told otherwise
    let top = match minute {
        Some(_) if keeps_hour => None,
        Some(minute) => Some((minute - 3 * HOUR).max(0)),
        None => was.is_none().then_some(opening),
    };
    if let Some(minute) = top {
        let y = top_of_name(minute).to_pixels(cx.rem_size()).max(px(0.));
        sight.down = ScrollHandle::new();
        sight.down.set_offset(point(px(0.), -y));
    }
}

pub(super) fn hours(
    view: &mut Calendar,
    look: Look,
    cx: &Context<Calendar>,
) -> (AnyElement, Option<SidePane>) {
    let (first, last) = view.window();
    let placed = in_hours(view.held.items(), first, last);
    view.hour_grid.shares = shares(&placed, first, last);
    let lanes = f64::from(view.hour_grid.shares.iter().sum::<f32>());
    let bar = design::bar_room(look.ladder.touch);
    let side = super::dock(view, cx);
    let lane = match side {
        Some(_) => LANE_BESIDE_W,
        None => LANE_W,
    };
    let width = design::rem(CLOCKS_W + lanes * lane).to_pixels(cx.rem_size()) + bar;
    reveal(view, &placed, (width, bar), side, cx);
    let shares = &view.hour_grid.shares;
    let days = div()
        .relative()
        .size_full()
        .min_w(width)
        .flex()
        .flex_col()
        .child(heads(view, shares, first, look, cx))
        .children(over(view, shares, (first, last), look, cx))
        .child(in_the_hours(view, &placed, (first, last), look, cx))
        .children(view.is_coming().then(|| coming(shares, look)));
    let grid = div()
        .id("calendar-week")
        .size_full()
        .overflow_x_scroll()
        .track_scroll(&view.held.sight.across)
        .pb(bar)
        .child(days);
    (grid.into_any_element(), side)
}

/// Where the things of the days will stand, so that days nobody has read yet don't look free.
fn coming(shares: &[f32], look: Look) -> impl IntoElement + use<> {
    let bars = shares.iter().enumerate().map(|(at, _)| {
        let (_, wide) = place(shares, at, at);
        let bar = placeholder::bar(look.theme.surface_raised);
        let bar = bar.w(relative(0.7)).h(design::rem(HOUR_H / 2.));
        div().w(relative(wide)).flex().justify_center().child(bar)
    });
    let bars: Vec<_> = bars.collect();
    let bars = div().w_full().flex().children(bars);
    placeholder::region("calendar-coming", say!(reading_the_days), bars)
        .absolute()
        .top(design::rem(HEAD_H + HOUR_H))
        .left(design::rem(CLOCKS_W))
        .right(design::bar_room(look.ladder.touch))
}

fn heads(
    view: &Calendar,
    shares: &[f32],
    first: Day,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let heads = shares.iter().enumerate().map(|(at, _)| {
        let day = first + at as Day;
        let is_today = day == view.today;
        let number = div()
            .min_w(design::rem(24.))
            .h(design::rem(24.))
            .px(space::XXS)
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .font_weight(theme.strong)
            .when(is_today, |number| {
                number
                    .bg(theme.primary)
                    .text_color(theme.primary_foreground)
            })
            .child(date(day).day.to_string());
        let opens =
            cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| view.shows_day(day, cx));
        let on = On::Day(day);
        let id = SharedString::from(format!("calendar-day-{day}"));
        let (_, wide) = place(shares, at, at);
        let hover = theme.hover;
        let head = div()
            .id(id.clone())
            .role(Role::Button)
            .aria_label(words::long_day(day, view.today))
            .focusable()
            .on_click(opens)
            .w(relative(wide))
            .h_full()
            .flex()
            .items_center()
            .gap(space::XS)
            .px(space::SM)
            .border_l_1()
            .border_color(theme.border)
            .hover(move |style| style.bg(hover))
            .when(here::is_of(view, &on), |head| head.bg(hover))
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(words::weekday_short(day)),
            )
            .child(number);
        let head = here::offers(head, view, (on, id), look, cx);
        design::focus_shown(head, theme, |style| style)
    });
    let heads: Vec<_> = heads.collect();
    let clock = view.zone().map(|zone| {
        let asks =
            cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.asks_the_clock(cx));
        let name = say!(clock_of, place = words::place(zone));
        let glyph = design::icon("clock", ladder.icon_row);
        design::icon_button("calendar-clock", glyph, name, ladder, theme, asks)
    });
    super::columns(look)
        .h(design::rem(HEAD_H))
        .border_t_1()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_none()
                .w(design::rem(CLOCKS_W))
                .flex()
                .items_center()
                .justify_center()
                .children(clock),
        )
        .child(div().flex_1().min_w_0().flex().children(heads))
}

/// What lasts whole days, and what is due.
fn over(
    view: &Calendar,
    shares: &[f32],
    (first, last): (Day, Day),
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let theme = look.theme;
    let items = view.held.items();
    let placed = over_days(items, first, last);
    let rows = placed.iter().map(|one| one.row + 1).max()?;
    let lines = shares.iter().enumerate().map(|(at, _)| {
        let day = first + at as Day;
        let (_, wide) = place(shares, at, at);
        let on = On::Day(day);
        let line = div()
            .id(SharedString::from(format!("calendar-day-{day}-over")))
            .role(Role::Group)
            .aria_label(words::long_day(day, view.today))
            .w(relative(wide))
            .h_full()
            .border_l_1()
            .border_color(theme.border)
            .when(is_weekend(day), |line| line.bg(theme.surface))
            .when(here::is_of(view, &on), |line| line.bg(theme.hover));
        let from = SharedString::from(format!("calendar-day-{day}"));
        here::pressed(line, (on, from), look, cx)
    });
    let lines: Vec<_> = lines.collect();
    let chips = placed.iter().filter_map(|one| {
        let drawn = view.drawn(items.get(one.at)?)?;
        let (from, to) = ((one.first - first) as usize, (one.last - first) as usize);
        let (left, wide) = place(shares, from, to);
        let id = format!("{}-over", drawn.of.id());
        let chip = chip(view, &drawn, look);
        let chip = held(view, (id, one.first), &drawn, chip, None, look, cx);
        Some(
            div()
                .absolute()
                .left(relative(left))
                .w(relative(wide))
                .top(design::rem(one.row as f64 * OVER_H + 2.))
                .h(design::rem(OVER_H))
                .px(space::XXS)
                .pb(space::XXS)
                // the day under it is pressed where nothing lies over it
                .block_mouse_except_scroll()
                .child(chip),
        )
    });
    let chips: Vec<_> = chips.collect();
    let goes_to = view.drag.as_ref().and_then(|drag| {
        let item = view.held.find(&drag.of)?;
        let drawn = view.drawn(item)?;
        let one = placed.iter().find(|one| items.get(one.at) == Some(item))?;
        let to = dragged(
            drag,
            (drawn.starts, drawn.ends),
            &view.hour_grid,
            (view.span(), first),
            1.,
        );
        let (from, until) = (to.0.day.max(first), to.1.day.min(last));
        if (to.0 == drawn.starts) | (from > until) {
            return None;
        }
        let (left, wide) = place(shares, (from - first) as usize, (until - first) as usize);
        let ghost = div()
            .absolute()
            .left(relative(left))
            .w(relative(wide))
            .top(design::rem(one.row as f64 * OVER_H + 2.))
            .h(design::rem(OVER_H))
            .px(space::XXS)
            .pb(space::XXS)
            .child(chip(view, &drawn, look));
        Some(ghost)
    });
    let days = div()
        .flex()
        .h(design::rem(rows as f64 * OVER_H + 4.))
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_none().w(design::rem(CLOCKS_W)))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .flex()
                .children(lines)
                .children(chips)
                .children(goes_to),
        );
    // Even a day with a long list of deadlines leaves the hours in reach.
    Some(
        div()
            .id("calendar-whole-days")
            .role(Role::Group)
            .aria_label(words::days(first, last))
            .flex_none()
            .max_h(relative(0.5))
            .overflow_y_scroll()
            .child(days)
            .into_any_element(),
    )
}

/// A line over the days: what is due has an edge all round, so that it stands out from what lasts.
pub(super) fn chip(view: &Calendar, drawn: &Drawn, look: Look) -> view::Div {
    let Look { ladder, theme, .. } = look;
    let colours = block::colours(drawn, theme);
    let is_open = block::stands_out(view, &drawn.of);
    let edge = match (is_open, drawn.is_due) {
        (true, _) => theme.foreground,
        (false, true) if !drawn.is_over => colours.edge,
        _ => theme.border,
    };
    div()
        .size_full()
        .flex()
        .items_center()
        .px(space::XS)
        .bg(theme.background)
        .border_1()
        .border_color(edge)
        .text_type(ladder.secondary)
        .when(drawn.is_due, |chip| chip.font_weight(theme.strong))
        .child(block::line(view, drawn, colours.name, look))
}

fn in_the_hours(
    view: &Calendar,
    placed: &[InHours],
    (first, last): (Day, Day),
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    let theme = look.theme;
    let clocks = (1..24).map(|hour| {
        div()
            .absolute()
            .top(top_of_name(hour * HOUR))
            .right(space::XS)
            .text_type(design::text::SECONDARY)
            .figures()
            .text_color(theme.muted)
            .child(words::clock(hour * HOUR))
    });
    let items = view.held.items();
    let shares = &view.hour_grid.shares;
    let days = shares.iter().enumerate().map(|(at, _)| {
        let day = first + at as Day;
        let (_, wide) = place(shares, at, at);
        let blocks = placed
            .iter()
            .filter(|one| one.day == day)
            .filter_map(|one| {
                let drawn = view.drawn(items.get(one.at)?)?;
                Some(in_its_hours(view, one, &drawn, look, cx))
            });
        let now = (day == view.today).then(|| now_line(view.minute, theme));
        div()
            .relative()
            .w(relative(wide))
            .h_full()
            .children(blocks)
            .children(now)
    });
    let days: Vec<_> = days.collect();
    let under = empty_hours(view, shares, first, look, cx);
    let ghost = ghost(view, shares, (first, last), look);
    let measures = cx.listener(|view: &mut Calendar, bounds: &Bounds<Pixels>, _, _| {
        view.hour_grid.size = bounds.size;
        view.sweep.lies(*bounds);
    });
    let grid = div()
        .relative()
        .w_full()
        .h_full()
        .flex()
        .child(under)
        .children(days)
        .children(ghost)
        .children(swept(view, shares, first, look));
    let grid = under_a_sweep(grid, view, cx);
    let grid = view::sensor("calendar-ground", grid)
        .on_bounds(measures)
        .flex_1()
        .min_w_0()
        .h_full();
    div()
        .id("calendar-hours")
        .role(Role::Group)
        .aria_label(say!(hours))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&view.held.sight.down)
        .child(
            div()
                .flex()
                .h(design::rem(24. * HOUR_H))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .w(design::rem(CLOCKS_W))
                        .h_full()
                        .children(clocks),
                )
                .child(grid),
        )
}

/// The hours under what stands in them. Whoever may make an event has one begin at the hour they
/// press; the arrows walk the hours, as one stop of Tab.
fn empty_hours(
    view: &Calendar,
    shares: &[f32],
    first: Day,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let columns = shares.len();
    let hour_of = move |index: usize| {
        let (hour, column) = (index / columns, index % columns);
        At::of(first + column as Day, hour as Minute * HOUR)
    };
    let index_of = |at: At| (0..24 * columns).position(|index| hour_of(index) == at);
    let walked = view.held.hour;
    let stands = walked.and_then(index_of);
    let stands = stands.or_else(|| index_of(view.next_hour())).unwrap_or(0);
    let walks = cx.processor(move |view: &mut Calendar, to: usize, _, cx| {
        let at = hour_of(to);
        view.held.hour = Some(at);
        view.held.sight.bring(at, None);
        cx.notify();
    });
    let makes = cx.listener(move |view: &mut Calendar, press: &design::Press, _, cx| {
        view.presses_an_hour(hour_of(press.index), cx);
    });
    let grid = design::composite(EMPTY, Role::Grid, say!(empty_hours))
        .grid(columns)
        .active(stands, 24 * columns)
        .on_move(walks)
        .on_press(makes);
    let items = view.may_write().then(|| grid.items());
    let days = shares.iter().enumerate().map(|(column, _)| {
        let (_, wide) = place(shares, column, column);
        let cells = (0..24).map(|hour| {
            let index = hour * columns + column;
            let is_walked_to = walked == Some(hour_of(index));
            empty_hour(
                view,
                hour_of(index),
                (items.as_ref(), index),
                is_walked_to,
                look,
                cx,
            )
        });
        div()
            .w(relative(wide))
            .h_full()
            .border_l_1()
            .border_color(look.theme.border)
            .when(is_weekend(first + column as Day), |day| {
                day.bg(look.theme.surface)
            })
            .children(cells)
    });
    let days = div().absolute().inset_0().flex().children(days);
    match items.is_some() {
        true => design::focus_shown(grid.build(), look.theme, |style| style)
            .absolute()
            .inset_0()
            .child(days)
            .into_any_element(),
        false => days.into_any_element(),
    }
}

fn empty_hour(
    view: &Calendar,
    at: At,
    (items, index): (Option<&design::Items>, usize),
    is_walked_to: bool,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let theme = look.theme;
    let on = On::Hour(at);
    let hour = div()
        .id(SharedString::from(format!(
            "calendar-at-{}-{}",
            at.day,
            at.minute.unwrap_or_default()
        )))
        .h(design::rem(HOUR_H))
        .w_full()
        .border_b_1()
        .border_color(theme.border);
    let Some(items) = items else {
        return hour.into_any_element();
    };
    let hover = theme.hover;
    let hour = hour
        .aria_label(say!(new_event_at, when = words::at(at, view.today)))
        .hover(move |style| style.bg(hover))
        .when(is_walked_to | here::is_of(view, &on), |hour| hour.bg(hover));
    let begins = cx.listener(move |view: &mut Calendar, press: &MouseDownEvent, _, cx| {
        view.begins_a_sweep(at.day, press, cx);
    });
    // a press that is the hour's own marks none of the words the pointer goes over
    let hour = hour.when(!look.ladder.touch, |hour| {
        hour.consumes_click()
            .on_mouse_down(MouseButton::Left, begins)
    });
    let hour = here::pressed(hour, (on, EMPTY.into()), look, cx);
    items.item(index, hour, Role::Button).into_any_element()
}

fn now_line(minute: Minute, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .absolute()
        .left(design::rem(-4.))
        .right_0()
        .top(design::rem(
            f64::from(minute) / f64::from(HOUR) * HOUR_H - 4.,
        ))
        .h(design::rem(8.))
        .flex()
        .items_center()
        .child(
            div()
                .flex_none()
                .size(design::rem(8.))
                .rounded_full()
                .bg(theme.danger),
        )
        .child(div().flex_1().h(design::rem(1.5)).bg(theme.danger))
}

fn in_its_hours(
    view: &Calendar,
    one: &InHours,
    drawn: &Drawn,
    look: Look,
    cx: &Context<Calendar>,
) -> impl IntoElement + use<> {
    // what goes over midnight stands in two days, and is two things to press
    let id = block::id_on(drawn, one.day);
    let long = one.to - one.from;
    let content = content(view, drawn, one.day, long, one.lanes > 1, look);
    let content = held(view, (id, one.day), drawn, content, Some(one), look, cx);
    let wide = 1. / one.lanes as f32;
    div()
        .absolute()
        .top(height(one.from))
        .h(height(long))
        .left(relative(one.lane as f32 * wide))
        .w(relative(wide))
        .pl(space::HAIR)
        .pr(space::XS)
        .pb(space::HAIR)
        // the hour under it is pressed where nothing lies over it
        .block_mouse_except_scroll()
        .child(content)
}

/// Has the hours follow a pointer that went down on an empty one. Once it is no press any more, a layer
/// over all of them keeps it from whatever else lies there.
fn under_a_sweep(grid: view::Div, view: &Calendar, cx: &Context<Calendar>) -> view::Div {
    if !view.sweep.is_held() {
        return grid;
    }
    let follows = || {
        cx.listener(|view: &mut Calendar, moved: &MouseMoveEvent, _, cx| view.sweeps_on(moved, cx))
    };
    let ends =
        || cx.listener(|view: &mut Calendar, up: &MouseUpEvent, _, cx| view.ends_the_sweep(up, cx));
    if view.sweep.time().is_none() {
        return grid
            .on_mouse_move(follows())
            .on_mouse_up(MouseButton::Left, ends());
    }
    let layer = div()
        .id("calendar-sweep")
        .absolute()
        .inset_0()
        .block_mouse_except_scroll()
        .on_mouse_move(follows())
        .on_mouse_up(MouseButton::Left, ends())
        .on_mouse_up_out(MouseButton::Left, ends());
    grid.child(layer)
}

/// The time that is swept over, as the event it will be.
fn swept(
    view: &Calendar,
    shares: &[f32],
    first: Day,
    look: Look,
) -> Option<impl IntoElement + use<>> {
    let (from, to) = view.sweep.time()?;
    let column = usize::try_from(from.day - first).ok()?;
    let (left, wide) = shares.get(column).map(|_| place(shares, column, column))?;
    let (starts, long) = (from.minute?, (to.count() - from.count()) as Minute);
    let words = words::clocks(starts, starts + long);
    let theme = look.theme;
    let event = div()
        .id("calendar-swept")
        .size_full()
        .overflow_hidden()
        .px(space::SM)
        .bg(theme.surface_raised)
        .border_1()
        .border_l_2()
        .border_color(theme.foreground)
        .text_type(look.ladder.secondary)
        .child(words);
    Some(
        div()
            .absolute()
            .top(height(starts))
            .h(height(long))
            .left(relative(left))
            .w(relative(wide))
            .pl(space::HAIR)
            .pr(space::XS)
            .child(event),
    )
}

/// Where what is held would come to rest.
fn ghost(
    view: &Calendar,
    shares: &[f32],
    (first, last): (Day, Day),
    look: Look,
) -> Option<impl IntoElement + use<>> {
    let drag = view.drag.as_ref()?;
    let drawn = view.drawn(view.held.find(&drag.of)?)?;
    let hour = f32::from(view.hour_grid.size.height) / 24.;
    let was = (drawn.starts, drawn.ends);
    let to = dragged(drag, was, &view.hour_grid, (view.span(), first), hour);
    to.0.minute.filter(|_| to != was)?;
    if !(first..=last).contains(&to.0.day) {
        return None;
    }
    let (from, end) = in_day(to.0.day, to.0, to.1);
    let long = end - from;
    let column = (to.0.day - first) as usize;
    let (left, wide) = place(shares, column, column);
    let shown = Drawn {
        starts: to.0,
        ends: to.1,
        line: None,
        ..drawn
    };
    Some(
        div()
            .absolute()
            .top(height(from))
            .h(height(long))
            .left(relative(left))
            .w(relative(wide))
            .pl(space::HAIR)
            .pr(space::XS)
            .pb(space::HAIR)
            .child(content(view, &shown, to.0.day, long, false, look)),
    )
}

fn content(
    view: &Calendar,
    drawn: &Drawn,
    day: Day,
    long: Minute,
    shared: bool,
    look: Look,
) -> view::Div {
    let Look { ladder, theme, .. } = look;
    let colours = block::colours(drawn, theme);
    let is_open = block::stands_out(view, &drawn.of);
    let edge = if is_open { space::HAIR.0 } else { 0. };
    let room = height(long).0 - space::HAIR.0 - edge - 2. * space::HAIR.0;
    let line = ladder.secondary.line_h().0;
    let clocks = drawn.starts.minute.zip(drawn.ends.minute);
    let clocks = clocks.filter(|(from, to)| from != to);
    let continued = day > drawn.starts.day;
    let clocks = clocks.map(|(from, to)| match continued {
        true => say!(until_clock, clock = words::clock(to)),
        false => words::clocks(from, to),
    });
    // when it is says more of a meeting than what comes after it, and of an agent's work what came
    // of it
    let second = match (drawn.who.is_empty() & !continued) | drawn.is_off {
        true => drawn.line.clone().or(clocks),
        false => clocks.or(drawn.line.clone()),
    };
    let second = second.filter(|_| (room >= 2. * line) & (!shared | continued));
    let lines = if second.is_some() { 2. } else { 1. };
    let second = second.map(|second| {
        div()
            .truncate()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(second)
    });
    let faces = ladder.avatar_inline.side.0.max(line) + space::XS.0;
    let under = (!shared && room >= lines * line + faces)
        .then(|| block::faces(view, &drawn.who, drawn.who.len(), block::FACES, look))
        .flatten()
        .map(|faces| {
            // one that has no room is left out whole
            faces
                .absolute()
                .left(space::XS)
                .right(space::XS)
                .bottom(space::XS)
                .h(ladder.avatar_inline.side)
                .overflow_hidden()
                .flex_wrap()
                .justify_end()
        });
    let name = if shared {
        div()
            .w_full()
            .min_w_0()
            .text_color(colours.name)
            .line_clamp(
                ((room / line) as usize)
                    .saturating_sub(usize::from(second.is_some()))
                    .max(1),
            )
            .when(drawn.is_off, Styled::line_through)
            .child(drawn.title.clone())
    } else {
        block::line(view, drawn, colours.name, look)
    };
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .pl(if shared { space::XXS } else { space::SM })
        .pr(if shared { space::HAIR } else { space::XS })
        .py(space::HAIR)
        .bg(colours.ground)
        .border_l_2()
        .border_color(colours.edge)
        .text_type(ladder.secondary)
        .when(is_open, |block| {
            block.border_1().border_l_2().border_color(theme.foreground)
        })
        .child(name)
        .children(second)
        .children(under)
}

/// What can be pressed, and taken elsewhere where the reader may move it. Its lower edge draws it
/// out.
pub(super) fn held(
    view: &Calendar,
    (id, day): (String, Day),
    drawn: &Drawn,
    content: view::Div,
    hours: Option<&InHours>,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let is_held = view.drag.as_ref().is_some_and(|drag| drag.of == drawn.of);
    let content = content
        .when(block::steps_back(view, &drawn.of), |block| {
            block.opacity(0.45)
        })
        .when(is_held, |block| block.opacity(0.5));
    if !drawn.moves {
        let whole = div().size_full().child(content);
        return block::opens(id, whole, view, (drawn, day), look, cx).into_any_element();
    }
    let of = drawn.of.clone();
    let press = cx.listener(move |view: &mut Calendar, press: &ClickEvent, _, cx| {
        // a pointer's press is told as it lets go, since it may have moved the thing
        if matches!(press, ClickEvent::Keyboard(_)) {
            let held = view.drag.take_if(|drag| drag.is_by_keys(&of));
            comes_to_rest(view, held, &of, day, cx);
        }
    });
    let lane = hours.map(|one| (one.lane as f32 + 0.5) / one.lanes as f32);
    let ends_here = hours.is_some_and(|one| one.to < FULL || drawn.ends.day == one.day);
    let whole = grip(id.clone(), content, drawn, false, day, lane, cx)
        .cursor(CursorStyle::PointingHand)
        .role(Role::Button)
        .aria_label(block::heard(view, drawn))
        .tooltip(design::tip(drawn.title.clone(), *look.theme))
        .aria_description(say!(moved_by_keys))
        .on_click(press)
        .size_full();
    let of = (
        On::Thing(drawn.of.clone(), day),
        SharedString::from(id.clone()),
    );
    let whole = here::by_keys(whole, of.clone(), look, cx);
    let whole = design::focus_shown(whole, look.theme, |style| style);
    let has_clocks = drawn.starts.minute.is_some() & (drawn.starts != drawn.ends);
    let edge = (ends_here & has_clocks).then(|| {
        // Shift does by the keys what it does, so Tab passes it over
        let edge = grip(
            format!("{id}-end"),
            div().size_full(),
            drawn,
            true,
            day,
            lane,
            cx,
        )
        .cursor(CursorStyle::ResizeUpDown)
        .role(Role::Splitter)
        .aria_label(say!(end_of, name = drawn.title.clone()))
        .aria_orientation(design::Orientation::Horizontal)
        .tab_stop(false)
        .size_full();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(design::rem(6.))
            .child(edge)
    });
    div()
        .relative()
        .size_full()
        .child(whole)
        .children(edge)
        .children(here::over_a_handle(block::heard(view, drawn), of, look, cx))
        .children(here::lies(view, &id, look, cx))
        .into_any_element()
}

/// What was held is let go of where it went, and what went nowhere was pressed.
fn comes_to_rest(
    view: &mut Calendar,
    held: Option<Drag>,
    of: &Of,
    day: Day,
    cx: &mut Context<Calendar>,
) {
    match held.filter(|drag| !drag.is_press()) {
        Some(drag) => view.rests(&drag, cx),
        None => view.opens(of, day, cx),
    }
}

/// A part that takes a thing along, under the hand or by the keys.
fn grip(
    id: String,
    content: view::Div,
    drawn: &Drawn,
    is_end: bool,
    day: Day,
    lane: Option<f32>,
    cx: &Context<Calendar>,
) -> view::ResizeHandle {
    let of = drawn.of.clone();
    let drags = cx.listener(move |view: &mut Calendar, by: &(Pixels, Pixels), _, cx| {
        let was = view.drag.take();
        let was = was.filter(|drag| (&drag.of, drag.is_end) == (&of, is_end));
        let (right, down) = match was.map(|drag| drag.went) {
            Some(Went::Hand { right, down, .. }) => (right, down),
            Some(Went::Keys(..) | Went::Finger(_)) | None => (0., 0.),
        };
        let went = Went::Hand {
            right: right + f32::from(by.0),
            down: down + f32::from(by.1),
            lane: lane.map(|centre| (day, centre)),
        };
        view.drag = Some(Drag {
            of: of.clone(),
            is_end,
            went,
        });
        cx.notify();
    });
    let of = drawn.of.clone();
    let releases = cx.listener(move |view: &mut Calendar, _: &(), _, cx| {
        let held = view.drag.take();
        comes_to_rest(view, held, &of, day, cx);
    });
    let of = drawn.of.clone();
    let steps = cx.listener(move |view: &mut Calendar, event: &KeyDownEvent, _, cx| {
        view.steps(&of, is_end, event, cx);
    });
    view::resize_handle(SharedString::from(id), content)
        .on_drag(drags)
        .on_release(releases)
        .focusable()
        .on_key_down(steps)
}

/// Something that takes the whole day it is pressed for.
pub(super) fn of_item(view: &Calendar, at: usize) -> Option<(&Thing, Drawn)> {
    let item = view.held.items().get(at)?;
    Some((item, view.drawn(item)?))
}
