//! A time series on the canvas: its line over a time axis, the grid under it, a dashed limit and
//! the moment picked, drawn at the size layout gave its plot; before its data comes, its place. A
//! chart that hears a pick is walked a point at a time by the arrows and by a screen reader's step.
use super::{Ladder, STROKE, fades_from, placeholder, pulses, rem, space};
use crate::prelude::*;
use crate::{Canvas, Div, FontWeight, Rems, Stateful, TouchPhase};
use gpui::accesskit::Action;
use gpui::{Orientation, Size, point, relative, size};
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::memo;

const PLOT: Rems = rem(96.);
const LABELS: Rems = rem(56.);
const CENTERED: Rems = rem(-8.);
const AXIS: Rems = rem(16.);
const LINE: f32 = 1.5;
const DASH: f32 = 4.;
const DASHES: usize = 3;
const TICKS: u64 = 4;
const GLYPH: f32 = 0.55;
/// The letters that would fit between two ticks' words, so that they read as two.
const APART: usize = 2;
const DAY: u64 = 86_400_000;
const SHADES: [f32; 6] = [1., 0.72, 0.52, 0.38, 0.26, 0.14];
const INKS: [f32; 4] = [1., 0.5, 0.3, 0.16];
const SWATCH: (Rems, Pixels) = (rem(8.), px(2.));

/// A series over time: each point a time in milliseconds and its value, drawn from 0 up to `top`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub points: Vec<(u64, f64)>,
    pub top: f64,
    pub step: bool,
}

/// One of several series drawn on one plot: what it is and what it says now, which stand under the
/// chart's title beside its colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub name: SharedString,
    pub says: SharedString,
    pub series: Series,
}

/// Columns over time, each `width` milliseconds wide from its time, its layers stacked from the
/// bottom up and shaded darkest first, drawn from 0 up to `top`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stacks {
    pub columns: Vec<(u64, Vec<f64>)>,
    pub width: u64,
    pub top: f64,
}

pub fn shade(theme: &Theme, layer: usize) -> Hsla {
    theme
        .foreground
        .opacity(SHADES[layer.min(SHADES.len() - 1)])
}

pub fn ink(theme: &Theme, line: usize) -> Hsla {
    let color = match line % 2 {
        0 => theme.foreground,
        _ => theme.highlight,
    };
    color.opacity(INKS[(line / 2).min(INKS.len() - 1)])
}

pub fn column_at(stacks: &Stacks, time: u64) -> Option<&(u64, Vec<f64>)> {
    stacks
        .columns
        .iter()
        .find(|(start, _)| (*start..start + stacks.width).contains(&time))
}

/// The time a chart spans, in milliseconds, and the moment picked on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub from: u64,
    pub to: u64,
    pub picked: Option<u64>,
}

pub fn nearest(series: &Series, time: u64) -> Option<(u64, f64)> {
    series
        .points
        .iter()
        .min_by_key(|(at, _)| at.abs_diff(time))
        .copied()
}

/// The stretches of a line of one value a `step` from `from` on in which none was read, for
/// [`Chart::gaps`]. The last step alone is none: what was read in it may be on its way still.
pub fn gaps_in<T>(values: &[Option<T>], from: u64, step: u64) -> Vec<(u64, u64)> {
    let mut gaps: Vec<(u64, u64)> = Vec::new();
    let steps = (0..).zip(values).filter(|(_, value)| value.is_none());
    for (at, _) in steps {
        let begins = from + at * step;
        match gaps.last_mut().filter(|(_, ends)| *ends == begins) {
            Some((_, ends)) => *ends = begins + step,
            None => gaps.push((begins, begins + step)),
        }
    }
    let last = from + (values.len() as u64).saturating_sub(1) * step;
    gaps.pop_if(|(begins, _)| *begins == last);
    gaps
}

pub fn time_at(plot: Bounds<Pixels>, span: Span, x: Pixels) -> u64 {
    let width = f32::from(plot.size.width).max(1.);
    let fraction = (f32::from(x - plot.origin.x) / width).clamp(0., 1.);
    span.from + (span.to.saturating_sub(span.from) as f64 * f64::from(fraction)) as u64
}

thread_local! {
    static SLIDING_FINGER_X: std::cell::Cell<Option<Pixels>> = const { std::cell::Cell::new(None) };
}

fn x_of_a_sideways_slide(event: &ScrollEvent) -> Option<Pixels> {
    let by = event.delta.pixel_delta(px(1.));
    let from = match event.touch_phase {
        TouchPhase::Started => Some(event.position.x),
        TouchPhase::Moved | TouchPhase::Ended => SLIDING_FINGER_X.get(),
        TouchPhase::Cancelled => None,
    };
    let at = from.map(|from| from + by.x);
    let is_still_down = matches!(event.touch_phase, TouchPhase::Started | TouchPhase::Moved);
    SLIDING_FINGER_X.set(at.filter(|_| is_still_down));
    let is_sideways = by.x != px(0.) && by.y == px(0.);
    at.filter(|_| is_sideways)
}

struct Sent(std::cell::Cell<Option<u64>>);

impl Sent {
    fn changed_to(&self, picked: Option<u64>) -> bool {
        let changed = self.0.get() != picked;
        self.0.set(picked);
        changed
    }
}

/// Where the keys go along a plot from the point picked.
#[derive(Clone, Copy)]
enum Goes {
    Back,
    On,
    First,
    Last,
}

fn stepped(times: &[u64], picked: Option<u64>, goes: Goes) -> Option<u64> {
    let last = times.len().checked_sub(1)?;
    let at = picked.and_then(|picked| times.iter().position(|time| *time == picked));
    let to = match (goes, at) {
        (Goes::First, _) => 0,
        (Goes::Last, _) | (_, None) => last,
        (Goes::Back, Some(at)) => at.saturating_sub(1),
        (Goes::On, Some(at)) => (at + 1).min(last),
    };
    Some(times[to])
}

fn walked(
    plot: Stateful<Div>,
    times: Rc<[u64]>,
    said: SharedString,
    sent: Rc<Sent>,
    pick: Picked,
) -> Stateful<Div> {
    let last = times.len().saturating_sub(1);
    let at = (sent.0.get()).and_then(|picked| times.iter().position(|time| *time == picked));
    let picks = Rc::new(move |to: Option<u64>, window: &mut Window, cx: &mut App| {
        if sent.changed_to(to) {
            pick(&to, window, cx);
        }
        sent.0.get()
    });
    let goes = Rc::new({
        let (times, picks) = (times.clone(), picks.clone());
        let now = std::cell::Cell::new(at.map(|at| times[at]));
        move |goes: Goes, window: &mut Window, cx: &mut App| {
            let to = stepped(&times, now.get(), goes);
            now.set(picks(to, window, cx));
        }
    });
    let (keyed, on, back) = (goes.clone(), goes.clone(), goes);
    plot.role(Role::Slider)
        .aria_orientation(Orientation::Horizontal)
        .aria_value(said)
        .aria_numeric_value(at.unwrap_or(last) as f64)
        .aria_min_numeric_value(0.)
        .aria_max_numeric_value(last as f64)
        .focusable()
        .on_a11y_action(Action::Increment, move |_, window, cx| {
            on(Goes::On, window, cx)
        })
        .on_a11y_action(Action::Decrement, move |_, window, cx| {
            back(Goes::Back, window, cx)
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let keystroke = &event.keystroke;
            if keystroke.modifiers.modified() {
                return;
            }
            match keystroke.key.as_str() {
                "left" | "down" => keyed(Goes::Back, window, cx),
                "right" | "up" => keyed(Goes::On, window, cx),
                "home" => keyed(Goes::First, window, cx),
                "end" => keyed(Goes::Last, window, cx),
                "escape" => {
                    picks(None, window, cx);
                }
                _ => {}
            }
        })
}

fn snapped(times: &[u64], columns: bool, time: u64) -> u64 {
    let found = match columns {
        true => times.iter().copied().filter(|start| *start <= time).max(),
        false => times.iter().copied().min_by_key(|at| at.abs_diff(time)),
    };
    found.unwrap_or(time)
}

pub fn plot(
    series: &Series,
    span: Span,
    grid: &[f64],
    limit: Option<f64>,
    area: Size<Pixels>,
    theme: &Theme,
) -> Canvas {
    let ruled = ruled(series.top, grid, limit, area, theme);
    trace(ruled, series, span, None, area, theme.foreground)
}

fn ruled(top: f64, grid: &[f64], limit: Option<f64>, area: Size<Pixels>, theme: &Theme) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let top = if top > 0. { top } else { 1. };
    let y = |value: f64| height * (1. - (value / top).clamp(0., 1.) as f32);
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut drawn = canvas().size_full();
    for value in grid {
        drawn = drawn.line(
            at(0., y(*value)),
            at(width, y(*value)),
            px(1.),
            theme.border,
        );
    }
    if let Some(limit) = limit {
        let mut start = 0.;
        while start < width {
            let end = (start + DASH).min(width);
            drawn = drawn.line(
                at(start, y(limit)),
                at(end, y(limit)),
                px(1.),
                theme.warning,
            );
            start += 2. * DASH;
        }
    }
    drawn
}

pub fn trace(
    mut drawn: Canvas,
    series: &Series,
    span: Span,
    joins: Option<u64>,
    area: Size<Pixels>,
    color: Hsla,
) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let length = span.to.saturating_sub(span.from).max(1) as f64;
    let top = if series.top > 0. { series.top } else { 1. };
    let x = |time: u64| (time.saturating_sub(span.from) as f64 / length) as f32 * width;
    let y = |value: f64| height * (1. - (value / top).clamp(0., 1.) as f32);
    let at = |x: f32, y: f32| point(px(x), px(y));
    let joined = |from: u64, to: u64| joins.is_none_or(|joins| to - from <= joins);
    let mut before = None;
    for pair in series.points.windows(2) {
        let ((from, value), (to, next)) = (pair[0], pair[1]);
        let (left, right) = (x(from), x(to));
        let is_joined = joined(from, to);
        let is_alone = !is_joined & !before.replace(is_joined).unwrap_or(false);
        if is_alone {
            drawn = drawn.circle(at(left, y(value)), px(LINE), color);
        }
        if !is_joined {
            continue;
        }
        drawn = match series.step {
            true => drawn
                .line(at(left, y(value)), at(right, y(value)), px(LINE), color)
                .line(at(right, y(value)), at(right, y(next)), px(LINE), color),
            false => drawn.line(at(left, y(value)), at(right, y(next)), px(LINE), color),
        };
    }
    if let Some((time, value)) = series.points.last() {
        drawn = drawn.circle(at(x(*time), y(*value)), px(3.), color);
    }
    drawn
}

fn marked(
    lines: &[&Series],
    stacks: Option<&Stacks>,
    span: Span,
    area: Size<Pixels>,
    theme: &Theme,
) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let length = span.to.saturating_sub(span.from).max(1) as f64;
    let x = |time: u64| (time.saturating_sub(span.from) as f64 / length) as f32 * width;
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut drawn = canvas().size_full();
    let Some(picked) = span.picked else {
        return drawn;
    };
    if let Some(stacks) = stacks {
        let top = if stacks.top > 0. { stacks.top } else { 1. };
        if let Some((time, layers)) = column_at(stacks, picked) {
            let left = x(*time);
            let wide = (x(time + stacks.width) - left - 1.).max(1.);
            let middle = left + wide / 2.;
            let total: f64 = layers.iter().sum();
            let reach = height * (1. - (total / top).clamp(0., 1.) as f32);
            drawn = drawn.line(at(middle, 0.), at(middle, reach), px(1.), theme.muted);
        }
        return drawn;
    }
    let times = lines
        .iter()
        .filter_map(|line| Some(nearest(line, picked)?.0));
    let Some(time) = times.min_by_key(|time| time.abs_diff(picked)) else {
        return drawn;
    };
    drawn = drawn.line(at(x(time), 0.), at(x(time), height), px(1.), theme.muted);
    for (index, line) in lines.iter().enumerate() {
        let top = if line.top > 0. { line.top } else { 1. };
        let read_then = line.points.iter().find(|(at, _)| *at == time);
        if let Some((_, value)) = read_then {
            let y = height * (1. - (value / top).clamp(0., 1.) as f32);
            let ring = ink(theme, index);
            drawn = drawn.circle(at(x(time), y), px(4.), ring).circle(
                at(x(time), y),
                px(2.5),
                theme.background,
            );
        }
    }
    drawn
}

pub fn stacked(
    stacks: &Stacks,
    span: Span,
    grid: &[f64],
    area: Size<Pixels>,
    theme: &Theme,
) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let length = span.to.saturating_sub(span.from).max(1) as f64;
    let top = if stacks.top > 0. { stacks.top } else { 1. };
    let x = |time: u64| (time.saturating_sub(span.from) as f64 / length) as f32 * width;
    let y = |value: f64| height * (1. - (value / top).clamp(0., 1.) as f32);
    let at = |x: f32, y: f32| point(px(x), px(y));
    let mut drawn = canvas().size_full();
    for value in grid {
        drawn = drawn.line(
            at(0., y(*value)),
            at(width, y(*value)),
            px(1.),
            theme.border,
        );
    }
    for column in &stacks.columns {
        let (time, layers) = column;
        let left = x(*time);
        let wide = (x(time + stacks.width) - left - 1.).max(1.);
        let mut base = 0.;
        for (layer, value) in layers.iter().enumerate() {
            let (low, high) = (y(base), y(base + value));
            let piece = Bounds::new(at(left, high), size(px(wide), px(low - high)));
            drawn = drawn.rect(piece, shade(theme, layer));
            base += value;
        }
    }
    drawn
}

fn shaded(gaps: &[(u64, u64)], span: Span, area: Size<Pixels>, theme: &Theme) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let length = span.to.saturating_sub(span.from).max(1) as f64;
    let x = |time: u64| {
        (time.clamp(span.from, span.to).saturating_sub(span.from) as f64 / length) as f32 * width
    };
    gaps.iter().fold(canvas().size_full(), |drawn, (from, to)| {
        let (left, right) = (x(*from), x(*to));
        let column = Bounds::new(point(px(left), px(0.)), size(px(right - left), px(height)));
        drawn.rect(column, theme.surface)
    })
}

fn tick(span: Span, time: u64) -> String {
    match span.to.saturating_sub(span.from) > DAY {
        true => design::day(time),
        false => design::clock(time),
    }
}

fn share_taken(width: Pixels, letter: Pixels, words: &str) -> f32 {
    let room = f32::from(letter) * (words.chars().count() + APART) as f32;
    room / f32::from(width).max(1.)
}

fn first_said(from: u64, by: u64, words: &str, said_at: &impl Fn(u64) -> String) -> u64 {
    let (mut unsaid, mut said) = (from, by);
    while unsaid < said {
        let middle = unsaid + (said - unsaid) / 2;
        match said_at(middle) == words {
            true => said = middle,
            false => unsaid = middle + 1,
        }
    }
    said
}

fn marks(span: Span, taken: f32, said_at: impl Fn(u64) -> String) -> Vec<(f32, String)> {
    let length = span.to.saturating_sub(span.from);
    let parts = (1. / taken) as u64;
    let parts = parts.clamp(1, TICKS);
    let mut marks: Vec<(f32, String)> = Vec::new();
    for index in 1..parts {
        let by = span.from + length * index / parts;
        let words = said_at(by);
        let at = first_said(span.from, by, &words, &said_at) - span.from;
        let at = at as f32 / length.max(1) as f32;
        let at = at.max(taken / 2.);
        let has_room = marks.last().is_none_or(|(before, _)| at - before >= taken);
        if has_room {
            marks.push((at, words));
        }
    }
    marks
}

pub fn chart(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    series: Series,
    span: Span,
    ladder: &Ladder,
    theme: &Theme,
) -> Chart {
    Chart {
        id: id.into(),
        title: title.into(),
        now: SharedString::default(),
        aside: SharedString::default(),
        series,
        lines: Vec::new(),
        joins: None,
        trail: None,
        stacks: None,
        span,
        grid: Vec::new(),
        limit: None,
        gaps: Vec::new(),
        ticks: None,
        plotted: None,
        rem: Pixels::ZERO,
        on_bounds: None,
        on_pick: None,
        on_press: None,
        tip: SharedString::default(),
        reads: None,
        ladder: *ladder,
        theme: *theme,
    }
}

pub fn chart_to_come(
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    reads: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Chart {
    let span = Span {
        from: 0,
        to: 0,
        picked: None,
    };
    Chart {
        reads: Some(reads.into()),
        ..chart(id, title, Series::default(), span, ladder, theme)
    }
}

/// The plot's own box, with nothing in it that could be read as a measurement, and gone at once as
/// the line comes, so the two are never seen through each other.
fn to_come(theme: &Theme) -> Stateful<Div> {
    placeholder::bar(theme.surface_raised)
        .id("to-come")
        .absolute()
        .inset_0()
        .motion(pulses())
}

/// What the dashed line across the plot is, under the plot: over it the words would cover what was
/// measured there.
fn legend(words: SharedString, ladder: &Ladder, theme: &Theme) -> Div {
    let dash = || div().w(px(DASH)).h(px(1.)).bg(theme.warning);
    let dashes = div().flex().flex_none().gap(px(DASH));
    div()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(dashes.children((0..DASHES).map(|_| dash())))
        .child(div().min_w_0().child(words))
}

fn keys(lines: &[Line], is_to_come: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let key = |(index, line): (usize, &Line)| {
        let (wide, tall) = SWATCH;
        let swatch = div().flex_none().w(wide).h(tall).bg(ink(theme, index));
        let name = super::one_line(div().flex_auto(), ladder).child(line.name.clone());
        let says = div().flex_none().whitespace_nowrap();
        let says = says.when(is_to_come, |says| says.invisible());
        div()
            .min_w(relative(0.5))
            .max_w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(space::XS)
            .pr(space::LG)
            .child(swatch)
            .child(name)
            .child(says.child(line.says.clone()))
    };
    div()
        .flex()
        .flex_wrap()
        .pb(space::MD)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(lines.iter().enumerate().map(key))
}

type Picked = Rc<dyn Fn(&Option<u64>, &mut Window, &mut App)>;
type Bounded = Box<dyn Fn(&Bounds<Pixels>, &mut Window, &mut App)>;

/// One series under its head (its name with its value now, and a note on a line under them), its
/// plot with value labels at the left and time labels under it; hovered or pressed, it says the time
/// picked.
/// A pointer lets go of it as it leaves the plot, a finger, which leaves at once, by its next press
/// outside it.
pub struct Chart {
    id: SharedString,
    title: SharedString,
    now: SharedString,
    aside: SharedString,
    series: Series,
    lines: Vec<Line>,
    joins: Option<u64>,
    trail: Option<AnyElement>,
    stacks: Option<Stacks>,
    span: Span,
    grid: Vec<(f64, SharedString)>,
    limit: Option<(f64, SharedString)>,
    gaps: Vec<(u64, u64)>,
    ticks: Option<fn(u64) -> String>,
    plotted: Option<Bounds<Pixels>>,
    rem: Pixels,
    on_bounds: Option<Bounded>,
    on_pick: Option<Picked>,
    on_press: Option<Picked>,
    tip: SharedString,
    reads: Option<SharedString>,
    ladder: Ladder,
    theme: Theme,
}

impl Chart {
    pub fn gaps(mut self, gaps: impl IntoIterator<Item = (u64, u64)>) -> Self {
        self.gaps = gaps.into_iter().collect();
        self
    }

    pub fn ticks(mut self, ticks: fn(u64) -> String) -> Self {
        self.ticks = Some(ticks);
        self
    }

    pub fn reading(mut self, now: impl Into<SharedString>, aside: impl Into<SharedString>) -> Self {
        self.now = now.into();
        self.aside = aside.into();
        self
    }

    pub fn stacked(mut self, stacks: Stacks) -> Self {
        self.stacks = Some(stacks);
        self
    }

    pub fn lines(mut self, lines: impl IntoIterator<Item = Line>) -> Self {
        self.lines = lines.into_iter().collect();
        self
    }

    pub fn joins(mut self, apart: u64) -> Self {
        self.joins = Some(apart);
        self
    }

    pub fn trail(mut self, trail: impl IntoElement) -> Self {
        self.trail = Some(trail.into_any_element());
        self
    }

    fn all_series(&self) -> Vec<Series> {
        match self.lines.is_empty() {
            true => vec![self.series.clone()],
            false => self.lines.iter().map(|line| line.series.clone()).collect(),
        }
    }

    pub fn grid(mut self, grid: impl IntoIterator<Item = (f64, SharedString)>) -> Self {
        self.grid = grid.into_iter().collect();
        self
    }

    pub fn limit(mut self, value: f64, label: impl Into<SharedString>) -> Self {
        self.limit = Some((value, label.into()));
        self
    }

    pub fn plotted(mut self, plotted: Option<Bounds<Pixels>>, rem: Pixels) -> Self {
        self.plotted = plotted;
        self.rem = rem;
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }

    pub fn on_bounds(
        mut self,
        listener: impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_bounds = Some(Box::new(listener));
        self
    }

    pub fn on_pick(
        mut self,
        listener: impl Fn(&Option<u64>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_pick = Some(Rc::new(listener));
        self
    }

    pub fn on_press(
        mut self,
        listener: impl Fn(&Option<u64>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_press = Some(Rc::new(listener));
        self
    }
}

impl IntoElement for Chart {
    type Element = Stateful<Div>;
    fn into_element(self) -> Self::Element {
        let (ladder, theme, span) = (self.ladder, self.theme, self.span);
        let coming = self.reads.is_some();
        let is_walked = self.on_pick.is_some() && !coming;
        let all = self.all_series();
        let each = self.lines.iter();
        let each: Vec<String> = each
            .map(|one| format!("{} {}", one.name, one.says))
            .collect();
        let described = match (&self.reads, is_walked) {
            (Some(reads), _) => reads.to_string(),
            (None, true) => super::heard([self.title.to_string(), self.now.to_string()]),
            (None, false) => format!("{}: {} {}", self.title, self.now, self.aside),
        };
        let said = super::heard(each.into_iter().chain([self.aside.to_string()]));
        let said = SharedString::from(said);
        let top = all.first().map_or(0., |series| series.top);
        let top = self.stacks.as_ref().map_or(top, |stacks| stacks.top);
        let top = if top > 0. { top } else { 1. };
        let label = |text: SharedString| {
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(text)
        };
        let named = div().font_weight(FontWeight::MEDIUM).child(self.title);
        let first = div()
            .flex()
            .items_baseline()
            .gap(space::SM)
            .text_type(ladder.secondary)
            .text_color(theme.foreground)
            .child(super::one_line(named, &ladder))
            .child(div().flex_none().whitespace_nowrap().child(self.now));
        let second = div()
            .min_h(ladder.secondary.line_h())
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(self.aside);
        let head = div()
            .flex()
            .flex_col()
            .min_w_0()
            .pb(space::XS)
            .child(first)
            .child(super::one_line(second, &ladder));
        let trail = self.trail.map(|trail| div().flex_none().child(trail));
        let head = div()
            .flex()
            .items_start()
            .child(head.flex_1())
            .children(trail);
        let keys = (!self.lines.is_empty()).then(|| keys(&self.lines, coming, &ladder, &theme));
        let values = self.grid.iter().map(|(value, text)| {
            let fraction = (*value / top).clamp(0., 1.) as f32;
            label(text.clone())
                .absolute()
                .right_0()
                .top(relative(1. - fraction))
                .mt(CENTERED)
        });
        let limited = self.limit.as_ref();
        let limited = limited.map(|(_, words)| legend(words.clone(), &ladder, &theme));
        let grid: Vec<f64> = self.grid.iter().map(|(value, _)| *value).collect();
        let limit = self.limit.as_ref().map(|(value, _)| *value);
        let still = Span {
            picked: None,
            ..span
        };
        let drawn = self.plotted.map(|plotted| {
            let area = plotted.size;
            let (lines, stacks, joins) = (all.clone(), self.stacks.clone(), self.joins);
            let deps = (
                lines.clone(),
                stacks.clone(),
                joins,
                still,
                grid.clone(),
                limit,
                area,
            );
            let id = SharedString::from(format!("{}-drawn", self.id));
            let grid = grid.clone();
            memo(id.clone(), deps, move |_, _| {
                let lines = match &stacks {
                    Some(stacks) => stacked(stacks, still, &grid, area, &theme),
                    None => {
                        let top = lines.first().map_or(0., |series| series.top);
                        let ruled = ruled(top, &grid, limit, area, &theme);
                        let lines = lines.iter().enumerate();
                        lines.fold(ruled, |drawn, (line, series)| {
                            trace(drawn, series, still, joins, area, ink(&theme, line))
                        })
                    }
                };
                let shown = div().id(id.clone()).size_full().child(lines);
                shown.motion(fades_from(0., STROKE))
            })
        });
        let marked = self
            .plotted
            .filter(|_| span.picked.is_some())
            .map(|plotted| {
                let lines: Vec<&Series> = all.iter().collect();
                marked(&lines, self.stacks.as_ref(), span, plotted.size, &theme)
                    .absolute()
                    .top_0()
                    .left_0()
            });
        let tip = self
            .plotted
            .filter(|_| !self.tip.is_empty())
            .zip(span.picked)
            .map(|(_, picked)| {
                let length = span.to.saturating_sub(span.from).max(1);
                let at = (picked.saturating_sub(span.from) as f32 / length as f32).clamp(0., 1.);
                let tip = div()
                    .absolute()
                    .top_0()
                    .px(space::SM)
                    .py(space::XXS)
                    .border_1()
                    .border_color(theme.border_strong)
                    .bg(theme.background)
                    .whitespace_nowrap()
                    .text_type(ladder.secondary)
                    .text_color(theme.foreground)
                    .child(self.tip.clone());
                match at <= 0.5 {
                    true => tip.left(relative(at)).ml(space::XS),
                    false => tip.right(relative(1. - at)).mr(space::XS),
                }
            });
        let shaded = self
            .plotted
            .filter(|_| !self.gaps.is_empty())
            .map(|plotted| {
                shaded(&self.gaps, span, plotted.size, &theme)
                    .absolute()
                    .top_0()
                    .left_0()
            });
        let mut area = div()
            .id(SharedString::from(format!("{}-plot", self.id)))
            .relative()
            .w_full()
            .h(PLOT)
            .role(Role::Image)
            .aria_label(described)
            .aria_busy(coming)
            .children(coming.then(|| to_come(&theme)))
            .children(shaded)
            .children(drawn)
            .children(marked)
            .children(tip);
        let plotted = self.plotted;
        let presses: Vec<Picked> = (self.on_pick.iter().chain(&self.on_press))
            .cloned()
            .collect();
        let columns = self.stacks.is_some();
        let times: Rc<[u64]> = match &self.stacks {
            Some(stacks) => stacks.columns.iter().map(|(start, _)| *start).collect(),
            None => {
                let points = all.iter().flat_map(|series| &series.points);
                let times: BTreeSet<u64> = points.map(|(at, _)| *at).collect();
                times.into_iter().collect()
            }
        };
        let stops = times.clone();
        let at = Rc::new(move |x: Pixels| {
            plotted.map(|plotted| snapped(&times, columns, time_at(plotted, span, x)))
        });
        let sent = Rc::new(Sent(std::cell::Cell::new(span.picked)));
        if let Some(pick) = self.on_pick {
            let has_points = !(coming || stops.is_empty());
            area = match has_points {
                true => walked(area, stops, said, sent.clone(), pick.clone()),
                false => area,
            };
            let (moved, moved_at) = (pick.clone(), at.clone());
            let (slid, slid_at, slid_sent) = (pick.clone(), at.clone(), sent.clone());
            let (moved_sent, left_sent) = (sent.clone(), sent.clone());
            area = area.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                let picked = moved_at(event.position.x);
                if moved_sent.changed_to(picked) {
                    moved(&picked, window, cx);
                }
            });
            let lets_go = move |window: &mut Window, cx: &mut App| {
                if left_sent.changed_to(None) {
                    pick(&None, window, cx);
                }
            };
            area = match ladder.touch {
                true => area
                    .on_mouse_down_out(move |_, window, cx| lets_go(window, cx))
                    .on_scroll_wheel(move |event: &ScrollEvent, window, cx| {
                        let Some(x) = x_of_a_sideways_slide(event) else {
                            return;
                        };
                        let picked = slid_at(x);
                        if slid_sent.changed_to(picked) {
                            slid(&picked, window, cx);
                        }
                    }),
                false => area.on_hover(move |is_over, window, cx| {
                    if !is_over {
                        lets_go(window, cx);
                    }
                }),
            };
        }
        if !presses.is_empty() {
            area = area.on_mouse_down(
                MouseButton::Left,
                move |event: &MouseDownEvent, window, cx| {
                    let picked = at(event.position.x);
                    sent.0.set(picked);
                    for press in &presses {
                        press(&picked, window, cx);
                    }
                },
            );
        }
        let mut sensed = sensor(SharedString::from(format!("{}-sensor", self.id)), area).w_full();
        if let Some(listener) = self.on_bounds {
            sensed = sensed.on_bounds(move |bounds, window, cx| listener(bounds, window, cx));
        }
        let said_at = |time: u64| match self.ticks {
            Some(ticks) => ticks(time),
            None => tick(span, time),
        };
        let marks = match (self.plotted, coming) {
            (Some(plotted), false) => {
                let letter = ladder.secondary.size.to_pixels(self.rem) * GLYPH;
                let taken = share_taken(plotted.size.width, letter, &said_at(span.to));
                marks(span, taken, said_at)
            }
            _ => Vec::new(),
        };
        let ticks = marks.into_iter().map(|(at, words)| {
            div()
                .absolute()
                .left(relative(at))
                .w_0()
                .flex()
                .justify_center()
                .child(label(words.into()))
        });
        let ticks: Vec<Div> = ticks.collect();
        div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .min_w_0()
            .child(head)
            .children(keys)
            .child(
                div()
                    .flex()
                    .gap(space::XS)
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(LABELS)
                            .h(PLOT)
                            .children(values),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(sensed)
                            .child(div().relative().w_full().h(AXIS).children(ticks))
                            .children(limited),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ScrollDelta, ScrollSource};

    #[test]
    fn a_pick_goes_out_only_when_it_changes_even_within_one_batch_of_events() {
        let sent = Sent(std::cell::Cell::new(None));
        assert!(sent.changed_to(Some(1_000)));
        assert!(!sent.changed_to(Some(1_000)));
        assert!(sent.changed_to(None));
        assert!(!sent.changed_to(None));
        assert!(sent.changed_to(Some(2_000)));
        assert!(sent.changed_to(Some(1_000)));
    }

    #[test]
    fn the_keys_go_a_point_at_a_time_from_the_newest_and_stop_at_either_end() {
        let times = [1_000, 2_000, 3_000];
        assert_eq!(stepped(&times, None, Goes::Back), Some(3_000));
        assert_eq!(stepped(&times, None, Goes::On), Some(3_000));
        assert_eq!(stepped(&times, Some(3_000), Goes::Back), Some(2_000));
        assert_eq!(stepped(&times, Some(3_000), Goes::On), Some(3_000));
        assert_eq!(stepped(&times, Some(1_000), Goes::Back), Some(1_000));
        assert_eq!(stepped(&times, Some(2_000), Goes::First), Some(1_000));
        assert_eq!(stepped(&times, Some(2_000), Goes::Last), Some(3_000));
        assert_eq!(stepped(&[], None, Goes::On), None);
    }

    #[test]
    fn a_plot_names_only_as_many_points_as_its_width_has_room_for() {
        let span = Span {
            from: 0,
            to: 12_000,
            picked: None,
        };
        let named = |width: f32| {
            let taken = share_taken(px(width), px(11.) * GLYPH, "5,884,467");
            marks(span, taken, |time| time.to_string()).len()
        };
        assert_eq!(named(296.), 3);
        assert_eq!(named(200.), 2);
        assert_eq!(named(140.), 1);
        assert_eq!(named(120.), 0);
        assert_eq!(named(90.), 0);
        assert_eq!(named(0.), 0);
        assert_eq!(named(2_000.), 3);
    }

    #[test]
    fn two_ticks_words_never_touch_on_a_narrow_plot() {
        let span = Span {
            from: 0,
            to: 86_400_000,
            picked: None,
        };
        let (width, letter) = (170., 11. * GLYPH);
        let clock = |time: u64| {
            let minutes = time / 60_000 + 485;
            let half = if (minutes / 720).is_multiple_of(2) {
                "AM"
            } else {
                "PM"
            };
            let hour = (minutes / 60 + 11) % 12 + 1;
            format!("{hour}:{:02} {half}", minutes % 60)
        };
        let taken = share_taken(px(width), px(letter), &clock(span.to));
        let ticks = marks(span, taken, clock);
        let words: Vec<&str> = ticks.iter().map(|(_, words)| words.as_str()).collect();
        assert_eq!(words, ["4:05 PM", "12:05 AM"]);
        let half = |words: &str| words.len() as f32 * letter / 2.;
        for pair in ticks.windows(2) {
            let ((first, before), (second, after)) = (&pair[0], &pair[1]);
            assert!((second - first) * width >= half(before) + half(after) + letter);
        }
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Tide {
        picked: Option<u64>,
    }

    impl View for Tide {
        const NAME: &'static str = "Tide";
    }

    impl Render for Tide {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            let ladder = crate::design::ladder(window.touch());
            let series = Series {
                points: vec![(1_000, 10.), (2_000, 20.), (3_000, 40.)],
                top: 40.,
                step: false,
            };
            let span = Span {
                from: 1_000,
                to: 3_000,
                picked: self.picked,
            };
            let aside = match self.picked {
                Some(picked) => format!("picked {picked}"),
                None => "highest 40 at 3000".to_owned(),
            };
            let pick = cx.listener(|tide: &mut Self, picked: &Option<u64>, _, cx| {
                tide.picked = *picked;
                cx.notify();
            });
            chart("tide", "Tide", series, span, &ladder, &theme)
                .reading("40 now", aside)
                .plotted(Some(two_hundred_wide()), px(16.))
                .on_pick(pick)
        }
    }

    fn two_hundred_wide() -> Bounds<Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(200.), px(96.)))
    }

    #[test]
    fn a_chart_is_one_tab_stop_whose_value_is_the_point_the_keys_are_at() {
        let mut cx = crate::testing::TestAppContext::new();
        let tide = cx.open::<Tide>();
        let value = |cx: &crate::testing::TestAppContext| {
            let aria = &cx.interactivity("tide-plot").aria;
            aria.value.clone().map(|value| value.to_string())
        };
        let named = cx.interactivity("tide-plot").aria.label.clone();
        assert_eq!(named.as_deref(), Some("Tide. 40 now"));
        assert_eq!(value(&cx).as_deref(), Some("highest 40 at 3000"));
        cx.simulate_focus("tide-plot");
        cx.simulate_key_down("tide-plot", "left");
        cx.simulate_key_down("tide-plot", "left");
        assert_eq!(value(&cx).as_deref(), Some("picked 2000"));
        cx.simulate_a11y_action("tide-plot", Action::Increment, None);
        assert_eq!(value(&cx).as_deref(), Some("picked 3000"));
        cx.simulate_key_down("tide-plot", "escape");
        tide.read(|tide| assert_eq!(tide.picked, None));
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Tides {
        picked: Option<u64>,
    }

    impl View for Tides {
        const NAME: &'static str = "Tides";
    }

    impl Render for Tides {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = Theme::light();
            let ladder = crate::design::ladder(window.touch());
            let line = |name: &'static str, says: &'static str, points: &[(u64, f64)]| Line {
                name: name.into(),
                says: says.into(),
                series: Series {
                    points: points.to_vec(),
                    top: 40.,
                    step: false,
                },
            };
            let span = Span {
                from: 1_000,
                to: 3_000,
                picked: self.picked,
            };
            let pick = cx.listener(|tides: &mut Self, picked: &Option<u64>, _, cx| {
                tides.picked = *picked;
                cx.notify();
            });
            chart("tides", "Tides", Series::default(), span, &ladder, &theme)
                .lines([
                    line("Quay", "10", &[(1_000, 5.), (2_000, 10.)]),
                    line("Pier", "20", &[(1_000, 7.), (3_000, 20.)]),
                ])
                .joins(1_000)
                .reading("", "now")
                .plotted(Some(two_hundred_wide()), px(16.))
                .on_pick(pick)
        }
    }

    #[test]
    fn several_lines_are_heard_each_by_its_name_and_the_keys_stop_wherever_any_was_read() {
        let mut cx = crate::testing::TestAppContext::new();
        let tides = cx.open::<Tides>();
        let value = cx.interactivity("tides-plot").aria.value.clone();
        let value = value.map(|value| value.to_string());
        assert_eq!(value.as_deref(), Some("Quay 10. Pier 20. now"));
        cx.simulate_focus("tides-plot");
        for stop in [3_000, 2_000, 1_000] {
            cx.simulate_key_down("tides-plot", "left");
            tides.read(|tides| assert_eq!(tides.picked, Some(stop)));
        }
    }

    fn texts(node: &crate::wire::Node) -> Vec<String> {
        let own = match node {
            crate::wire::Node::Text(text) => vec![text.content.to_string()],
            _ => Vec::new(),
        };
        let within = node.children().iter().flat_map(texts);
        let all = own.into_iter().chain(within);
        all.filter(|text| !text.is_empty()).collect()
    }

    fn words_seen(node: &crate::wire::Node, styles: &crate::wire::Styles) -> Vec<String> {
        if crate::testing::is_unseen(&[node], styles) {
            return Vec::new();
        }
        let own = match node {
            crate::wire::Node::Text(text) => vec![text.content.to_string()],
            _ => Vec::new(),
        };
        let within = node.children().iter();
        let within = within.flat_map(|node| words_seen(node, styles));
        own.into_iter().chain(within).collect()
    }

    #[test]
    fn a_chart_to_come_names_its_lines_and_shows_none_of_their_values() {
        let theme = Theme::light();
        let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            let line = Line {
                name: "Open".into(),
                says: "38".into(),
                series: Series::default(),
            };
            let pointer = &crate::design::POINTER;
            chart_to_come("tasks", "Tasks", "Reading", pointer, &theme).lines([line])
        });
        let seen = words_seen(&drawn, &styles);
        assert!(seen.contains(&"Open".to_owned()), "{seen:?}");
        assert!(!seen.contains(&"38".to_owned()), "{seen:?}");
    }

    #[test]
    fn a_pointer_that_goes_on_to_something_else_in_the_window_lets_go() {
        let mut cx = crate::testing::TestAppContext::new();
        let tide = cx.open::<Tide>();
        let over = MouseMoveEvent {
            position: point(px(100.), px(10.)),
            ..Default::default()
        };
        cx.simulate_mouse_move("tide-plot", over);
        cx.run_until_parked();
        tide.read(|tide| assert_eq!(tide.picked, Some(2_000)));
        cx.simulate_hover("tide-plot", false);
        cx.run_until_parked();
        tide.read(|tide| assert_eq!(tide.picked, None));
    }

    #[test]
    fn a_finger_keeps_the_point_it_tapped_until_it_taps_outside() {
        let mut cx = crate::testing::TestAppContext::new();
        let tide = cx.open::<Tide>();
        let taps = |cx: &mut crate::testing::TestAppContext, key: &str, x: f32| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: point(px(x), px(10.)),
                ..MouseDownEvent::default()
            };
            cx.simulate_mouse_down(key, down);
            cx.run_until_parked();
        };
        cx.simulate_touch(true);
        cx.run_until_parked();
        let hears_a_hand_leave = cx.interactivity("tide-plot").on_hover.is_some();
        assert!(!hears_a_hand_leave, "a finger leaves with every tap");
        taps(&mut cx, "tide-plot", 100.);
        tide.read(|tide| assert_eq!(tide.picked, Some(2_000)));
        taps(&mut cx, "tide", 100.);
        tide.read(|tide| assert_eq!(tide.picked, None));
    }

    #[test]
    fn a_finger_slid_along_a_plot_picks_under_it_and_a_scroll_of_the_page_picks_nothing() {
        let mut cx = crate::testing::TestAppContext::new();
        let tide = cx.open::<Tide>();
        let pans = |cx: &mut crate::testing::TestAppContext, touch_phase, x: f32, y: f32| {
            let event = ScrollEvent {
                position: point(px(10.), px(10.)),
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
                touch_phase,
                source: ScrollSource::Touch,
                ..Default::default()
            };
            cx.simulate_scroll_wheel("tide-plot", event);
            cx.run_until_parked();
        };
        let picked = || tide.read(|tide| tide.picked);
        cx.simulate_touch(true);
        cx.run_until_parked();
        let plot = cx.interactivity("tide-plot");
        assert!(plot.on_scroll_wheel.is_some(), "the app takes it for back");
        assert_eq!(plot.pans, None, "a finger slides either way");
        pans(&mut cx, TouchPhase::Started, 0., -8.);
        pans(&mut cx, TouchPhase::Moved, 0., -40.);
        pans(&mut cx, TouchPhase::Ended, 0., -8.);
        assert_eq!(picked(), None);
        pans(&mut cx, TouchPhase::Started, 12., 0.);
        assert_eq!(picked(), Some(1_000));
        pans(&mut cx, TouchPhase::Moved, 80., 0.);
        assert_eq!(picked(), Some(2_000));
        pans(&mut cx, TouchPhase::Ended, 90., 0.);
        pans(&mut cx, TouchPhase::Moved, -150., 0.);
        assert_eq!(picked(), Some(3_000), "the glide after the finger left");
    }

    #[test]
    fn the_words_of_the_limit_and_the_ticks_stand_off_the_plot_and_no_two_ticks_say_the_same() {
        let theme = Theme::light();
        let span = Span {
            from: 0,
            to: 400,
            picked: None,
        };
        let plotted = Bounds::new(point(px(0.), px(0.)), size(px(400.), px(96.)));
        let (drawn, _, _) = crate::testing::lower(|_: &mut Context<()>| {
            chart(
                "rate",
                "Rate",
                Series::default(),
                span,
                &crate::design::POINTER,
                &theme,
            )
            .limit(1., "Cadence")
            .ticks(|time| format!("t{}", time / 300))
            .plotted(Some(plotted), px(16.))
        });
        assert_eq!(texts(&drawn), ["Rate", "t0", "t1", "Cadence"]);
    }

    #[test]
    fn a_tick_stands_at_the_first_moment_its_words_are_true_of() {
        let whole_seconds = |time: u64| format!("0:{:02}", time / 1_000);
        let span = Span {
            from: 400,
            to: 5_400,
            picked: None,
        };
        let said = [(0.12, "0:01"), (0.32, "0:02"), (0.72, "0:04")];
        let said = said.map(|(at, words)| (at, words.to_owned()));
        assert_eq!(marks(span, 0.1, whole_seconds), said);
        let begins = Span {
            from: 0,
            to: 2_000,
            ..span
        };
        let said = [(0.05, "0:00".to_owned()), (0.5, "0:01".to_owned())];
        assert_eq!(marks(begins, 0.1, whole_seconds), said);
        assert_eq!(
            marks(span, 0.25, whole_seconds).len(),
            2,
            "no two over each other"
        );
    }

    #[cfg(feature = "laid")]
    #[test]
    fn the_words_of_a_tick_have_their_moment_over_their_middle() {
        let theme = Theme::light();
        let span = Span {
            from: 0,
            to: 50_000,
            picked: None,
        };
        let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            let series = Series::default();
            let ladder = &crate::design::POINTER;
            chart("rate", "Rate", series, span, ladder, &theme)
                .ticks(|time| (time / 1_000).to_string())
                .plotted(Some(two_hundred_wide()), px(16.))
        });
        let laid = crate::testing::laid::laid(&drawn, &styles, 400.);
        let plot = laid.place("rate-plot").expect("a plot");
        let ticks = laid.said().into_iter();
        let ticks = ticks.filter_map(|said| Some((said.says.parse::<f32>().ok()?, said.drawn)));
        let ticks: Vec<_> = ticks.collect();
        let seconds: Vec<f32> = ticks.iter().map(|(second, _)| *second).collect();
        assert_eq!(seconds, [12., 25., 37.]);
        for (second, words) in ticks {
            let middle = (words.left + words.right) / 2.;
            let moment = plot.left + plot.width() * second / 50.;
            assert!((middle - moment).abs() < 1., "{second}: {middle}, {moment}");
        }
    }

    #[test]
    fn a_line_is_told_from_the_others_whatever_accent_a_person_picked() {
        use ::design::look::{Accent, Look};
        for dark in [false, true] {
            let drawn_in = |accent| {
                let look = Look {
                    accent,
                    ..Look::default()
                };
                let theme = Theme::of(dark, &look.palette(dark), look.strong());
                [0, 1, 2, 3].map(|line| ink(&theme, line))
            };
            let inks = drawn_in(Accent::default());
            for (line, one) in inks.iter().enumerate() {
                assert!(!inks[line + 1..].contains(one), "{line} of {inks:?}");
            }
            for accent in Accent::ALL {
                assert_eq!(drawn_in(*accent), inks, "{accent:?}");
            }
        }
    }

    #[cfg(feature = "laid")]
    #[test]
    fn what_each_line_is_stands_clear_of_the_words_of_the_grid() {
        let theme = Theme::light();
        let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            let line = |name: &'static str| Line {
                name: name.into(),
                says: "4 s".into(),
                series: Series::default(),
            };
            let none = Series::default();
            let span = Span::default();
            let ladder = &crate::design::POINTER;
            chart("time", "Time in blocks", none, span, ladder, &theme)
                .lines(["Orders", "Wiki", "Mail"].map(line))
                .grid([(0., "0 s".into()), (1., "50 s".into())])
        });
        for width in [330., 900.] {
            let said = crate::testing::laid::laid(&drawn, &styles, width).said();
            let place = |words: &str| {
                let words = said.iter().find(|one| one.says == words);
                words.expect("it is drawn").drawn
            };
            let (key, top) = (place("Mail"), place("50 s"));
            assert!(key.bottom <= top.top, "{key:?} over {top:?}");
        }
    }

    #[cfg(feature = "laid")]
    #[test]
    fn two_lines_whose_names_begin_alike_are_read_to_the_end_on_a_narrow_chart() {
        let theme = Theme::light();
        let names = ["machine-orchard-1", "machine-orchard-2", "mill"];
        let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            let line = |name: &'static str| Line {
                name: name.into(),
                says: "136 GB".into(),
                series: Series::default(),
            };
            let none = Series::default();
            let span = Span::default();
            let ladder = &crate::design::POINTER;
            chart("disk", "Free disk", none, span, ladder, &theme).lines(names.map(line))
        });
        for (width, stands_beside) in [(300., false), (900., true)] {
            let said = crate::testing::laid::laid(&drawn, &styles, width).said();
            let of = |name: &str| said.iter().find(|one| one.says == name).expect("drawn");
            for name in names {
                let (whole, within) = (of(name).whole, of(name).within);
                assert!(whole <= within.width(), "{name}: {whole} in {within:?}");
                assert!(within.right <= width, "{name} at {width}: {within:?}");
            }
            let [first, second, _] = names.map(|name| of(name).within.top);
            assert_eq!((first - second).abs() < 1., stands_beside, "at {width}");
        }
    }

    #[cfg(feature = "laid")]
    #[test]
    fn a_plot_stands_where_it_was_whatever_the_head_says_and_however_narrow_the_chart() {
        let theme = Theme::light();
        let span = Span::default();
        let top = |now: &'static str, aside: &'static str, width: f32| {
            let (drawn, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                let series = Series::default();
                let title = "Host calls per second";
                chart(
                    "calls",
                    title,
                    series,
                    span,
                    &crate::design::POINTER,
                    &theme,
                )
                .reading(now, aside)
            });
            let laid = crate::testing::laid::laid(&drawn, &styles, width);
            laid.place("calls-plot").expect("a plot").top
        };
        for width in [160., 200., 330., 900.] {
            let before = top("", "", width);
            assert_eq!(top("1,235/s now", "peak 12,350/s at 0:45", width), before);
            assert_eq!(top("1,235/s now", "8/s at 0:05", width), before);
        }
    }

    #[test]
    fn a_time_nothing_was_read_in_is_a_gap_but_for_the_step_that_may_come_still() {
        let read = |values: &[Option<u64>]| gaps_in(values, 100, 10);
        assert_eq!(read(&[Some(1), Some(0), Some(2)]), []);
        assert_eq!(
            read(&[None, None, Some(1), None, Some(2)]),
            [(100, 120), (130, 140)]
        );
        assert_eq!(read(&[Some(1), Some(2), None]), []);
        assert_eq!(read(&[Some(1), None, None]), [(110, 130)]);
        assert_eq!(read(&[]), []);
    }

    #[test]
    fn a_line_joins_no_points_further_apart_than_it_is_told_and_one_alone_is_a_dot() {
        use crate::wire::{CanvasCommand, CanvasShape, Node};
        let series = Series {
            points: vec![(0, 0.), (10, 100.), (50, 50.), (90, 0.), (100, 100.)],
            top: 100.,
            step: false,
        };
        let drawn = |joins: Option<u64>| {
            let span = Span {
                from: 0,
                to: 100,
                picked: None,
            };
            let (node, _, _) = crate::testing::lower(|_: &mut Context<()>| {
                let area = size(px(100.), px(100.));
                trace(canvas(), &series, span, joins, area, gpui::black())
            });
            let Node::Canvas { commands, .. } = node else {
                panic!("a canvas: {node:?}");
            };
            let (mut lines, mut dots) = (Vec::new(), Vec::new());
            for command in &commands[..] {
                match command {
                    CanvasCommand::Draw {
                        shape: CanvasShape::Line { from, to },
                        ..
                    } => lines.push([from[0], from[1], to[0], to[1]]),
                    CanvasCommand::Draw {
                        shape: CanvasShape::Circle { center, radius },
                        ..
                    } => dots.push([center[0], center[1], *radius]),
                    other => panic!("neither a line nor a dot: {other:?}"),
                }
            }
            (lines, dots)
        };
        assert_eq!(drawn(None).0.len(), 4);
        let (lines, dots) = drawn(Some(10));
        assert_eq!(lines, [[0., 100., 10., 0.], [90., 100., 100., 0.]]);
        assert_eq!(dots, [[50., 50., LINE], [100., 0., 3.]]);
    }

    #[test]
    fn a_pointer_picks_the_nearest_point_or_the_column_it_is_over() {
        let times = [1_000, 2_000, 3_000];
        assert_eq!(snapped(&times, false, 1_400), 1_000);
        assert_eq!(snapped(&times, false, 1_600), 2_000);
        assert_eq!(snapped(&times, true, 2_900), 2_000);
        assert_eq!(snapped(&times, true, 500), 500);
        assert_eq!(snapped(&[], false, 1_234), 1_234);
    }

    #[test]
    fn the_point_nearest_a_time_is_picked_and_a_pixel_reads_as_its_share_of_the_span() {
        let series = Series {
            points: vec![(1_000, 10.), (2_000, 20.), (4_000, 40.)],
            top: 100.,
            step: false,
        };
        assert_eq!(nearest(&series, 2_900), Some((2_000, 20.)));
        assert_eq!(nearest(&series, 3_100), Some((4_000, 40.)));
        assert_eq!(nearest(&Series::default(), 3_100), None);
        let span = Span {
            from: 1_000,
            to: 5_000,
            picked: None,
        };
        let plotted = Bounds::new(point(px(100.), px(0.)), size(px(200.), px(50.)));
        assert_eq!(time_at(plotted, span, px(150.)), 2_000);
        assert_eq!(time_at(plotted, span, px(20.)), 1_000);
        assert_eq!(time_at(plotted, span, px(900.)), 5_000);
    }
}
