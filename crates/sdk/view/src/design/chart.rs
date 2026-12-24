//! A time series on the canvas: its line over a time axis, the grid under it, a dashed limit and
//! the moment picked, drawn at the size layout gave its plot; before its data comes, its place.
use super::{Ladder, STROKE, faded, fades_from, pulses, rem, space};
use crate::motion::{Exit, Motion};
use crate::prelude::*;
use crate::{Canvas, Div, FontWeight, Rems, Stateful};
use gpui::{Size, point, relative, size};
use std::rc::Rc;

use crate::memo;

const PLOT: Rems = rem(96.);
const LABELS: Rems = rem(56.);
const CENTERED: Rems = rem(-8.);
const ABOVE: Rems = rem(-16.);
const AXIS: Rems = rem(16.);
const LINE: f32 = 1.5;
const DASH: f32 = 4.;
const TICKS: u64 = 4;
const DAY: u64 = 86_400_000;
const SHADES: [f32; 6] = [1., 0.72, 0.52, 0.38, 0.26, 0.14];
const BESIDE: f32 = 0.45;
const TO_COME: [f32; 12] = [
    0.55, 0.85, 0.45, 0.7, 0.35, 0.6, 0.5, 0.8, 0.4, 0.65, 0.3, 0.55,
];

/// A series over time: each point a time in milliseconds and its value, drawn from 0 up to `top`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub points: Vec<(u64, f64)>,
    pub top: f64,
    pub step: bool,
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

pub fn time_at(plot: Bounds<Pixels>, span: Span, x: Pixels) -> u64 {
    let width = f32::from(plot.size.width).max(1.);
    let fraction = (f32::from(x - plot.origin.x) / width).clamp(0., 1.);
    span.from + (span.to.saturating_sub(span.from) as f64 * f64::from(fraction)) as u64
}

struct Sent(std::cell::Cell<Option<u64>>);

impl Sent {
    fn changed_to(&self, picked: Option<u64>) -> bool {
        let changed = self.0.get() != picked;
        self.0.set(picked);
        changed
    }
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
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let top = if series.top > 0. { series.top } else { 1. };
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
    trace(drawn, series, span, area, theme.foreground)
}

pub fn trace(
    mut drawn: Canvas,
    series: &Series,
    span: Span,
    area: Size<Pixels>,
    color: Hsla,
) -> Canvas {
    let (width, height) = (f32::from(area.width), f32::from(area.height));
    let length = span.to.saturating_sub(span.from).max(1) as f64;
    let top = if series.top > 0. { series.top } else { 1. };
    let x = |time: u64| (time.saturating_sub(span.from) as f64 / length) as f32 * width;
    let y = |value: f64| height * (1. - (value / top).clamp(0., 1.) as f32);
    let at = |x: f32, y: f32| point(px(x), px(y));
    for pair in series.points.windows(2) {
        let ((from, value), (to, next)) = (pair[0], pair[1]);
        let (left, right) = (x(from), x(to));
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
    series: &Series,
    beside: Option<&Series>,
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
    if let Some((time, _)) = nearest(series, picked) {
        drawn = drawn.line(at(x(time), 0.), at(x(time), height), px(1.), theme.muted);
    }
    let beside_color = theme.foreground.opacity(BESIDE);
    for (one, color) in [(Some(series), theme.foreground), (beside, beside_color)] {
        let Some(one) = one else {
            continue;
        };
        let top = if one.top > 0. { one.top } else { 1. };
        if let Some((time, value)) = nearest(one, picked) {
            let y = height * (1. - (value / top).clamp(0., 1.) as f32);
            drawn = drawn.circle(at(x(time), y), px(4.), color).circle(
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
        beside: None,
        stacks: None,
        span,
        grid: Vec::new(),
        limit: None,
        gaps: Vec::new(),
        ticks: None,
        plotted: None,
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

fn to_come(theme: &Theme) -> Stateful<Div> {
    let bar = |share| div().flex_1().h(relative(share)).bg(theme.border_strong);
    let breathes = Motion {
        exit: Some(Exit {
            pose: faded(0.),
            timing: STROKE,
            ..Default::default()
        }),
        ..pulses()
    };
    div()
        .id("to-come")
        .absolute()
        .inset_0()
        .flex()
        .items_end()
        .gap(space::XS)
        .children(TO_COME.map(bar))
        .motion(breathes)
}

type Picked = Rc<dyn Fn(&Option<u64>, &mut Window, &mut App)>;
type Bounded = Box<dyn Fn(&Bounds<Pixels>, &mut Window, &mut App)>;

/// One series under its head (its name, its value now and a note at the right), its plot with
/// value labels at the left and time labels under it; hovered or pressed, it says the time picked.
pub struct Chart {
    id: SharedString,
    title: SharedString,
    now: SharedString,
    aside: SharedString,
    series: Series,
    beside: Option<Series>,
    stacks: Option<Stacks>,
    span: Span,
    grid: Vec<(f64, SharedString)>,
    limit: Option<(f64, SharedString)>,
    gaps: Vec<(u64, u64)>,
    ticks: Option<fn(u64) -> String>,
    plotted: Option<Bounds<Pixels>>,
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

    pub fn beside(mut self, series: Series) -> Self {
        self.beside = Some(series);
        self
    }

    pub fn grid(mut self, grid: impl IntoIterator<Item = (f64, SharedString)>) -> Self {
        self.grid = grid.into_iter().collect();
        self
    }

    pub fn limit(mut self, value: f64, label: impl Into<SharedString>) -> Self {
        self.limit = Some((value, label.into()));
        self
    }

    pub fn plotted(mut self, plotted: Option<Bounds<Pixels>>) -> Self {
        self.plotted = plotted;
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
        let described = match &self.reads {
            Some(reads) => reads.to_string(),
            None => format!("{}: {} {}", self.title, self.now, self.aside),
        };
        let coming = self.reads.is_some();
        let top = self
            .stacks
            .as_ref()
            .map_or(self.series.top, |stacks| stacks.top);
        let top = if top > 0. { top } else { 1. };
        let label = |text: SharedString| {
            div()
                .absolute()
                .whitespace_nowrap()
                .text_type(ladder.tiny)
                .text_color(theme.muted)
                .child(text)
        };
        let head = div()
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(space::SM)
            .pb(space::XS)
            .text_type(ladder.secondary)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(self.title),
            )
            .child(div().text_color(theme.foreground).child(self.now))
            .child(
                div()
                    .ml_auto()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(self.aside),
            );
        let values = self.grid.iter().map(|(value, text)| {
            let fraction = (*value / top).clamp(0., 1.) as f32;
            label(text.clone())
                .right_0()
                .top(relative(1. - fraction))
                .mt(CENTERED)
        });
        let limit_label = self.limit.as_ref().map(|(value, text)| {
            let fraction = (*value / top).clamp(0., 1.) as f32;
            label(text.clone())
                .right_0()
                .top(relative(1. - fraction))
                .mt(ABOVE)
                .text_color(theme.warning)
        });
        let grid: Vec<f64> = self.grid.iter().map(|(value, _)| *value).collect();
        let limit = self.limit.as_ref().map(|(value, _)| *value);
        let still = Span {
            picked: None,
            ..span
        };
        let drawn = self.plotted.map(|plotted| {
            let area = plotted.size;
            let (series, beside, stacks) = (
                self.series.clone(),
                self.beside.clone(),
                self.stacks.clone(),
            );
            let deps = (
                series.clone(),
                beside.clone(),
                stacks.clone(),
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
                        let drawn = plot(&series, still, &grid, limit, area, &theme);
                        match &beside {
                            Some(beside) => {
                                let color = theme.foreground.opacity(BESIDE);
                                trace(drawn, beside, still, area, color)
                            }
                            None => drawn,
                        }
                    }
                };
                let shown = div().id(id).size_full().child(lines);
                shown.motion(fades_from(0., STROKE))
            })
        });
        let marked = self
            .plotted
            .filter(|_| span.picked.is_some())
            .map(|plotted| {
                let (beside, stacks) = (self.beside.as_ref(), self.stacks.as_ref());
                marked(&self.series, beside, stacks, span, plotted.size, &theme)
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
                    .text_type(ladder.caption)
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
            .children(limit_label)
            .children(tip);
        let plotted = self.plotted;
        let presses: Vec<Picked> = (self.on_pick.iter().chain(&self.on_press))
            .cloned()
            .collect();
        let columns = self.stacks.is_some();
        let times: Rc<[u64]> = match &self.stacks {
            Some(stacks) => stacks.columns.iter().map(|(start, _)| *start).collect(),
            None => self.series.points.iter().map(|(at, _)| *at).collect(),
        };
        let at = Rc::new(move |x: Pixels| {
            plotted.map(|plotted| snapped(&times, columns, time_at(plotted, span, x)))
        });
        let sent = Rc::new(Sent(std::cell::Cell::new(span.picked)));
        if let Some(pick) = self.on_pick {
            let (moved, moved_at) = (pick.clone(), at.clone());
            let (moved_sent, left_sent) = (sent.clone(), sent.clone());
            area = area
                .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                    let picked = moved_at(event.position.x);
                    if moved_sent.changed_to(picked) {
                        moved(&picked, window, cx);
                    }
                })
                .on_mouse_exit(move |_, window, cx| {
                    if left_sent.changed_to(None) {
                        pick(&None, window, cx);
                    }
                });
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
        let length = span.to.saturating_sub(span.from);
        let ticks = (1..TICKS).filter(|_| !coming).map(|index| {
            let time = span.from + length * index / TICKS;
            let words = match self.ticks {
                Some(ticks) => ticks(time),
                None => tick(span, time),
            };
            label(words.into()).left(relative(index as f32 / TICKS as f32))
        });
        div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .min_w_0()
            .child(head)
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
                            .child(div().relative().w_full().h(AXIS).children(ticks)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
