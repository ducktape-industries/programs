//! The charts of the catalog. Each draws itself once, the first time its screen shows it, and a
//! chart whose data has not come stands as a faint frame as tall as the chart, so what is under it
//! stays where it is when the data comes.
use super::*;
use crate::surface::Spot;
use view::design::{DRAWS, Ink, ROUND, comes_from, fades_from, grows_in_turn, slides_in};
use view::faces::Wearer;
use view::motion::{Motion, Pose, Timing};
use view::{HoverListenerMode, Rems, StyleRefinement};

const PLOT_HEIGHT: f32 = 160.;
const LINE_WIDTH: f32 = 300.;
const LINE_HEIGHT: f32 = 140.;
const LINE_PAD: f32 = 12.;
const RULES: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
const BAR_SHADES: [f32; 6] = [1.0, 0.8, 0.6, 0.7, 0.9, 0.5];
const RULED_SHADE: f32 = 0.45;

const LYING_ROW: Rems = design::rem(26.);
const LYING_BAR: Rems = design::rem(14.);
const THIN_LYING_ROW: Rems = design::rem(22.);
const THIN_LYING_BAR: Rems = design::rem(4.);
const LYING_NAMES: f32 = 0.6;
const FACE: Rems = design::rem(18.);
const VALUE_GAP: f32 = 7.;
const VALUE_LETTER: f32 = 9.;

const RING_SIDE: f32 = 144.;
const RING_WIDTH: f32 = 26.;
const RING_ROW: f32 = 34.;
const LEAST_RING_ROW: f32 = 22.;
const TOTAL: Rems = design::rem(20.);
const TOTAL_LINE: Rems = design::rem(24.);
const SWATCH: Rems = design::rem(10.);

const HEAT_ROW: Rems = design::rem(20.);
const HEAT_ROW_UNDER_A_FINGER: Rems = design::rem(24.);
const HEAT_COLUMN: Rems = design::rem(112.);
const HEAT_NAMES: f32 = 0.45;
const HEAT_GAP: f32 = 1.5;
const HEAT_LEAST: f64 = 0.04;
/// How deep the highest cell of a map with numbers is: the foreground still reads on it (4.5 to 1).
const HEAT_UNDER_A_NUMBER: f64 = 0.36;
const HEAT_STEP_MS: f32 = 20.8;
/// A map of this many columns is read a cell at a time, so each says its number and its column's
/// name. One of more is read as a pattern.
const MOST_COLUMNS_READ: usize = 12;
const COLUMN_NAMES: usize = 4;
/// The room a grid leaves its focus ring, which its cells would cover.
const RING_ROOM: f32 = 2.;
const TIP: Rems = design::rem(24.);

const BARRED_ROW: Rems = design::rem(34.);
const BARRED_BAR: Rems = design::rem(21.);
const BARRED_TINT: f32 = 0.24;
const UNPRESSED: f32 = 0.25;
const TRADES_PLACES: Timing = Timing {
    duration_ms: 460,
    delay_ms: 0,
    curve: view::motion::Curve {
        bezier: Some([0.35, 0.0, 0.15, 1.0]),
        spring_damping: None,
        steps: None,
    },
};

const TO_COME: [f32; 6] = [0.55, 0.85, 0.45, 0.70, 0.35, 0.60];
const TO_COME_HEIGHT: f32 = 112.;

/// What a chart's frame looks like before its data comes.
#[derive(Clone, Copy)]
enum Frame {
    Columns,
    Rows,
    Ring,
    Curve,
}

/// A heat map as its spec gives it, and the row and the column of the cell a hand is at.
#[derive(Clone, Copy)]
struct Heat<'a> {
    rows: &'a [String],
    columns: &'a [String],
    values: &'a [Vec<Option<f64>>],
    width: usize,
    at: Option<Spot>,
}

fn round_top(top: f64) -> f64 {
    let step = top / (RULES.len() - 1) as f64;
    if step <= 0. {
        return 1.;
    }
    let scale = 10f64.powf(step.log10().floor());
    let rounds = [1., 1.5, 2., 2.5, 3., 4., 5., 6., 8., 10.];
    let round = rounds.iter().find(|round| *round * scale >= step);
    round.unwrap_or(&10.) * scale * (RULES.len() - 1) as f64
}

fn read_out(props: &Map<String, Value>, told: &str) -> String {
    let title = text(props, "title").map(|title| format!("{title}: "));
    format!("{}{told}", title.unwrap_or_default())
}

/// The words a bar's value is written in.
fn value_of(point: &Map<String, Value>) -> String {
    let said = field_of(point, "said");
    match said.is_empty() {
        true => field_of(point, "value"),
        false => said,
    }
}

fn values_read(data: &[Map<String, Value>]) -> String {
    each_read(data, value_of)
}

fn each_read(
    data: &[Map<String, Value>],
    words_of: impl Fn(&Map<String, Value>) -> String,
) -> String {
    let read = |point: &Map<String, Value>| {
        let words = words_of(point);
        let words = match words.is_empty() {
            true => say!(nothing).to_owned(),
            false => words,
        };
        format!("{} {words}", field_of(point, "label"))
    };
    let read: Vec<String> = data.iter().map(read).collect();
    read.join(", ")
}

fn order_read(is_number: bool, is_reversed: bool) -> &'static str {
    match (is_number, is_reversed) {
        (true, false) => say!(greatest_first),
        (true, true) => say!(least_first),
        (false, false) => say!(a_to_z),
        (false, true) => say!(z_to_a),
    }
}

fn narrow() -> Pose {
    Pose {
        style: Some(StyleRefinement::default().w(gpui::relative(0.))),
        ..Default::default()
    }
}

fn flat() -> Pose {
    Pose {
        style: Some(StyleRefinement::default().h(gpui::relative(0.))),
        ..Default::default()
    }
}

fn grows(pose: Pose, turn: Option<usize>) -> Motion {
    let enters = turn.map(|turn| comes_from(pose, grows_in_turn(turn)));
    Motion {
        change: Some(design::GROW),
        ..enters.unwrap_or_default()
    }
}

/// What the line over a chart's plot says: a value, and where it stands.
type Reading = [String; 2];

fn figured(value: f64) -> String {
    expr::to_text(&expr::figure(value))
}

fn figured_or_nothing(value: Option<f64>) -> String {
    value.map_or_else(|| say!(nothing).to_owned(), figured)
}

fn placed_at(names: [&str; 2]) -> String {
    let names = names.into_iter().filter(|name| !name.is_empty());
    names.collect::<Vec<_>>().join(" · ")
}

/// The highest of a chart's values and where it stands, or how many are as high: no one of them is
/// told apart from the rest.
fn highest(values: &[Vec<Option<f64>>], place: impl Fn(usize, usize) -> String) -> Option<Reading> {
    let top = values.iter().flatten().flatten().copied();
    let top = top.reduce(f64::max)?;
    let at = values.iter().enumerate().flat_map(|(row, values)| {
        let as_high = values.iter().enumerate();
        let as_high = as_high.filter(|(_, value)| **value == Some(top));
        as_high.map(move |(column, _)| [row, column])
    });
    let at: Vec<[usize; 2]> = at.collect();
    let place = match at[..] {
        [[row, column]] => place(row, column),
        _ => say!(in_count_places, count = at.len()),
    };
    Some([say!(highest_value, value = figured(top)), place])
}

/// The width that `values` take at most in `words`, so that all of them show or none does.
fn widest(values: impl Iterator<Item = f64>, words: design::Type) -> Rems {
    let wide = values.map(|value| design::at_most_wide(&figured(value)));
    words.size * wide.fold(0., f32::max)
}

fn across(wide: f32, at: usize, count: usize) -> f32 {
    let inner = wide - 2. * LINE_PAD;
    match count {
        0 | 1 => LINE_PAD + inner / 2.,
        count => LINE_PAD + at as f32 / (count - 1) as f32 * inner,
    }
}

fn plotted(area: [f32; 2], values: &[Option<f64>], low: f64, high: f64) -> Vec<[f32; 2]> {
    let [wide, tall] = area;
    let tall = tall - 2. * LINE_PAD;
    let range = match high > low {
        true => high - low,
        false => 1.,
    };
    let place = |(at, value): (usize, &Option<f64>)| {
        let value = (*value)?;
        let x = across(wide, at, values.len());
        let rise = ((value - low) / range) as f32;
        Some([x, LINE_PAD + tall - rise * tall])
    };
    values.iter().enumerate().filter_map(place).collect()
}

impl Draw<'_> {
    fn ground(&self) -> Hsla {
        match self.hooks.stance {
            Stance::Boxed => self.theme.surface,
            Stance::Ruled => self.theme.background,
        }
    }

    fn lying(&self) -> (Rems, Rems) {
        match self.hooks.stance {
            Stance::Boxed => (LYING_ROW, LYING_BAR),
            Stance::Ruled => (THIN_LYING_ROW, THIN_LYING_BAR),
        }
    }

    pub(super) fn face(&self, account: Option<&Value>) -> Option<Div> {
        let account = account?.as_u64()?;
        let faces = self.hooks.faces.as_ref();
        let wearer = faces.map_or_else(Wearer::unknown, |faces| faces.of(account));
        Some(design::face(wearer, FACE, &self.theme))
    }

    fn plays(&self, part: String) -> bool {
        self.surface.get().plays(part, self.app)
    }

    fn charted(
        &self,
        id: &str,
        props: &Map<String, Value>,
        frame: Frame,
        tall: Rems,
        reading: Option<Reading>,
        drawn: Option<AnyElement>,
    ) -> AnyElement {
        let surface = self.surface.get();
        let waited = surface.waited(id, drawn.is_some(), self.app);
        let title = text(props, "title").map(|title| self.headed(id, title));
        let head = match reading {
            None => title,
            Some(reading) => {
                let head = div().flex().flex_col().gap(space::XXS).children(title);
                Some(head.child(self.reading(reading)).into_any_element())
            }
        };
        let chart = div()
            .id(id.to_owned())
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(head);
        let Some(drawn) = drawn else {
            let frame = self.frame(id, frame, tall);
            let frame = match self.spec.complete {
                true => frame,
                false => frame.motion(design::pulses()),
            };
            return chart.child(frame).into_any_element();
        };
        let plot = div().id(format!("{id}-came")).w_full().child(drawn);
        if !waited {
            return chart.child(plot).into_any_element();
        }
        let leaves = self
            .frame(id, frame, tall)
            .absolute()
            .inset_0()
            .opacity(0.)
            .motion(fades_from(1., design::STROKE));
        let plot = plot.motion(fades_from(0., design::STROKE));
        let both = div().relative().w_full().child(plot).child(leaves);
        chart.child(both).into_any_element()
    }

    fn reading(&self, [value, place]: Reading) -> Div {
        let value = design::one_line(div(), &self.ladder)
            .flex_none()
            .max_w_full()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.foreground)
            .child(value);
        let place = (!place.is_empty()).then(|| {
            let place = design::one_line(div(), &self.ladder).child(place);
            place.text_color(self.theme.muted)
        });
        design::wraps(div().flex(), &self.ladder)
            .min_h(self.ladder.secondary.line_h())
            .gap_x(space::SM)
            .text_type(self.ladder.secondary)
            .child(value)
            .children(place)
    }

    fn pointed(&self, id: &str, is_drawn: impl FnOnce(Spot) -> bool) -> Option<Spot> {
        let surface = self.surface.get();
        surface.pointed(&self.in_its_place(id), is_drawn, self.app)
    }

    /// The points of a chart under a hand, as the kit's own charts are read
    /// (`crates/sdk/view/README.md`, "A person reads a chart point by point"): `at` is the spot a hand
    /// is at, `lands` says which spot a step to a place of the grid comes to, and `draws` makes the
    /// points of the grid's items.
    fn under_a_hand<Points: IntoIterator<Item = Stateful<Div>>>(
        &self,
        [id, grid]: [&str; 2],
        read: String,
        [columns, count]: [usize; 2],
        at: Option<Spot>,
        lands: impl Fn(usize) -> Option<Spot> + 'static,
        draws: impl FnOnce(design::Items) -> Points,
    ) -> Stateful<Div> {
        let picks = {
            let (surface, chart) = (self.surface.clone(), self.in_its_place(id));
            move |at: Option<Spot>, app: &mut App| {
                surface.update(app, |surface, cx| {
                    surface.point(&chart, at);
                    cx.notify();
                });
            }
        };
        let first = (0..count).find_map(&lands);
        let place = |[row, column]: Spot| row * columns + column;
        let [moves, hands, keys, leaves, blurs] = std::array::from_fn(|_| picks.clone());
        let points = design::composite(grid.to_owned(), Role::Grid, read)
            .grid(columns)
            .active(at.or(first).map_or(0, place), count)
            .on_move(move |to, _, app| {
                if let Some(to) = lands(to) {
                    moves(Some(to), app);
                }
            })
            .first(move |event, _, app| {
                let key = event.keystroke.key.as_str();
                let to = match (key, at) {
                    _ if event.keystroke.modifiers.modified() => return false,
                    ("escape", Some(_)) => None,
                    ("left" | "right" | "up" | "down" | "home", None) => first,
                    _ => return false,
                };
                keys(to, app);
                true
            });
        let points = match self.ladder.touch {
            true => points,
            false => {
                points.on_hand(move |to, _, app| hands(Some([to / columns, to % columns]), app))
            }
        };
        let items = points.items();
        let points = points.children(draws(items)).build();
        let points = design::focus_shown(points, &self.theme, |style| style);
        match self.ladder.touch {
            true => points.when(at.is_some(), |points| {
                points.on_mouse_down_out(move |_, _, app| leaves(None, app))
            }),
            false => points
                .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                .on_hover(move |is_over, _, app| {
                    if !is_over {
                        leaves(None, app);
                    }
                })
                .on_focus_within(move |is_within, _, app| {
                    if !is_within {
                        blurs(None, app);
                    }
                }),
        }
    }

    fn frame(&self, id: &str, frame: Frame, tall: Rems) -> Stateful<Div> {
        let fill = self.theme.border_strong;
        let comes = !self.spec.complete;
        let says = match comes {
            true => say!(chart_to_come),
            false => say!(no_data_yet),
        };
        let bar = || div().flex_none().bg(fill);
        let (row, thick) = self.lying();
        let shapes = div().size_full().flex();
        let shapes = match frame {
            Frame::Columns => shapes
                .items_end()
                .gap(space::XS)
                .children(TO_COME.map(|share| {
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(space::SM)
                        .child(bar().w_full().h(px(TO_COME_HEIGHT * share)))
                        .child(bar().w_1_2().h(SWATCH))
                })),
            Frame::Rows => shapes.flex_col().children(TO_COME.map(|share| {
                div()
                    .h(row)
                    .flex()
                    .items_center()
                    .gap(space::LG)
                    .child(bar().w(TIP * 3.).h(SWATCH))
                    .child(
                        div()
                            .flex_1()
                            .child(bar().w(gpui::relative(share)).h(thick)),
                    )
            })),
            Frame::Ring => {
                let ring = design::shares(&[(1., fill)], RING_SIDE, RING_WIDTH, None);
                shapes.items_center().child(ring)
            }
            Frame::Curve => {
                let values = TO_COME.map(|share| Some(f64::from(share)));
                let points = plotted([LINE_WIDTH, LINE_HEIGHT], &values, 0., 1.);
                let line = wire::CanvasShape::Path(design::bent(&points));
                let line = drawn(line, None, Some(stroke(fill, 2.5)));
                shapes.child(
                    view::canvas()
                        .w(px(LINE_WIDTH))
                        .h(px(LINE_HEIGHT))
                        .draw([line]),
                )
            }
        };
        div()
            .id(format!("{id}-to-come"))
            .role(Role::Group)
            .aria_label(says)
            .aria_busy(comes)
            .w_full()
            .h(tall)
            .overflow_hidden()
            .child(shapes)
    }

    pub(super) fn bar_graph(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let data = records(props, "data");
        let lies = text(props, "direction").as_deref() == Some("horizontal");
        let (frame, tall) = match lies {
            true => (Frame::Rows, self.lying().0 * TO_COME.len() as f32),
            false => (Frame::Columns, design::of_px(px(PLOT_HEIGHT))),
        };
        let drawn = (!data.is_empty()).then(|| match lies {
            true => self.lying_bars(id, props, &data),
            false => self.standing_bars(id, props, &data),
        });
        self.charted(id, props, frame, tall, None, drawn)
    }

    fn standing_bars(
        &self,
        id: &str,
        props: &Map<String, Value>,
        data: &[Map<String, Value>],
    ) -> AnyElement {
        let figures = figures(data);
        let top = figures.iter().copied().fold(1.0, f64::max);
        let columns = data
            .iter()
            .zip(&figures)
            .enumerate()
            .map(|(at, (point, figure))| {
                let part = format!("{id}-fill-{at}");
                let turn = self.plays(part.clone()).then_some(at);
                let shade = match self.hooks.stance {
                    Stance::Boxed => BAR_SHADES[at % BAR_SHADES.len()],
                    Stance::Ruled => RULED_SHADE,
                };
                let fill = div()
                    .id(part)
                    .w_full()
                    .min_h(px(4.))
                    .h(gpui::relative((figure / top).clamp(0.0, 1.0) as f32))
                    .bg(self.theme.primary.opacity(shade))
                    .motion(grows(flat(), turn));
                let name = self.caption(field_of(point, "label")).truncate();
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap(space::XXS)
                    .child(self.caption(value_of(point)))
                    .child(div().w_full().flex_1().flex().items_end().child(fill))
                    .child(div().w_full().min_w_0().flex().justify_center().child(name))
            });
        div()
            .id(format!("{id}-plot"))
            .role(Role::Image)
            .aria_label(read_out(props, &values_read(data)))
            .h(px(PLOT_HEIGHT))
            .flex()
            .items_end()
            .gap(space::XS)
            .children(columns)
            .into_any_element()
    }

    fn lying_bars(
        &self,
        id: &str,
        props: &Map<String, Value>,
        data: &[Map<String, Value>],
    ) -> AnyElement {
        let figures = figures(data);
        let top = figures.iter().copied().fold(f64::EPSILON, f64::max);
        let said: Vec<String> = data.iter().map(value_of).collect();
        let widest = said.iter().map(|said| said.chars().count()).max();
        let (row, thick) = self.lying();
        let each_over_its_bar = self.ladder.narrow;
        let names = data.iter().map(|point| {
            div()
                .min_h(row)
                .flex()
                .items_center()
                .gap(space::SM)
                .text_type(self.ladder.secondary)
                .text_color(self.theme.foreground)
                .children(self.face(point.get("account")))
                .child(
                    design::one_line(div(), &self.ladder)
                        .min_w_0()
                        .child(field_of(point, "label")),
                )
        });
        let bars = figures
            .iter()
            .zip(&said)
            .enumerate()
            .map(|(at, (figure, said))| {
                let part = format!("{id}-fill-{at}");
                let turn = self.plays(part.clone()).then_some(at);
                let bar = div()
                    .id(part)
                    .flex_none()
                    .min_w(px(2.))
                    .w(gpui::relative((figure / top).clamp(0., 1.) as f32))
                    .h(thick)
                    .bg(self.theme.primary)
                    .motion(grows(narrow(), turn));
                let value = design::counted(
                    format!("{id}-value-{at}"),
                    said.clone(),
                    self.ladder.secondary,
                    turn.map(grows_in_turn),
                );
                div()
                    .h(row)
                    .flex()
                    .items_center()
                    .child(bar)
                    .child(value.ml(px(VALUE_GAP)).text_color(self.theme.muted))
            });
        let plot = div()
            .id(format!("{id}-plot"))
            .role(Role::Image)
            .aria_label(read_out(props, &values_read(data)))
            .w_full();
        let beside = px(VALUE_GAP + VALUE_LETTER * widest.unwrap_or_default() as f32);
        if each_over_its_bar {
            let each = names.zip(bars).map(|(name, bar)| {
                let bar = div().pr(beside).child(bar);
                div().flex().flex_col().child(name).child(bar)
            });
            return plot.flex().flex_col().children(each).into_any_element();
        }
        plot.flex()
            .gap(space::LG)
            .child(
                div()
                    .flex_none()
                    .max_w(gpui::relative(LYING_NAMES))
                    .flex()
                    .flex_col()
                    .children(names),
            )
            .child(div().flex_1().min_w_0().pr(beside).children(bars))
            .into_any_element()
    }

    pub(super) fn donut_graph(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let data = records(props, "data");
        let figures = figures(&data);
        let whole: f64 = figures.iter().map(|figure| figure.max(0.)).sum();
        let tall = design::of_px(px(RING_SIDE));
        let drawn = (!data.is_empty()).then(|| self.donut(id, props, &data, &figures, whole));
        self.charted(id, props, Frame::Ring, tall, None, drawn)
    }

    fn donut(
        &self,
        id: &str,
        props: &Map<String, Value>,
        data: &[Map<String, Value>],
        figures: &[f64],
        whole: f64,
    ) -> AnyElement {
        let plays = self.plays(format!("{id}-ring"));
        let parts: Vec<(f32, Hsla)> = figures
            .iter()
            .enumerate()
            .map(|(at, figure)| {
                let share = figure.max(0.) / whole.max(f64::EPSILON);
                (share as f32, series_tone(&self.theme, at))
            })
            .collect();
        let empty = [(1., self.theme.surface_raised)];
        let around = match whole > 0. {
            true => &parts[..],
            false => &empty[..],
        };
        let total = text(props, "total").map(|total| {
            let role = design::Type {
                size: TOTAL,
                line: Some(TOTAL_LINE),
            };
            design::counted(format!("{id}-total"), total, role, plays.then_some(ROUND))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(self.theme.foreground)
        });
        let middle = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .children(total)
            .children(text(props, "caption").map(|caption| self.caption(caption)));
        let read = data.iter().zip(&parts).map(|(point, (share, _))| {
            let label = field_of(point, "label");
            format!("{label} {:.0}%", share * 100.)
        });
        let whole = ["total", "caption"].into_iter();
        let whole: Vec<String> = whole.filter_map(|name| text(props, name)).collect();
        let whole = (!whole.is_empty()).then(|| whole.join(" "));
        let read: Vec<String> = whole.into_iter().chain(read).collect();
        let ring = design::shares(around, RING_SIDE, RING_WIDTH, plays.then_some(ROUND));
        let row = (RING_SIDE / data.len().max(1) as f32).clamp(LEAST_RING_ROW, RING_ROW);
        let names = data
            .iter()
            .zip(&parts)
            .enumerate()
            .map(|(at, (point, (share, tone)))| {
                let timing = plays.then(|| grows_in_turn(at * 3));
                let percent = format!("{:.0}%", share * 100.);
                let name = div().flex_1().min_w_0().truncate();
                let line = div()
                    .id(format!("{id}-share-{at}"))
                    .h(px(row))
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .text_type(self.ladder.secondary)
                    .text_color(self.theme.foreground)
                    .child(div().flex_none().size(SWATCH).bg(*tone))
                    .child(name.child(field_of(point, "label")))
                    .child(
                        design::counted(
                            format!("{id}-percent-{at}"),
                            percent,
                            self.ladder.secondary,
                            timing.clone(),
                        )
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(self.theme.muted),
                    );
                match timing {
                    Some(timing) => line.motion(fades_from(0., timing)),
                    None => line.motion(design::stands()),
                }
            });
        div()
            .id(format!("{id}-plot"))
            .role(Role::Image)
            .aria_label(read_out(props, &read.join(", ")))
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::XL)
            .child(div().relative().flex_none().child(ring).child(middle))
            .child(
                div()
                    .flex_1()
                    .min_w(TIP * 5.)
                    .flex()
                    .flex_col()
                    .children(names),
            )
            .into_any_element()
    }

    pub(super) fn line_graph(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let data = records(props, "data");
        let series = texts(props, "series");
        let is_one = series.is_empty();
        let named = match is_one {
            true => LINE_HEIGHT,
            false => LINE_HEIGHT + RING_ROW,
        };
        let tall = design::of_px(px(named));
        let fields = match is_one {
            true => vec!["value".to_owned()],
            false => series.clone(),
        };
        let values = fields.iter().map(|name| {
            let figure = |point: &Map<String, Value>| point.get(name).and_then(expr::number);
            data.iter().map(figure).collect()
        });
        let values: Vec<Vec<Option<f64>>> = values.collect();
        let labels: Vec<String> = data.iter().map(|point| field_of(point, "label")).collect();
        let at = self.pointed(id, |[_, at]| at < data.len());
        let at = at.map(|[_, at]| at);
        let reading = match at {
            Some(at) if is_one => [figured_or_nothing(values[0][at]), labels[at].clone()],
            Some(at) => [labels[at].clone(), String::new()],
            None => {
                let line = |line: usize| series.get(line).map_or("", String::as_str);
                let place = |of: usize, at: usize| placed_at([line(of), &labels[at]]);
                highest(&values, place).unwrap_or_default()
            }
        };
        let drawn = (!data.is_empty()).then(|| {
            let lines = series.iter().map(|name| {
                let line = each_read(&data, |point| field_of(point, name));
                format!("{name}: {line}")
            });
            let read = match is_one {
                true => each_read(&data, |point| field_of(point, "value")),
                false => lines.collect::<Vec<_>>().join(". "),
            };
            let read = read_out(props, &read);
            let hand = at.map(|at| {
                div()
                    .id(format!("{id}-hand"))
                    .absolute()
                    .top(px(LINE_PAD))
                    .bottom(px(LINE_PAD))
                    .left(px(across(LINE_WIDTH, at, data.len()) - 0.5))
                    .w(px(1.))
                    .bg(self.theme.muted)
            });
            let plot = self.line_plot(id).children(hand);
            let plot = match is_one {
                true => plot.child(self.one_line(id, &values[0])),
                false => plot.children(self.lines_over_each_other(id, &values)),
            };
            let plot = plot.child(self.points_of_lines(id, read, &labels, &fields, &values, at));
            let named = (!is_one).then(|| self.names_of_lines(&series, &values, at));
            let under = labels.iter().enumerate().map(|(point, label)| {
                let label = self.caption(label.clone()).min_w_0().truncate();
                label.when(at == Some(point), |label| {
                    label.text_color(self.theme.foreground)
                })
            });
            let under = div()
                .w(px(LINE_WIDTH))
                .px(px(LINE_PAD))
                .flex()
                .justify_between()
                .when(data.len() == 1, |row| row.justify_center())
                .children(under);
            div()
                .id(format!("{id}-read"))
                .w_full()
                .overflow_x_scroll()
                .child(
                    div()
                        .w(px(LINE_WIDTH))
                        .flex()
                        .flex_col()
                        .gap(space::XS)
                        .children(named)
                        .child(plot)
                        .child(under),
                )
                .into_any_element()
        });
        self.charted(id, props, Frame::Curve, tall, Some(reading), drawn)
    }

    /// The points of the lines, each from halfway to the one before it to halfway to the next.
    fn points_of_lines(
        &self,
        id: &str,
        read: String,
        labels: &[String],
        fields: &[String],
        values: &[Vec<Option<f64>>],
        at: Option<usize>,
    ) -> Stateful<Div> {
        let count = labels.len();
        let edge = |at: usize| match at {
            0 => 0.,
            at if at == count => LINE_WIDTH,
            at => {
                [at - 1, at]
                    .map(|at| across(LINE_WIDTH, at, count))
                    .iter()
                    .sum::<f32>()
                    / 2.
            }
        };
        let is_one = fields.len() == 1;
        let said = |at: usize| {
            let each = fields.iter().zip(values).map(|(name, values)| {
                let value = figured_or_nothing(values[at]);
                match is_one {
                    true => value,
                    false => format!("{name} {value}"),
                }
            });
            let each: Vec<String> = each.collect();
            design::heard([format!("{} · {}", labels[at], each.join(" · "))])
        };
        let grid = format!("{id}-points");
        let points = self.under_a_hand(
            [id, &grid],
            read,
            [count, count],
            at.map(|at| [0, at]),
            |at| Some([0, at]),
            |items| {
                (0..count).map(move |at| {
                    let point = div()
                        .id(format!("{id}-point-{at}"))
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(edge(at)))
                        .w(px(edge(at + 1) - edge(at)));
                    items
                        .item(at, point, Role::GridCell)
                        .aria_label(said(at))
                        .consumes_click()
                })
            },
        );
        points.absolute().inset_0()
    }

    /// The name of each line by its colour, with room beside it for its value where the hand is.
    fn names_of_lines(
        &self,
        series: &[String],
        values: &[Vec<Option<f64>>],
        at: Option<usize>,
    ) -> Div {
        let role = self.ladder.secondary;
        let room = widest(values.iter().flatten().flatten().copied(), role);
        let names = series.iter().zip(values).enumerate();
        let names = names.map(|(line, (name, values))| {
            let value = at.and_then(|at| values[at]).map(figured);
            div()
                .flex()
                .items_center()
                .gap(space::XS)
                .text_type(role)
                .text_color(self.theme.foreground)
                .child(
                    div()
                        .flex_none()
                        .size(SWATCH)
                        .rounded_full()
                        .bg(series_tone(&self.theme, line)),
                )
                .child(name.clone())
                .child(
                    div()
                        .flex_none()
                        .min_w(room)
                        .font_weight(FontWeight::MEDIUM)
                        .children(value),
                )
        });
        div().flex().flex_wrap().gap(space::SM).children(names)
    }

    fn rules(&self) -> impl Iterator<Item = wire::CanvasCommand> {
        let ink = stroke(self.theme.border, 1.0);
        RULES.into_iter().map(move |share| {
            let y = LINE_PAD + (LINE_HEIGHT - 2.0 * LINE_PAD) * share;
            let rule = wire::CanvasShape::Line {
                from: [LINE_PAD, y],
                to: [LINE_WIDTH - LINE_PAD, y],
            };
            drawn(rule, None, Some(ink.clone()))
        })
    }

    fn line_plot(&self, id: &str) -> Stateful<Div> {
        let rules = view::canvas()
            .w(px(LINE_WIDTH))
            .h(px(LINE_HEIGHT))
            .draw(self.rules());
        div()
            .id(format!("{id}-plot"))
            .relative()
            .w(px(LINE_WIDTH))
            .h(px(LINE_HEIGHT))
            .overflow_hidden()
            .child(rules)
    }

    fn one_line(&self, id: &str, figures: &[Option<f64>]) -> Stateful<Div> {
        let known = || figures.iter().flatten().copied();
        let top = known().fold(f64::MIN, f64::max);
        let bottom = known().fold(f64::MAX, f64::min);
        let points = plotted([LINE_WIDTH, LINE_HEIGHT], figures, bottom, top);
        let curve = design::bent(&points);
        let floor = LINE_HEIGHT - LINE_PAD;
        let ends = points.first().zip(points.last());
        let area = ends.filter(|_| points.len() > 1).map(|(first, last)| {
            let mut outline = curve.clone();
            outline.extend([
                wire::CanvasSegment::Line([last[0], floor]),
                wire::CanvasSegment::Line([first[0], floor]),
                wire::CanvasSegment::Close,
            ]);
            let shade = self.theme.primary.opacity(0.15);
            drawn(wire::CanvasShape::Path(outline), Some(shade), None)
        });
        let line = (points.len() > 1).then(|| {
            let ink = stroke(self.theme.primary, 2.0);
            drawn(wire::CanvasShape::Path(curve), None, Some(ink))
        });
        let dots = points.iter().map(|point| {
            let dot = wire::CanvasShape::Circle {
                center: *point,
                radius: 3.5,
            };
            drawn(dot, Some(self.theme.primary), None)
        });
        let line = view::canvas()
            .w(px(LINE_WIDTH))
            .h(px(LINE_HEIGHT))
            .draw(area.into_iter().chain(line).chain(dots));
        match self.plays(format!("{id}-line")) {
            true => design::wipes_in("line", line, DRAWS),
            false => div().id("line").absolute().inset_0().child(line),
        }
    }

    fn lines_over_each_other(
        &self,
        id: &str,
        values: &[Vec<Option<f64>>],
    ) -> impl Iterator<Item = Stateful<Div>> {
        let all = || values.iter().flatten().flatten().copied();
        let top = round_top(all().fold(0., f64::max));
        let bottom = all().fold(0., f64::min);
        let plays = self.plays(format!("{id}-lines"));
        values.iter().enumerate().rev().map(move |(at, values)| {
            let area = [LINE_WIDTH, LINE_HEIGHT];
            let points = plotted(area, values, bottom, top);
            let ink = Ink {
                tone: series_tone(&self.theme, at),
                width: 2.5,
                dot: 4.5,
                halo: Some((6.5, self.ground())),
            };
            design::trail(("series", at), &points, area, ink, plays.then_some(DRAWS))
        })
    }

    pub(super) fn heat_map(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let rows = texts(props, "rows");
        let columns = texts(props, "columns");
        let values: Vec<Vec<Option<f64>>> = props
            .get("values")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|row| {
                let cells = row.as_array().into_iter().flatten();
                cells.map(expr::number).collect()
            })
            .collect();
        let width = match values.iter().map(Vec::len).max() {
            None | Some(0) => 0,
            Some(longest) => longest.max(columns.len()),
        };
        let place = |row: usize, column: usize| {
            let name = |names: &[String], at: usize| names.get(at).cloned().unwrap_or_default();
            placed_at([&name(&rows, row), &name(&columns, column)])
        };
        let is_empty = |value: &Option<f64>| value.is_none_or(|value| value == 0.);
        let rests = match values.iter().flatten().all(is_empty) {
            _ if width == 0 => Reading::default(),
            true => [design::capital(say!(nothing_in_any_cell)), String::new()],
            false => {
                let [value, place] = highest(&values, place).unwrap_or_default();
                [value, text(props, "peak").unwrap_or(place)]
            }
        };
        let has = |[row, column]: Spot| values.get(row).is_some_and(|cells| column < cells.len());
        let at = self.pointed(id, has);
        let reading = match at {
            Some([row, column]) => [figured_or_nothing(values[row][column]), place(row, column)],
            None => rests.clone(),
        };
        let tall = self.heat_row() * 8.;
        let map = Heat {
            rows: &rows,
            columns: &columns,
            values: &values,
            width,
            at,
        };
        let drawn = (width > 0).then(|| self.heat(id, props, &rests, map));
        self.charted(id, props, Frame::Rows, tall, Some(reading), drawn)
    }

    fn heat_row(&self) -> Rems {
        match self.ladder.touch {
            true => HEAT_ROW_UNDER_A_FINGER,
            false => HEAT_ROW,
        }
    }

    fn heat(
        &self,
        id: &str,
        props: &Map<String, Value>,
        rests: &Reading,
        map: Heat<'_>,
    ) -> AnyElement {
        let Heat {
            rows,
            columns,
            values,
            width,
            at,
        } = map;
        let named = |names: &[String], at: usize| names.get(at).cloned().unwrap_or_default();
        let known = || values.iter().flatten().flatten().copied();
        let top = known().fold(f64::EPSILON, f64::max);
        let is_read = width <= MOST_COLUMNS_READ;
        let deepest = match is_read {
            true => HEAT_UNDER_A_NUMBER,
            false => 1.,
        };
        let role = self.ladder.caption;
        let room = widest(known(), role);
        let number = |value: f64| {
            let tone = match value == 0. {
                true => self.theme.muted,
                false => self.theme.foreground,
            };
            div()
                .flex_none()
                .min_w(room)
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_type(role)
                .text_color(tone)
                .child(figured(value))
        };
        let plays = self.plays(format!("{id}-heat"));
        let cell = |row: usize, column: usize, value: Option<f64>| {
            let depth = value.map_or(0., |value| (value / top).clamp(0., 1.));
            let empty = self.theme.surface_raised;
            let hand = (at == Some([row, column])).then(|| {
                let frame = div().id(format!("{id}-hand"));
                let frame = frame.absolute().inset_0().border_1();
                frame.border_color(self.theme.foreground)
            });
            // a number wider than its cell goes to a second line, which nobody sees: a view does
            // not know how wide a cell is
            let first_line = is_read.then(|| div().flex_none().w(px(0.)).h_full());
            let cell = div()
                .id(format!("{id}-cell-{row}-{column}"))
                .relative()
                .flex_1()
                .min_w_0()
                .mx(px(HEAT_GAP / 2.))
                .flex()
                .flex_wrap()
                .justify_center()
                .overflow_hidden()
                .children(first_line)
                .children(value.filter(|_| is_read).map(number))
                .children(hand);
            if depth <= HEAT_LEAST {
                return cell.bg(empty);
            }
            let shade = (0.1 + 0.9 * depth) * deepest;
            let shade = self.theme.highlight.opacity(shade as f32);
            let filled = self.theme.background.blend(empty).blend(shade);
            let pose = Pose {
                style: Some(StyleRefinement::default().bg(empty)),
                ..Default::default()
            };
            let timing = Timing {
                delay_ms: (HEAT_STEP_MS * (row + column) as f32) as u32,
                ..design::ARRIVE
            };
            let comes = match plays {
                true => comes_from(pose, timing),
                false => design::stands(),
            };
            cell.bg(filled).motion(comes)
        };
        let tall = self.heat_row();
        let lines = |items: design::Items| {
            let line = move |(row, values): (usize, &Vec<Option<f64>>)| {
                let without = (width - values.len()) as f32 / width as f32;
                let rest = (without > 0.).then(|| {
                    let rest = div().id("rest").flex_none();
                    rest.w(gpui::relative(without))
                });
                let cells = values.iter().enumerate().map(|(column, value)| {
                    let index = row * width + column;
                    let place = placed_at([&named(rows, row), &named(columns, column)]);
                    let said = format!("{place} · {}", figured_or_nothing(*value));
                    items
                        .item(index, cell(row, column, *value), Role::GridCell)
                        .aria_label(design::heard([said]))
                        .consumes_click()
                });
                div()
                    .id(("row", row))
                    .h(tall)
                    .py(px(1.))
                    .flex()
                    .children(cells)
                    .children(rest)
            };
            values.iter().enumerate().map(line).collect::<Vec<_>>()
        };
        let each_row = values.iter().enumerate().filter_map(|(row, values)| {
            let filled = values.iter().flatten().copied().filter(|value| *value > 0.);
            let most = filled.reduce(f64::max)?;
            let as_deep = values.iter().enumerate();
            let as_deep = as_deep.filter(|(_, value)| **value == Some(most));
            let as_deep: Vec<String> = as_deep.map(|(column, _)| named(columns, column)).collect();
            let (row, column) = (named(rows, row), design::listed(&as_deep));
            let value = figured(most);
            Some(say!(row_most_at_column_value, row, column, value))
        });
        let told = std::iter::once(rests.join(" · ")).chain(each_row);
        let told = read_out(props, &design::heard(told));
        let lens: Vec<usize> = values.iter().map(Vec::len).collect();
        let lands = move |to: usize| {
            let (row, column) = (to / width, to % width);
            let last = lens.get(row)?.checked_sub(1)?;
            Some([row, column.min(last)])
        };
        let grid = format!("{id}-plot");
        let area = [width, values.len() * width];
        let cells = self.under_a_hand([id, &grid], told, area, at, lands, lines);
        let cells = cells.p(px(RING_ROOM)).flex().flex_col();

        let under_the_hand = |name: Div, is_there: bool| match is_there {
            true => name.text_color(self.theme.foreground),
            false => name,
        };
        let names = rows.iter().enumerate().map(|(row, name)| {
            let name = self.caption(name.clone()).min_w_0().truncate();
            let name = under_the_hand(name, at.is_some_and(|[at, _]| at == row));
            div().h(tall).flex().items_center().child(name)
        });
        let below = match is_read {
            true => div()
                .flex()
                .children(columns.iter().enumerate().map(|(column, name)| {
                    let name = self.caption(name.clone()).flex_none().text_center();
                    let name = name.w(gpui::relative(1. / width as f32));
                    under_the_hand(name, at.is_some_and(|[_, at]| at == column))
                })),
            false => {
                let every = columns.len().div_ceil(COLUMN_NAMES).max(1);
                let names = columns.iter().enumerate().step_by(every);
                let names = names.map(|(column, name)| {
                    self.caption(name.clone())
                        .absolute()
                        .left(gpui::relative(column as f32 / width as f32))
                        .whitespace_nowrap()
                });
                div().relative().h(role.line_h()).children(names)
            }
        };
        div()
            .w_full()
            .flex()
            .gap(space::SM)
            .child(
                div()
                    .flex_none()
                    .max_w(gpui::relative(HEAT_NAMES))
                    .pt(px(RING_ROOM))
                    .flex()
                    .flex_col()
                    .children(names),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(HEAT_COLUMN * width as f32)
                    .flex()
                    .flex_col()
                    .gap(space::XXS)
                    .child(cells)
                    .child(below.mx(px(RING_ROOM))),
            )
            .into_any_element()
    }

    pub(super) fn barred_table(
        &self,
        id: &str,
        columns: &[String],
        rows: &[Vec<String>],
        bars: &Map<String, Value>,
        accounts: &[Value],
        scope: &Scope,
    ) -> AnyElement {
        let figures = columns.iter().map(|name| {
            let said = bars.get(name)?.as_array()?;
            let of_a_row = (0..rows.len()).map(|row| said.get(row).and_then(expr::number));
            Some(of_a_row.collect::<Vec<_>>())
        });
        let figures: Vec<Option<Vec<Option<f64>>>> = figures.collect();
        let barred = figures
            .iter()
            .enumerate()
            .filter(|(_, bars)| bars.is_some());
        let barred: Vec<usize> = barred.map(|(column, _)| column).collect();
        let cell = |row: usize, column: usize| rows[row].get(column).map_or("", String::as_str);
        let ordered = self.surface.get().local(id);
        let by = ordered.as_ref().and_then(|by| by.get("column")?.as_u64());
        let by = by.map(|by| by as usize).filter(|by| *by < columns.len());
        let is_reversed = ordered
            .as_ref()
            .and_then(|by| by.get("reversed")?.as_bool());
        let is_reversed = is_reversed.unwrap_or_default();
        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some(by) = by {
            let without = match is_reversed {
                true => f64::INFINITY,
                false => f64::NEG_INFINITY,
            };
            order.sort_by(|one, other| {
                let ordering = match &figures[by] {
                    Some(figures) => {
                        let [one, other] = [one, other].map(|row| figures[*row].unwrap_or(without));
                        other.total_cmp(&one)
                    }
                    None => cell(*one, by).cmp(cell(*other, by)),
                };
                match is_reversed {
                    true => ordering.reverse(),
                    false => ordering,
                }
            });
        }
        let shown_by = by.or(barred.first().copied());
        let heads = columns.iter().enumerate().map(|(column, name)| {
            let is_by = by == Some(column);
            let is_number = figures[column].is_some();
            let turns = is_by & !is_reversed;
            let next = json!({ "column": column, "reversed": turns });
            let says = Effect::Say(say!(
                ordered_by_name_turns,
                name,
                turns = order_read(is_number, turns)
            ));
            let stands = is_by.then(|| order_read(is_number, is_reversed));
            let effects = vec![Effect::Local(id.to_owned(), next), says];
            let tone = match is_by {
                true => self.theme.foreground,
                false => self.theme.muted,
            };
            let falls = is_number != (is_by & is_reversed);
            let glyph = match falls {
                true => "arrow-down",
                false => "arrow-up",
            };
            let arrow = (shown_by == Some(column)).then(|| {
                let opacity = if is_by { 1. } else { UNPRESSED };
                design::icon(glyph, design::text::CAPTION)
                    .text_color(self.theme.foreground.opacity(opacity))
            });
            let press = design::hit(
                format!("{id}-by-{column}"),
                self.ladder.hit,
                BARRED_ROW,
                px(0.),
                &self.ladder,
            )
            .role(Role::Button)
            .aria_label(say!(order_by_name, name))
            .when_some(stands, |head, stands| head.aria_description(stands))
            .focusable()
            .on_click(self.click(effects, Vec::new(), scope))
            .consumes_click();
            let press = design::focus_shown(press, &self.theme, |style| style);
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h(BARRED_ROW)
                .flex()
                .items_center()
                .gap(space::XXS)
                .text_type(self.ladder.caption)
                .font_weight(FontWeight::MEDIUM)
                .text_color(tone)
                .child(div().min_w_0().truncate().child(name.clone()))
                .children(arrow)
                .child(press)
        });
        let top = |figures: &[Option<f64>]| {
            let known = figures.iter().flatten().copied();
            known.fold(f64::EPSILON, f64::max)
        };
        let tops = figures.iter().map(|bars| bars.as_deref().map_or(1., top));
        let tops: Vec<f64> = tops.collect();
        let is_read_down = self.ladder.narrow;
        let lines = order.into_iter().map(|row| {
            let cells = (0..columns.len()).map(|column| {
                let read = under_its_head(columns, column, cell(row, column));
                let shown = match (is_read_down, &read) {
                    (true, Some(read)) => read.clone(),
                    _ => cell(row, column).to_owned(),
                };
                let words = design::one_line(div(), &self.ladder)
                    .relative()
                    .min_w_0()
                    .child(shown);
                let slot = div()
                    .id(format!("{id}-cell-{row}-{column}"))
                    .when_some(read, design::read_as)
                    .relative()
                    .map(|slot| match is_read_down {
                        true => slot.w_full().min_h(BARRED_ROW),
                        false => slot.flex_1().min_w_0().h_full(),
                    })
                    .flex()
                    .items_center();
                let face = self.face(accounts.get(row).filter(|_| column == 0));
                let slot = slot.gap(space::SM).children(face);
                let Some(place) = barred.iter().position(|barred| *barred == column) else {
                    return slot.child(words);
                };
                let figures = figures[column].as_deref().unwrap_or_default();
                let words = words.pl(space::SM).font_weight(FontWeight::MEDIUM);
                let Some(figure) = figures.get(row).copied().flatten() else {
                    return slot.child(words);
                };
                let share = (figure / tops[column]).clamp(0., 1.) as f32;
                let part = format!("{id}-bar-{row}-{column}");
                let turn = self.plays(part.clone()).then_some(row + 2 * place);
                let bar = div()
                    .id(part)
                    .min_w(px(2.))
                    .w(gpui::relative(share))
                    .h(BARRED_BAR)
                    .bg(series_tone(&self.theme, place).opacity(BARRED_TINT))
                    .motion(grows(narrow(), turn));
                let track = div()
                    .absolute()
                    .inset_0()
                    .pr(space::SM)
                    .flex()
                    .items_center();
                slot.child(track.child(bar)).child(words)
            });
            div()
                .id(format!("{id}-row-{row}"))
                .role(Role::Row)
                .flex()
                .map(|row| match is_read_down {
                    true => row.flex_col(),
                    false => row.h(BARRED_ROW),
                })
                .border_t_1()
                .border_color(self.theme.border)
                .text_type(self.ladder.secondary)
                .text_color(self.theme.foreground)
                .motion(slides_in(TRADES_PLACES))
                .children(cells)
        });
        div()
            .id(format!("{id}-grid"))
            .w_full()
            .flex()
            .flex_col()
            .child(div().flex().children(heads))
            .children(lines)
            .into_any_element()
    }

    pub(super) fn unknown(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
    ) -> AnyElement {
        let said = say!(kind_needs_newer_version_of, kind = element.kind);
        let words = ["title", "label", "text", "value"].map(|name| text(props, name));
        let points = records(props, "data");
        let points = points.iter().map(|point| {
            let (label, value) = (field_of(point, "label"), field_of(point, "value"));
            self.muted(format!("{label} {value}"))
        });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .children(words.into_iter().flatten().map(|words| self.title(words)))
            .children(points)
            .child(self.caption(said))
            .into_any_element()
    }
}

fn series_tone(theme: &Theme, place: usize) -> Hsla {
    let tones = [
        theme.highlight,
        theme.foreground,
        theme.warning,
        theme.success,
    ];
    let round = place / tones.len();
    tones[place % tones.len()].opacity(1. / (round + 1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plots_top_is_the_next_number_its_rules_divide() {
        assert_eq!(round_top(11.), 12.);
        assert_eq!(round_top(40.), 40.);
        assert_eq!(round_top(41.), 60.);
        assert_eq!(round_top(0.), 1.);
    }

    #[test]
    fn a_series_keeps_its_colour_whatever_accent_a_person_picked() {
        for dark in [false, true] {
            let lines = |accent| {
                let look = design::Look {
                    accent,
                    ..Default::default()
                };
                let theme = Theme::of(dark, &look.palette(dark), look.strong());
                [0, 1, 2, 3].map(|place| series_tone(&theme, place))
            };
            for accent in design::look::Accent::ALL {
                assert_eq!(lines(*accent), lines(Default::default()), "{accent:?}");
            }
        }
    }
}
