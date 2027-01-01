//! The catalog drawn: each json-render component as the design kit draws it, under a pointer and
//! under a finger alike, its events running the surface's actions, and an op held on an approval
//! card until the reader approves it.
use std::cell::RefCell;
use std::rc::Rc;

use serde_json::{Map, Value, json};
use view::accesskit::Action;
use view::described;
use view::design::{self, Kind, Ladder, space};
use view::faces::Faces;
use view::methods::{Description, Value as Named};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea, wire};

use crate::catalog;
use crate::expr::{self, Scope};
use crate::live::Absent;
use crate::settled::Settled;
use crate::spec::{Element, Spec};
use crate::surface::{APPROVAL, Effect, Shows, Surface, WITHHELD_APPROVAL};
use json_render_spec::{PropKind, overrun, paths_meet, value_reads};

mod charts;

/// How a screen stands in what draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    /// Each card in a box of its own.
    #[default]
    Boxed,
    /// Whole between two rules, no card in a box, and a chart's bars in one tone, a lying one's thin.
    Ruled,
}

/// What the place a screen is drawn in says of it: how it stands there, when its text was written,
/// in milliseconds, where that place knows, its own name, where one screen has several places, and
/// whether whoever wrote it there asks its reader, who may say no, as a message does and a document
/// does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting<'a> {
    pub stance: Stance,
    pub written: Option<u64>,
    pub place: Option<&'a str>,
    pub asks_its_reader: bool,
}

/// What a hosting view lends a spec beyond itself, and how the spec stands in it.
#[derive(Clone, Default)]
pub struct Hooks {
    pub stance: Stance,
    /// sends an op the reader approved; with none, the card says this view sends no ops
    pub submit: Option<Submit>,
    /// asks its program what an op held for approval does; with none, the card shows it as written
    pub describe: Option<Describe>,
    /// whose face stands for an account the spec names; with none, each is one nobody knows
    pub faces: Option<Faces>,
    /// when the place the spec stands in was written, in milliseconds, where that place knows
    pub written: Option<u64>,
    pub place: Option<String>,
    /// whether an op it offers is asked of its reader, who may reject it
    pub asks_its_reader: bool,
}

/// Sends an approved op as the reader.
pub type Submit = Rc<dyn Fn(OpRequest, &mut Window, &mut App)>;

pub type Describe = Rc<dyn Fn(OpRequest, &mut App)>;

/// An op a spec asks to send: the program's name and the op as JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct OpRequest {
    pub program: String,
    pub op: Value,
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

struct Draw<'a> {
    app: &'a App,
    surface: Entity<Surface>,
    key: String,
    place: String,
    spec: Rc<Spec>,
    state: Rc<Value>,
    absent: Vec<(String, Absent)>,
    answers_overrun: Option<catalog::Issue>,
    ladder: Ladder,
    theme: Theme,
    hooks: Hooks,
    alerts: RefCell<Vec<String>>,
}

pub fn render(
    surface: &Entity<Surface>,
    key: &str,
    source: &str,
    ladder: &Ladder,
    theme: &Theme,
    hooks: &Hooks,
    cx: &mut App,
) -> AnyElement {
    let spec = surface.update(cx, |surface, _| surface.hydrate(source));
    let state = surface.get().state();
    let asks = !spec.queries.is_empty();
    let open = asks.then(|| spec.withheld.open(&state));
    let draw = Draw {
        app: cx,
        surface: surface.clone(),
        key: key.to_owned(),
        place: hooks.place.clone().unwrap_or_else(|| key.to_owned()),
        spec: spec.clone(),
        state: state.clone(),
        absent: surface.get().absent(),
        answers_overrun: asks.then(|| overrun(&spec, &state)).flatten(),
        ladder: *ladder,
        theme: *theme,
        hooks: hooks.clone(),
        alerts: RefCell::default(),
    };
    let its_own = overrun(&spec, open.as_ref().unwrap_or(&state));
    let body = match (its_own, spec.root.as_deref()) {
        (Some(issue), _) if spec.complete => Some(draw.issue(key, &[issue])),
        (None, Some(root)) => draw.element(root, &Scope::default(), &mut Vec::new(), false),
        _ => None,
    }
    .or_else(|| draw.undrawn(source));
    let told = surface.get().told(&draw.alerts.borrow(), draw.app);
    let screen = match (hooks.stance, &body) {
        (Stance::Ruled, Some(_)) => design::ruled(theme).py(space::LG),
        _ => div().w_full().flex().flex_col(),
    };
    screen
        .id(format!("{key}-spec"))
        .relative()
        .gap(space::SM)
        .children(body)
        .children(
            [false, true]
                .map(|withheld| draw.approval(withheld))
                .into_iter()
                .flatten(),
        )
        .children(draw.notice())
        .children(draw.standing())
        .children(told)
        .into_any_element()
}

fn change<R>(
    surface: &Entity<Surface>,
    app: &mut App,
    change: impl FnOnce(&mut Surface) -> R,
) -> R {
    surface.update(app, |surface, cx| {
        let changed = change(surface);
        surface.keep(&cx.host());
        cx.notify();
        changed
    })
}

/// What an event on a drawn screen runs: its actions and the ops they send. A card or a dialog that
/// comes of it takes the keys, since it stands away from what was pressed.
#[derive(Clone)]
struct Runs {
    surface: Entity<Surface>,
    hooks: Hooks,
    place: String,
}

impl Runs {
    fn run(
        &self,
        window: &mut Window,
        app: &mut App,
        act: impl FnOnce(&mut Surface) -> Vec<OpRequest>,
    ) {
        let waited = self.surface.get().waits_for_its_reader();
        for op in change(&self.surface, app, act) {
            match &self.hooks.submit {
                Some(submit) => submit(op, window, app),
                None => change(&self.surface, app, |surface| {
                    surface.offer_again(&op);
                    surface.tell(say!(this_view_sends_no_ops));
                }),
            }
        }
        let unasked = self.surface.get().unasked_op();
        if let (Some(describe), Some(op)) = (&self.hooks.describe, unasked) {
            describe(op, app);
        }
        let waits = self.surface.get().waits_for_its_reader();
        let came = waits.into_iter().find(|waits| !waited.contains(waits));
        if let Some(came) = came {
            window.focus(format!("{}-{came}", self.place));
        }
    }
}

fn text(props: &Map<String, Value>, name: &str) -> Option<String> {
    props
        .get(name)
        .filter(|value| !value.is_null())
        .map(expr::to_text)
}

fn under_its_head(columns: &[String], column: usize, words: &str) -> Option<String> {
    let head = columns.get(column).filter(|_| column > 0)?;
    let says_both = !(head.is_empty() | words.is_empty());
    says_both.then(|| format!("{head}: {words}"))
}

fn at_right() -> Div {
    div().self_stretch().flex().justify_end().gap(space::SM)
}

fn beside() -> Div {
    div().flex().flex_wrap().items_center().gap(space::SM)
}

fn cell_that_wraps(id: impl Into<ElementId>) -> Stateful<Div> {
    div().id(id).min_w_0().flex().flex_col()
}

fn cell_taking_the_room_left(id: impl Into<ElementId>) -> Stateful<Div> {
    cell_that_wraps(id).flex_1()
}

fn number(props: &Map<String, Value>, name: &str) -> Option<f64> {
    props.get(name).and_then(expr::number)
}

fn flag(props: &Map<String, Value>, name: &str) -> Option<bool> {
    props.get(name).and_then(Value::as_bool)
}

fn texts(props: &Map<String, Value>, name: &str) -> Vec<String> {
    props
        .get(name)
        .and_then(Value::as_array)
        .map(|items| items.iter().map(expr::to_text).collect())
        .unwrap_or_default()
}

fn records(props: &Map<String, Value>, name: &str) -> Vec<Map<String, Value>> {
    props
        .get(name)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_object().cloned())
                .collect()
        })
        .unwrap_or_default()
}

fn field_of(record: &Map<String, Value>, name: &str) -> String {
    record.get(name).map(expr::to_text).unwrap_or_default()
}

fn length(spoken: &str) -> Option<gpui::Length> {
    let spoken = spoken.trim();
    if let Some(percent) = spoken.strip_suffix('%') {
        let fraction = percent.trim().parse::<f32>().ok()? / 100.0;
        return Some(gpui::relative(fraction).into());
    }
    if let Some(rem) = spoken.strip_suffix("rem") {
        return Some(rems(rem.trim().parse::<f32>().ok()?).into());
    }
    let pixels = spoken.strip_suffix("px").unwrap_or(spoken);
    Some(px(pixels.trim().parse::<f32>().ok()?).into())
}

fn spans_its_column(kind: &str) -> bool {
    matches!(
        kind,
        "Card"
            | "Stack"
            | "Grid"
            | "Tabs"
            | "Accordion"
            | "Collapsible"
            | "Dialog"
            | "Drawer"
            | "Carousel"
            | "Table"
            | "Alert"
            | "Progress"
            | "Input"
            | "Textarea"
            | "Select"
            | "Radio"
            | "Slider"
            | "BarGraph"
            | "DonutGraph"
            | "LineGraph"
            | "HeatMap"
    )
}

fn narrows_to_its_row(kind: &str) -> bool {
    matches!(
        kind,
        "Text" | "Heading" | "Metric" | "Spinner" | "Tooltip" | "Checkbox" | "Switch"
    )
}

const MOST_STARS: f64 = 10.;

fn grouped(whole: f64) -> String {
    let digits = format!("{:.0}", whole.abs().trunc());
    let sign = if whole < 0.0 { "-" } else { "" };
    format!("{sign}{}", crate::directives::grouped(&digits))
}

fn formatted(value: &Value, format: Option<&str>) -> String {
    let Some(figure) = expr::number(value) else {
        return expr::to_text(value);
    };
    let fraction = (figure.fract() * 100.0).round().abs();
    let cents = match fraction == 0.0 {
        true => String::new(),
        false => format!(".{fraction:02}"),
    };
    match format {
        Some("currency") => format!("${}{cents}", grouped(figure)),
        Some("percent") => format!("{}%", expr::to_text(value)),
        Some("number") => format!("{}{cents}", grouped(figure)),
        _ => expr::to_text(value),
    }
}

fn lucide_file(name: &str) -> String {
    let renamed = match name {
        "AlertTriangle" => Some("triangle-alert"),
        "AlertCircle" => Some("circle-alert"),
        "CheckCircle" => Some("circle-check"),
        "XCircle" => Some("circle-x"),
        "Trash2" => Some("trash"),
        "Filter" => Some("funnel"),
        _ => None,
    };
    if let Some(file) = renamed {
        return file.to_owned();
    }
    let mut file = String::new();
    let mut prior: Option<char> = None;
    for letter in name.chars() {
        let breaks = match prior {
            Some(prior) if letter.is_ascii_uppercase() => {
                prior.is_ascii_lowercase() || prior.is_ascii_digit()
            }
            Some(prior) if letter.is_ascii_digit() => prior.is_ascii_alphabetic(),
            _ => false,
        };
        if breaks {
            file.push('-');
        }
        file.push(letter.to_ascii_lowercase());
        prior = Some(letter);
    }
    file
}

fn stroke(color: Hsla, width: f32) -> wire::CanvasStroke {
    wire::CanvasStroke {
        color,
        width,
        cap: wire::CanvasLineCap::Round,
        join: wire::CanvasLineJoin::Round,
        dash: Vec::new(),
        dash_offset: 0,
    }
}

fn drawn(
    shape: wire::CanvasShape,
    fill: Option<Hsla>,
    stroke: Option<wire::CanvasStroke>,
) -> wire::CanvasCommand {
    wire::CanvasCommand::Draw {
        shape,
        fill,
        even_odd: false,
        stroke,
    }
}

fn figures(data: &[Map<String, Value>]) -> Vec<f64> {
    data.iter()
        .map(|point| point.get("value").and_then(expr::number).unwrap_or(0.0))
        .collect()
}

/// Whether an element of this kind is read in no narrow column.
fn needs_width(kind: &str) -> bool {
    matches!(
        kind,
        "BarGraph" | "DonutGraph" | "LineGraph" | "HeatMap" | "Table" | "Carousel"
    )
}

const WIDE_W: f32 = 280.;
const FIGURE_W: f32 = 140.;

/// Whether every cell of a column is an amount, such as $912,300 or 12%, which stands at the right so
/// that its digits are over each other.
fn holds_amounts(rows: &[Vec<String>], at: usize) -> bool {
    let mut cells = rows.iter().filter_map(|row| row.get(at));
    let is_one = |cell: &&String| {
        let digits = cell.trim_start_matches(['-', '−', '+']);
        let is_of_it = |c: char| c.is_ascii_digit() | "$€£¥₩%,. ".contains(c);
        digits.contains(|c: char| c.is_ascii_digit()) & digits.chars().all(is_of_it)
    };
    cells.clone().any(|cell| !cell.is_empty()) & cells.all(|cell| cell.is_empty() | is_one(&cell))
}

impl Draw<'_> {
    fn id(&self, key: &str, scope: &Scope) -> String {
        let suffix = scope
            .base
            .as_deref()
            .map(|base| base.replace('/', "-"))
            .unwrap_or_default();
        format!("{}-{key}{suffix}", self.key)
    }

    fn in_its_place(&self, id: &str) -> String {
        let within = id.strip_prefix(&self.key).unwrap_or(id);
        format!("{}{within}", self.place)
    }

    fn runs(&self) -> Runs {
        Runs {
            surface: self.surface.clone(),
            hooks: self.hooks.clone(),
            place: self.place.clone(),
        }
    }

    fn act(&self, effects: Vec<Effect>, bindings: Vec<Value>, scope: &Scope) -> Act {
        let (runs, scope) = (self.runs(), scope.clone());
        Rc::new(move |window, app| {
            runs.run(window, app, |surface| {
                surface.handle(&effects, &bindings, &scope)
            });
        })
    }

    fn click(
        &self,
        effects: Vec<Effect>,
        bindings: Vec<Value>,
        scope: &Scope,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let act = self.act(effects, bindings, scope);
        move |_, window, app| act(window, app)
    }

    fn on(element: &Element, event: &str) -> Vec<Value> {
        element.on.get(event).cloned().unwrap_or_default()
    }

    fn bound(element: &Element, prop: &str, scope: &Scope) -> Option<String> {
        expr::bindings(&element.props, scope)
            .get(prop)
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    fn current(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        prop: &str,
        scope: &Scope,
    ) -> Value {
        let held = match Self::bound(element, prop, scope) {
            Some(_) => None,
            None => self.surface.get().local(id),
        };
        held.or_else(|| props.get(prop).cloned())
            .unwrap_or(Value::Null)
    }

    fn write(id: &str, element: &Element, prop: &str, scope: &Scope, value: Value) -> Effect {
        match Self::bound(element, prop, scope) {
            Some(path) => Effect::State(path, value),
            None => Effect::Local(id.to_owned(), value),
        }
    }

    fn element(
        &self,
        key: &str,
        scope: &Scope,
        trail: &mut Vec<String>,
        in_row: bool,
    ) -> Option<AnyElement> {
        if trail.iter().any(|seen| seen == key) {
            return None;
        }
        let element = self.spec.elements.get(key)?;
        let withheld = self.spec.withheld.contains(key);
        let own = (withheld != scope.withheld).then(|| Scope {
            withheld,
            ..scope.clone()
        });
        let scope = own.as_ref().unwrap_or(scope);
        if let Some(issue) = self.answers_overrun.as_ref().filter(|_| withheld) {
            let said = std::slice::from_ref(issue);
            let id = self.id(key, scope);
            return self.spec.complete.then(|| self.issue(&id, said));
        }
        let filters_items =
            element.repeat.is_some() & element.visible.as_ref().is_some_and(expr::uses_item);
        let visible = element
            .visible
            .as_ref()
            .filter(|_| !filters_items)
            .is_none_or(|condition| expr::holds(condition, &self.state, scope));
        if !visible {
            return None;
        }
        let id = self.id(key, scope);
        let issues = catalog::element_issues(key, element);
        let known = catalog::component(&element.kind).is_some();
        match (known, issues.is_empty(), self.spec.complete) {
            (true, false, true) => return Some(self.issue(&id, &issues)),
            (false, _, false) => return None,
            (true, _, _) | (false, _, true) => {}
        }
        let Some(props) = self.props(element, scope) else {
            return Some(self.not_visible(&id, element, scope));
        };
        trail.push(key.to_owned());
        let children = self.children(element, scope, trail, filters_items);
        trail.pop();
        let drawn = self.component(&id, element, &props, scope, children);
        Some(Self::placed(&id, element, &props, drawn, in_row))
    }

    fn absent_at(&self, reads: impl Fn(&str) -> bool) -> Option<Absent> {
        let mut read = self.absent.iter().filter(|(path, _)| reads(path));
        read.next().map(|(_, absent)| *absent)
    }

    fn absent_in(&self, value: &Value) -> Option<Absent> {
        self.absent_at(|path| value_reads(value, path))
    }

    /// What an element draws, with words in the place of what its reader has no answer for; none
    /// where such a place shows no words and its reader may not read it.
    fn props(&self, element: &Element, scope: &Scope) -> Option<Map<String, Value>> {
        let kinds = catalog::component(&element.kind).map_or(&[][..], |known| known.props);
        let mut props = Map::new();
        for (name, value) in &element.props {
            let kind = kinds.iter().find(|prop| prop.name == name.as_str());
            let kind = kind.map(|prop| prop.kind);
            let absent = match (kind, value) {
                (Some(PropKind::Path), Value::String(read)) => {
                    self.absent_at(|path| paths_meet(read, path))
                }
                _ => self.absent_in(value),
            };
            let words = absent.map(|absent| match kind {
                Some(PropKind::Name) => Value::from(absent.name()),
                _ => Value::from(absent.words()),
            });
            let drawn = match (words, kind) {
                (Some(words), Some(PropKind::Path)) if element.kind == "Metric" => {
                    props.insert("value".to_owned(), words);
                    continue;
                }
                (None, _) | (_, Some(PropKind::Path)) => expr::resolve(value, &self.state, scope),
                (Some(words), Some(PropKind::Name | PropKind::Text | PropKind::Scalar))
                    if element.kind != "Icon" =>
                {
                    words
                }
                (Some(words), Some(PropKind::Rows)) => json!([[words]]),
                (Some(_), _) if absent == Some(Absent::Hidden) => return None,
                (Some(_), Some(PropKind::Held)) => Value::from(""),
                (Some(_), _) => Value::Null,
            };
            props.insert(name.clone(), drawn);
        }
        Some(props)
    }

    fn not_visible(&self, id: &str, element: &Element, scope: &Scope) -> AnyElement {
        let named = ["title", "label"].iter();
        let named = named.filter_map(|name| element.props.get(*name));
        let mut named = named.filter(|named| self.absent_in(named).is_none());
        let title = named.next().map(|named| {
            let title = expr::resolve(named, &self.state, scope);
            self.title(expr::to_text(&title))
        });
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .children(title)
            .child(self.muted(Absent::Hidden.words().to_owned()))
            .into_any_element()
    }

    fn children(
        &self,
        element: &Element,
        scope: &Scope,
        trail: &mut Vec<String>,
        filters_items: bool,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let in_row = self.lays_out_a_row(element, scope);
        let Some(repeat) = &element.repeat else {
            for (_, child) in keyed(&element.children, |child| child.to_string()) {
                out.extend(self.element(child, scope, trail, in_row));
            }
            return out;
        };
        let Some(path) = repeat.path(scope.base.as_deref()) else {
            return out;
        };
        if let Some(absent) = self.absent_at(|asked| paths_meet(&path, asked)) {
            return vec![self.muted(absent.words().to_owned()).into_any_element()];
        }
        let items = expr::read(&self.state, &path);
        for (index, item) in items.as_array().into_iter().flatten().enumerate() {
            let inner = Scope {
                item: Some(item.clone()),
                index: Some(index),
                base: Some(format!("{path}/{index}")),
                withheld: scope.withheld,
            };
            let shown = match (filters_items, &element.visible) {
                (true, Some(condition)) => expr::holds(condition, &self.state, &inner),
                _ => true,
            };
            if !shown {
                continue;
            }
            for (_, child) in keyed(&element.children, |child| child.to_string()) {
                out.extend(self.element(child, &inner, trail, in_row));
            }
        }
        out
    }

    fn undrawn(&self, source: &str) -> Option<AnyElement> {
        let why = self.surface.get().unread(source)?;
        Some(self.wrong(&self.key, why))
    }

    fn issue(&self, id: &str, issues: &[catalog::Issue]) -> AnyElement {
        let said = issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        self.wrong(id, said)
    }

    fn wrong(&self, id: &str, said: String) -> AnyElement {
        div()
            .id(format!("{id}-issue"))
            .text_type(self.ladder.secondary)
            .text_color(self.theme.danger)
            .child(said)
            .into_any_element()
    }

    fn gap(&self, word: Option<&str>) -> gpui::Rems {
        let between_boxes = match word {
            Some("none") => rems(0.),
            Some("sm") => space::XS,
            Some("lg") => space::MD,
            Some("xl") => space::LG,
            _ => space::SM,
        };
        match self.hooks.stance {
            Stance::Boxed => between_boxes,
            Stance::Ruled => between_boxes * 2.,
        }
    }

    fn component(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        match element.kind.as_str() {
            "Card" => self.card(id, props, children),
            "Stack" => self.stack(id, props, children),
            "Grid" => {
                let least = self.least_across(element);
                self.grid(id, props, least, children)
            }
            "Separator" => self.separator(props),
            "Tabs" => self.tabs(id, element, props, scope, children),
            "Accordion" => self.accordion(id, props, scope),
            "Collapsible" => self.collapsible(id, props, scope, children),
            "Dialog" | "Drawer" => self.dialog(id, props, scope, children),
            "Carousel" => self.carousel(id, props),
            "Table" => self.table(id, props, scope),
            "Heading" => self.heading(id, props),
            "Text" => self.text(id, props),
            "Image" => self.image(id, props),
            "Avatar" => self.avatar(props),
            "Badge" => self.badge(id, props),
            "Alert" => self.alert(id, props),
            "Progress" => self.progress(id, props),
            "Skeleton" => self.skeleton(id, props),
            "Spinner" => self.spinner(id, props),
            "Tooltip" => self.tooltip(id, props, scope),
            "Popover" => self.popover(id, props, scope),
            "Input" => self.input(id, element, props, scope, false),
            "Textarea" => self.input(id, element, props, scope, true),
            "Select" => self.select(id, element, props, scope),
            "Checkbox" | "Switch" => self.check(id, element, props, scope),
            "Radio" => self.radio(id, element, props, scope),
            "Slider" => self.slider(id, element, props, scope),
            "Button" => self.button(id, element, props, scope),
            "Link" => self.link(id, element, props, scope),
            "DropdownMenu" => self.dropdown(id, element, props, scope),
            "Toggle" => self.toggle(id, element, props, scope),
            "ToggleGroup" => self.toggle_group(id, element, props, scope),
            "ButtonGroup" => self.button_group(id, element, props, scope),
            "Pagination" => self.pagination(id, element, props, scope),
            "Metric" => self.metric(id, props),
            "Icon" => self.icon(id, props),
            "Rating" => self.rating(id, element, props, scope),
            "BarGraph" => self.bar_graph(id, props),
            "DonutGraph" => self.donut_graph(id, props),
            "LineGraph" => self.line_graph(id, props),
            "HeatMap" => self.heat_map(id, props),
            _ => self.unknown(id, element, props),
        }
    }

    fn lays_out_a_row(&self, element: &Element, scope: &Scope) -> bool {
        let is_stack = element.kind == "Stack";
        let direction = element
            .props
            .get("direction")
            .map(|direction| expr::to_text(&expr::resolve(direction, &self.state, scope)));
        is_stack & (direction.as_deref() == Some("horizontal"))
    }

    fn fills_its_parent(kind: &str, props: &Map<String, Value>) -> bool {
        match kind {
            "Separator" => text(props, "orientation").as_deref() != Some("vertical"),
            "Skeleton" => text(props, "width").as_deref().and_then(length).is_none(),
            _ => spans_its_column(kind),
        }
    }

    fn placed(
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        drawn: AnyElement,
        in_row: bool,
    ) -> AnyElement {
        let takes_the_room_left = in_row & Self::fills_its_parent(&element.kind, props);
        let narrows_to_its_row = in_row & narrows_to_its_row(&element.kind);
        match (takes_the_room_left, narrows_to_its_row) {
            (true, _) => cell_taking_the_room_left(format!("{id}-room"))
                .child(drawn)
                .into_any_element(),
            (false, true) => cell_that_wraps(format!("{id}-words"))
                .child(drawn)
                .into_any_element(),
            (false, false) => drawn,
        }
    }

    fn panel(&self, id: impl Into<ElementId>) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_col()
            .gap(space::SM)
            .p(space::MD)
            .border_1()
            .border_color(self.theme.border)
            .when(self.hooks.stance == Stance::Boxed, |panel| {
                panel.bg(self.theme.surface)
            })
    }

    fn title(&self, words: String) -> Div {
        div()
            .text_type(self.ladder.label)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.theme.foreground)
            .child(words)
    }

    fn headed(&self, id: &str, words: String) -> AnyElement {
        self.title(words)
            .id(format!("{id}-named"))
            .role(Role::Heading)
            .aria_level(3)
            .into_any_element()
    }

    fn muted(&self, words: String) -> Div {
        div()
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(words)
    }

    fn card(&self, id: &str, props: &Map<String, Value>, children: Vec<AnyElement>) -> AnyElement {
        let title = text(props, "title").map(|title| self.headed(id, title));
        let about = text(props, "description").map(|words| self.muted(words).into_any_element());
        let head: Vec<AnyElement> = title.into_iter().chain(about).collect();
        let card = match self.hooks.stance {
            Stance::Boxed => self.panel(id.to_owned()).children(head),
            Stance::Ruled => {
                let one_line = div().flex().flex_wrap().items_end().gap(space::SM);
                let heads = (!head.is_empty()).then(|| one_line.children(head));
                let bare = div().id(id.to_owned()).flex().flex_col().gap(space::SM);
                bare.children(heads)
            }
        };
        let card = match text(props, "maxWidth").as_deref() {
            Some("sm") => card.w_full().max_w(rems(20.)),
            Some("md") => card.w_full().max_w(rems(24.)),
            Some("lg") => card.w_full().max_w(rems(28.)),
            _ => card.w_full(),
        };
        card.when(flag(props, "centered").unwrap_or(false), |card| {
            card.mx_auto()
        })
        .children(children)
        .into_any_element()
    }

    fn stack(&self, id: &str, props: &Map<String, Value>, children: Vec<AnyElement>) -> AnyElement {
        let horizontal = text(props, "direction").as_deref() == Some("horizontal");
        let stack = div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .gap(self.gap(text(props, "gap").as_deref()));
        let stack = match horizontal {
            true => stack.flex_row().flex_wrap(),
            false => stack.flex_col(),
        };
        let stack = match text(props, "align").as_deref() {
            Some("center") => stack.items_center(),
            Some("end") => stack.items_end(),
            Some("stretch") => stack.items_stretch(),
            _ => stack.items_start(),
        };
        let stack = match text(props, "justify").as_deref() {
            Some("center") => stack.justify_center(),
            Some("end") => stack.justify_end(),
            Some("between") => stack.justify_between(),
            Some("around") => stack.justify_around(),
            _ => stack,
        };
        stack.children(children).into_any_element()
    }

    /// The least width a column of a grid is read in: a chart or a table needs more than a figure.
    fn least_across(&self, grid: &Element) -> f32 {
        let mut left: Vec<&String> = grid.children.iter().collect();
        let mut seen = std::collections::BTreeSet::new();
        while let Some(key) = left.pop() {
            let element = self.spec.elements.get(key);
            let Some(element) = element.filter(|_| seen.insert(key)) else {
                continue;
            };
            if needs_width(&element.kind) {
                return WIDE_W;
            }
            left.extend(&element.children);
        }
        FIGURE_W
    }

    /// As many columns as were asked for, and fewer where a pane has no room for them.
    fn grid(
        &self,
        id: &str,
        props: &Map<String, Value>,
        least: f32,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        let columns = number(props, "columns").unwrap_or(1.0).clamp(1.0, 6.0) as u16;
        let grid = div()
            .id(id.to_owned())
            .w_full()
            .grid()
            .gap(self.gap(text(props, "gap").as_deref()))
            .children(children);
        let fits = move |pane: view::Size<view::Pixels>| {
            let room = (f32::from(pane.width) / least) as u16;
            columns.min(room.max(1))
        };
        view::fitted(grid, move |pane, style| style.grid_cols(fits(pane))).into_any_element()
    }

    fn separator(&self, props: &Map<String, Value>) -> AnyElement {
        match text(props, "orientation").as_deref() {
            Some("vertical") => div()
                .w(px(1.))
                .self_stretch()
                .mx(space::XS)
                .bg(self.theme.border)
                .into_any_element(),
            _ => div()
                .w_full()
                .h(px(1.))
                .my(space::XS)
                .bg(self.theme.border)
                .into_any_element(),
        }
    }

    fn tabs(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        let tabs = records(props, "tabs");
        let first = tabs
            .first()
            .map(|tab| field_of(tab, "value"))
            .unwrap_or_default();
        let current = match self.current(id, element, props, "value", scope) {
            Value::Null => text(props, "defaultValue").unwrap_or(first),
            value => expr::to_text(&value),
        };
        let values: Vec<String> = tabs.iter().map(|tab| field_of(tab, "value")).collect();
        let shown = values.iter().position(|value| *value == current);
        let picks: Vec<Act> = values
            .into_iter()
            .map(|value| {
                let effect = Self::write(id, element, "value", scope, Value::String(value));
                self.act(vec![effect], Self::on(element, "change"), scope)
            })
            .collect();
        let named = text(props, "label").unwrap_or_else(|| say!(tabs).to_owned());
        let bar = design::composite(format!("{id}-list"), Role::TabList, named)
            .orientation(design::Orientation::Horizontal)
            .wrap()
            .active(shown.unwrap_or_default(), tabs.len())
            .on_move(move |at, window, app| {
                if let Some(pick) = picks.get(at) {
                    pick(window, app);
                }
            });
        let items = bar.items();
        let row = tabs.iter().enumerate().map(|(at, tab)| {
            let drawn = design::tab(
                format!("{id}-tab-{at}"),
                field_of(tab, "label"),
                shown == Some(at),
                &self.ladder,
                &self.theme,
                items.click(at),
            );
            items.placed(at, drawn, Role::Tab)
        });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(
                bar.build()
                    .flex()
                    .overflow_x_scroll()
                    .border_b_1()
                    .border_color(self.theme.border)
                    .children(row),
            )
            .children(children)
            .into_any_element()
    }

    fn opener(
        &self,
        id: String,
        title: String,
        open: bool,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let title_cell = cell_taking_the_room_left(format!("{id}-title"));
        let head = div()
            .id(id)
            .w_full()
            .min_h(self.ladder.hit)
            .flex()
            .items_center()
            .justify_between()
            .gap(space::SM)
            .focusable()
            .role(Role::Button)
            .aria_expanded(open)
            .text_type(self.ladder.label)
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.foreground)
            .on_click(click)
            .consumes_click()
            .child(title_cell.child(title))
            .child(design::drop_mark(open, self.ladder.icon).text_color(self.theme.muted));
        design::focus_shown(head, &self.theme, |style| style)
    }

    fn accordion(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let items = records(props, "items");
        let multiple = text(props, "type").as_deref() == Some("multiple");
        let ids: Vec<String> = (0..items.len())
            .map(|at| format!("{id}-item-{at}"))
            .collect();
        let sections = items.iter().zip(&ids).map(|(item, item_id)| {
            let open = self.surface.get().is_open(item_id);
            let effect = match multiple {
                true => Effect::Toggle(item_id.clone()),
                false => Effect::OpenOnly(item_id.clone(), ids.clone()),
            };
            let click = self.click(vec![effect], Vec::new(), scope);
            div()
                .flex()
                .flex_col()
                .border_b_1()
                .border_color(self.theme.border)
                .child(self.opener(
                    format!("{item_id}-head"),
                    field_of(item, "title"),
                    open,
                    click,
                ))
                .child(design::unfolded(
                    format!("{item_id}-held"),
                    open.then(|| {
                        div()
                            .pb(space::SM)
                            .text_type(self.ladder.body)
                            .text_color(self.theme.muted)
                            .child(field_of(item, "content"))
                    }),
                ))
        });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .children(sections)
            .into_any_element()
    }

    fn collapsible(
        &self,
        id: &str,
        props: &Map<String, Value>,
        scope: &Scope,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        let default_open = flag(props, "defaultOpen").unwrap_or(false);
        let open = self.surface.get().open_by_default(id, default_open);
        let click = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let head = self
            .opener(
                format!("{id}-head"),
                text(props, "title").unwrap_or_default(),
                open,
                click,
            )
            .px(space::SM)
            .border_1()
            .border_color(self.theme.border);
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .child(head)
            .child(design::unfolded(
                format!("{id}-held"),
                open.then(|| {
                    div()
                        .pt(space::SM)
                        .flex()
                        .flex_col()
                        .gap(space::SM)
                        .children(children)
                }),
            ))
            .into_any_element()
    }

    fn dialog(
        &self,
        id: &str,
        props: &Map<String, Value>,
        scope: &Scope,
        children: Vec<AnyElement>,
    ) -> AnyElement {
        let path = text(props, "openPath").unwrap_or_default();
        let open = expr::truthy(&expr::read(&self.state, &path));
        if !open {
            return div().into_any_element();
        }
        let close = self.click(
            vec![Effect::State(path, Value::Bool(false))],
            Vec::new(),
            scope,
        );
        let shut = design::icon_button(
            self.in_its_place(&format!("{id}-close")),
            design::icon("x", self.ladder.icon),
            say!(close),
            &self.ladder,
            &self.theme,
            close,
        );
        let head = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(space::SM)
            .child(
                cell_taking_the_room_left(format!("{id}-heading"))
                    .gap(space::XXS)
                    .child(self.headed(id, text(props, "title").unwrap_or_default()))
                    .children(text(props, "description").map(|words| self.muted(words))),
            )
            .child(shut);
        self.panel(id.to_owned())
            .w_full()
            .bg(self.theme.surface_raised)
            .border_color(self.theme.border_strong)
            .role(Role::Dialog)
            .aria_label(text(props, "title").unwrap_or_default())
            .child(head)
            .children(children)
            .into_any_element()
    }

    fn carousel(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let cards = records(props, "items")
            .into_iter()
            .enumerate()
            .map(|(at, item)| {
                self.panel(format!("{id}-{at}"))
                    .flex_none()
                    .w(rems(14.))
                    .children(text(&item, "title").map(|title| self.title(title)))
                    .children(text(&item, "description").map(|words| self.muted(words)))
            });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .gap(space::SM)
            .overflow_x_scroll()
            .role(Role::Group)
            .aria_label(say!(cards_side_by_side))
            .children(cards)
            .into_any_element()
    }

    fn table(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let columns = texts(props, "columns");
        let rows: Vec<Vec<String>> = props
            .get("rows")
            .and_then(Value::as_array)
            .map(|rows| {
                rows.iter()
                    .map(|row| {
                        row.as_array()
                            .map(|cells| cells.iter().map(expr::to_text).collect())
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let named = text(props, "caption");
        let caption = named.clone().map(|caption| self.muted(caption));
        let table = div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XS);
        let named = named.unwrap_or_else(|| columns.join(", "));
        let accounts = props.get("accounts").and_then(Value::as_array);
        let accounts = accounts.map(Vec::as_slice).unwrap_or_default();
        let bars = props.get("bars").and_then(Value::as_object);
        let bars = bars.filter(|bars| columns.iter().any(|column| bars.contains_key(column)));
        if let Some(bars) = bars {
            let barred = self.barred_table(id, &columns, &rows, bars, accounts, scope);
            let table = table.role(Role::Table).aria_label(named);
            return table.child(barred).children(caption).into_any_element();
        }
        let width = columns
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if self.hooks.stance == Stance::Ruled {
            let ruled = self.ruled_table(id, width, &columns, &rows, accounts);
            let ruled = ruled.aria_label(named);
            return table.child(ruled).children(caption).into_any_element();
        }
        let theme = self.theme;
        let ladder = self.ladder;
        let said = std::iter::once(&columns).chain(&rows);
        let said = said.map(|row| row.iter().map(String::as_str));
        let least = design::least_table(said, ladder.body, space::SM * 2.);
        let amounts: Vec<bool> = (0..width).map(|at| holds_amounts(&rows, at)).collect();
        let amounts = &amounts;
        let names = &columns;
        let header = std::iter::once(columns.clone());
        let cells = header.chain(rows).enumerate().flat_map(move |(r, row)| {
            (0..width).map(move |c| {
                let row_named = r.checked_sub(1).filter(|_| c == 0);
                let face = row_named.and_then(|row| self.face(accounts.get(row)));
                let words = row.get(c).cloned().unwrap_or_default();
                let read = (r > 0).then(|| under_its_head(names, c, &words)).flatten();
                div()
                    .id(format!("{id}-cell-{r}-{c}"))
                    .when_some(read, design::read_as)
                    .min_w(px(0.))
                    .px(space::SM)
                    .py(space::XS)
                    .text_type(ladder.body)
                    .text_color(theme.foreground)
                    .when(r > 0, |cell| cell.border_t_1().border_color(theme.border))
                    .when(r == 0, |cell| {
                        cell.bg(theme.surface).font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(face.is_some(), |cell| {
                        cell.flex().items_center().gap(space::SM)
                    })
                    .when(amounts[c], |cell| cell.text_right().figures())
                    .children(face)
                    .child(words)
            })
        });
        let grid = div()
            .id(format!("{id}-grid"))
            .self_start()
            .min_w(least)
            .grid()
            .grid_cols_max_content(width.max(1) as u16)
            .border_1()
            .border_color(self.theme.border)
            .children(cells.collect::<Vec<_>>());
        design::scrolled_table(table, &ladder)
            .role(Role::Table)
            .aria_label(named)
            .child(grid)
            .children(caption)
            .into_any_element()
    }

    fn ruled_table(
        &self,
        id: &str,
        width: usize,
        columns: &[String],
        rows: &[Vec<String>],
        accounts: &[Value],
    ) -> Stateful<Div> {
        let said = || std::iter::once(columns).chain(rows.iter().map(Vec::as_slice));
        let words = |row: &[String], at: usize| row.get(at).cloned().unwrap_or_default();
        let shares = design::column_shares(
            said().map(|row| (0..width).map(move |at| row.get(at).map_or("", String::as_str))),
        );
        let cells = said().enumerate().map(|(r, row)| {
            let named = r
                .checked_sub(1)
                .and_then(|row| self.face(accounts.get(row)));
            let first = div()
                .flex()
                .items_center()
                .gap(space::SM)
                .children(named)
                .child(div().min_w_0().child(words(row, 0)));
            let others = (1..width).map(|at| words(row, at).into_any_element());
            let drawn = std::iter::once(first.into_any_element()).chain(others);
            let said = (0..width).map(|at| words(row, at));
            said.zip(drawn).collect()
        });
        let (grid, cells) = (format!("{id}-grid"), cells.collect());
        design::shared_columns(&grid, &shares, cells, &self.ladder, &self.theme)
    }

    fn heading(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let level = match text(props, "level").as_deref() {
            Some("h1") => 1,
            Some("h3") => 3,
            Some("h4") => 4,
            _ => 2,
        };
        design::heading(
            id.to_owned(),
            text(props, "text").unwrap_or_default(),
            level,
            &self.theme,
        )
        .into_any_element()
    }

    fn text(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let words = text(props, "text").unwrap_or_default();
        let line = div().id(id.to_owned());
        let line = match text(props, "variant").as_deref() {
            Some("caption") => line
                .text_type(self.ladder.secondary)
                .text_color(self.theme.muted),
            Some("muted") => line
                .text_type(self.ladder.secondary)
                .text_color(self.theme.muted),
            Some("lead") => line
                .text_type(self.ladder.title)
                .text_color(self.theme.muted),
            Some("code") => line
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(self.ladder.secondary)
                .px(space::XXS)
                .bg(self.theme.code)
                .text_color(self.theme.foreground),
            _ => line
                .text_type(self.ladder.body)
                .text_color(self.theme.foreground),
        };
        line.child(words).into_any_element()
    }

    fn image(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let width = number(props, "width").unwrap_or(80.0) as f32;
        let height = number(props, "height").unwrap_or(60.0) as f32;
        let alt = text(props, "alt").unwrap_or_default();
        let (shown, read) = match alt.is_empty() {
            true => ("img".to_owned(), say!(picture).to_owned()),
            false => (alt.clone(), alt),
        };
        div()
            .id(id.to_owned())
            .w(px(width))
            .max_w_full()
            .h(px(height))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(space::XS)
            .bg(self.theme.surface_raised)
            .role(Role::Image)
            .aria_label(read)
            .child(design::quiet(shown, &self.theme))
            .into_any_element()
    }

    fn avatar(&self, props: &Map<String, Value>) -> AnyElement {
        let name = text(props, "name").unwrap_or_default();
        let face = match text(props, "size").as_deref() {
            Some("sm") => self.ladder.avatar_inline,
            Some("lg") => self.ladder.avatar_sheet,
            _ => self.ladder.avatar,
        };
        design::initialed(&name, face, &self.theme).into_any_element()
    }

    fn badge(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let theme = self.theme;
        let variant = text(props, "variant");
        let (foreground, background) = match variant.as_deref() {
            Some("secondary") => (theme.foreground, theme.surface_raised),
            Some("destructive") => (theme.danger, theme.danger_soft),
            Some("outline") => (theme.foreground, theme.background),
            _ => (theme.primary_foreground, theme.primary),
        };
        let outlined = variant.as_deref() == Some("outline");
        design::badge(
            id.to_owned(),
            text(props, "text").unwrap_or_default(),
            &self.ladder,
            foreground,
            background,
        )
        .when(outlined, |badge| {
            badge.border_1().border_color(theme.border)
        })
        .into_any_element()
    }

    fn tone(&self, word: Option<&str>) -> (Hsla, Hsla, &'static str, &'static str) {
        let theme = self.theme;
        match word {
            Some("success") => (
                theme.success,
                theme.success_soft,
                "circle-check",
                say!(success),
            ),
            Some("warning") => (
                theme.warning,
                theme.warning_soft,
                "triangle-alert",
                say!(warning),
            ),
            Some("error") => (theme.danger, theme.danger_soft, "circle-alert", say!(error)),
            _ => (theme.accent, theme.accent_soft, "info", say!(note)),
        }
    }

    fn alert(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let (ink, soft, glyph, kind) = self.tone(text(props, "type").as_deref());
        let title = text(props, "title").unwrap_or_default();
        let message = text(props, "message");
        let said = [Some(title.clone()), message.clone()].into_iter().flatten();
        let said: Vec<String> = said.filter(|words| !words.is_empty()).collect();
        (self.alerts.borrow_mut()).push(format!("{kind}: {}", said.join(". ")));
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .gap(space::SM)
            .p(space::SM)
            .border_1()
            .border_color(ink)
            .bg(soft)
            .role(Role::Group)
            .aria_label(kind)
            .child(design::icon(glyph, self.ladder.icon).text_color(ink))
            .child(
                cell_taking_the_room_left(format!("{id}-words"))
                    .gap(space::XXS)
                    .child(
                        div()
                            .text_type(self.ladder.label)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .child(title),
                    )
                    .children(message.map(|message| {
                        div()
                            .text_type(self.ladder.body)
                            .text_color(self.theme.foreground)
                            .child(message)
                    })),
            )
            .into_any_element()
    }

    fn bar(&self, id: String, fraction: f32) -> Stateful<Div> {
        div()
            .id(id)
            .w_full()
            .h(px(8.))
            .rounded_full()
            .bg(self.theme.border)
            .child(
                div()
                    .h_full()
                    .rounded_full()
                    .bg(self.theme.primary)
                    .w(gpui::relative(fraction.clamp(0.0, 1.0))),
            )
    }

    fn progress(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let value = number(props, "value").unwrap_or(0.0);
        let max = number(props, "max")
            .filter(|max| *max > 0.0)
            .unwrap_or(100.0);
        let label = text(props, "label");
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .role(Role::ProgressIndicator)
            .aria_label(label.clone().unwrap_or_else(|| say!(progress).to_owned()))
            .aria_numeric_value(value)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(max)
            .children(label.map(|label| self.muted(label)))
            .child(self.bar(format!("{id}-bar"), (value / max) as f32))
            .into_any_element()
    }

    fn skeleton(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let block = div()
            .id(id.to_owned())
            .bg(self.theme.surface_raised)
            .motion(design::pulses());
        let block = match text(props, "width").as_deref().and_then(length) {
            Some(width) => block.w(width),
            None => block.w_full(),
        };
        let block = match text(props, "height").as_deref().and_then(length) {
            Some(height) => block.h(height),
            None => block.h(rems(1.25)),
        };
        match flag(props, "rounded").unwrap_or(false) {
            true => block.rounded_full(),
            false => block,
        }
        .into_any_element()
    }

    fn spinner(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let size = match text(props, "size").as_deref() {
            Some("sm") => self.ladder.icon_row,
            Some("lg") => rems(2.),
            _ => self.ladder.icon,
        };
        let label = text(props, "label");
        let said = label.clone().unwrap_or_else(|| say!(loading).to_owned());
        let circle = design::spinner_sized(format!("{id}-circle"), said, size, self.theme.muted);
        let label_cell = cell_taking_the_room_left(format!("{id}-label"));
        div()
            .id(id.to_owned())
            .max_w_full()
            .flex()
            .items_center()
            .gap(space::XS)
            .child(circle)
            .children(label.map(|label| label_cell.child(self.muted(label))))
            .into_any_element()
    }

    fn bubble(&self, words: String) -> Div {
        div()
            .px(space::SM)
            .py(space::XS)
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.surface_raised)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.foreground)
            .child(words)
    }

    fn tooltip(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let open = self.surface.get().is_open(id);
        let content = text(props, "content").unwrap_or_default();
        let hover = self.act(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let press = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let surface = self.surface.clone();
        let held = id.to_owned();
        let on_hover = move |inside: &bool, window: &mut Window, app: &mut App| {
            let open = surface.get().is_open(&held);
            if open != *inside {
                hover(window, app);
            }
        };
        let words = div()
            .id(format!("{id}-text"))
            .focusable()
            .role(Role::Button)
            .aria_expanded(open)
            .text_type(self.ladder.body)
            .text_color(self.theme.foreground)
            .border_b_1()
            .border_color(self.theme.border_strong)
            .aria_description(content.clone())
            .on_hover(on_hover)
            .on_click(press)
            .consumes_click()
            .child(text(props, "text").unwrap_or_default());
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XXS)
            .child(design::focus_shown(words, &self.theme, |style| style))
            .when(open, |tip| tip.child(self.bubble(content)))
            .into_any_element()
    }

    fn popover(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let open = self.surface.get().is_open(id);
        let content = text(props, "content").unwrap_or_default();
        let says = (!open).then(|| Effect::Say(content.clone()));
        let turns = std::iter::once(Effect::Toggle(id.to_owned()));
        let press = self.click(turns.chain(says).collect(), Vec::new(), scope);
        let trigger = design::button(
            self.in_its_place(&format!("{id}-trigger")),
            text(props, "trigger").unwrap_or_default(),
            &self.ladder,
            &self.theme,
            press,
        )
        .kind(Kind::Outline)
        .selected(open);
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XS)
            .child(trigger)
            .when(open, |pop| pop.child(self.bubble(content)))
            .into_any_element()
    }

    fn touches(element: &Element, props: &Map<String, Value>, id: &str) -> Vec<Effect> {
        let default = match element.kind.as_str() {
            "Input" | "Textarea" => "blur",
            _ => "change",
        };
        let timing = text(props, "validateOn").unwrap_or_else(|| default.to_owned());
        match timing.as_str() {
            "change" => vec![Effect::Touch(id.to_owned())],
            _ => Vec::new(),
        }
    }

    fn problem(&self, id: &str, element: &Element, scope: &Scope) -> Option<String> {
        let surface = self.surface.get();
        let problems = surface.shown_problems(id, &element.props, scope);
        problems.into_iter().next()
    }

    fn labelled(
        &self,
        id: &str,
        label: Option<String>,
        control: impl IntoElement,
        problem: Option<String>,
    ) -> AnyElement {
        div()
            .id(format!("{id}-field"))
            .self_stretch()
            .flex()
            .flex_col()
            .gap(space::XS)
            .children(label.map(|label| {
                div()
                    .text_type(self.ladder.label)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.theme.foreground)
                    .child(label)
            }))
            .child(control)
            .children(problem.map(|problem| {
                let line = div()
                    .id(format!("{id}-problem"))
                    .text_type(self.ladder.secondary)
                    .text_color(self.theme.danger)
                    .child(problem);
                design::alerted(line)
            }))
            .into_any_element()
    }

    fn input(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
        multiline: bool,
    ) -> AnyElement {
        let value = expr::to_text(&self.current(id, element, props, "value", scope));
        let field = self.surface.get().field(id, &value);
        let label = text(props, "label").unwrap_or_default();
        let placeholder = text(props, "placeholder").unwrap_or_default();
        let target = Self::bound(element, "value", scope);
        let touches = Self::touches(element, props, id);
        let changed = {
            let runs = self.runs();
            let scope = scope.clone();
            let field = field.clone();
            let id = id.to_owned();
            let bindings = Self::on(element, "change");
            move |_: &wire::TextChange, window: &mut Window, app: &mut App| {
                let typed = Value::String(field.text());
                let write = match &target {
                    Some(path) => Effect::State(path.clone(), typed),
                    None => Effect::Local(id.clone(), typed),
                };
                let mut effects = vec![write];
                effects.extend(touches.iter().cloned());
                runs.run(window, app, |surface| {
                    surface.handle(&effects, &bindings, &scope)
                });
            }
        };
        let submitted = self.act(
            vec![Effect::Touch(id.to_owned())],
            Self::on(element, "submit"),
            scope,
        );
        let problem = self.problem(id, element, scope);
        let control: AnyElement = match multiline {
            true => {
                let area = Textarea::new(format!("{id}-input"), &field, label.clone())
                    .placeholder(placeholder)
                    .quiet()
                    .on_change(changed);
                design::field(area, &self.ladder, &self.theme)
                    .label(label)
                    .when_some(problem, |field, problem| field.problem(problem))
                    .into_any_element()
            }
            false => {
                let secure = text(props, "type").as_deref() == Some("password");
                let line = Input::new(format!("{id}-input"), &field, label.clone())
                    .placeholder(placeholder)
                    .secure(secure)
                    .quiet()
                    .on_change(changed)
                    .on_submit(move |_, window, app| submitted(window, app));
                design::field(line, &self.ladder, &self.theme)
                    .label(label)
                    .when_some(problem, |field, problem| field.problem(problem))
                    .into_any_element()
            }
        };
        div()
            .id(id.to_owned())
            .w_full()
            .child(control)
            .into_any_element()
    }

    fn choices(
        &self,
        id: &str,
        named: String,
        options: &[(String, String)],
        current: &str,
        pick: impl Fn(&str) -> Act,
    ) -> Stateful<Div> {
        let rows = options.iter().enumerate().map(|(at, (label, value))| {
            let trigger = self.in_its_place(&format!("{id}-trigger"));
            let act = pick(value);
            design::button(
                format!("{id}-option-{at}"),
                label.clone(),
                &self.ladder,
                &self.theme,
                move |_, window, app| {
                    act(window, app);
                    window.focus(trigger.clone());
                },
            )
            .kind(Kind::Quiet)
            .selected(value == current)
        });
        div()
            .id(format!("{id}-options"))
            .flex()
            .flex_col()
            .p(space::XXS)
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.surface_raised)
            .role(Role::ListBox)
            .aria_label(named)
            .children(rows)
    }

    fn select(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let current = expr::to_text(&self.current(id, element, props, "value", scope));
        let open = self.surface.get().is_open(id);
        let shown = match current.is_empty() {
            true => text(props, "placeholder").unwrap_or_else(|| "Select...".to_owned()),
            false => current.clone(),
        };
        let toggle = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let label = text(props, "label").unwrap_or_default();
        let read = match label.is_empty() {
            true => shown.clone(),
            false => format!("{shown}, {label}"),
        };
        let trigger = design::button(
            self.in_its_place(&format!("{id}-trigger")),
            shown,
            &self.ladder,
            &self.theme,
            toggle,
        )
        .named(read)
        .kind(Kind::Outline)
        .selected(open);
        let options: Vec<(String, String)> = texts(props, "options")
            .into_iter()
            .map(|option| (option.clone(), option))
            .collect();
        let touches = Self::touches(element, props, id);
        let pick = |value: &str| {
            let mut effects = vec![
                Self::write(id, element, "value", scope, Value::String(value.to_owned())),
                Effect::Toggle(id.to_owned()),
            ];
            effects.extend(touches.iter().cloned());
            self.act(effects, Self::on(element, "change"), scope)
        };
        let control = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XXS)
            .child(trigger)
            .when(open, |control| {
                control.child(self.choices(id, label, &options, &current, pick))
            });
        self.labelled(
            id,
            text(props, "label"),
            control,
            self.problem(id, element, scope),
        )
    }

    fn check(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let on = expr::truthy(&self.current(id, element, props, "checked", scope));
        let label = text(props, "label").unwrap_or_default();
        let mut effects = vec![Self::write(id, element, "checked", scope, Value::Bool(!on))];
        effects.extend(Self::touches(element, props, id));
        let toggle = self.click(effects, Self::on(element, "change"), scope);
        let control = match element.kind.as_str() {
            "Switch" => div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(design::switch(
                    format!("{id}-control"),
                    label.clone(),
                    on,
                    true,
                    &self.ladder,
                    &self.theme,
                    toggle,
                ))
                .child(
                    cell_taking_the_room_left(format!("{id}-label"))
                        .text_type(self.ladder.body)
                        .text_color(self.theme.foreground)
                        .child(label),
                )
                .into_any_element(),
            _ => design::checkbox(
                format!("{id}-control"),
                label,
                on,
                true,
                &self.ladder,
                &self.theme,
                toggle,
            )
            .into_any_element(),
        };
        self.labelled(id, None, control, self.problem(id, element, scope))
    }

    fn radio(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let options = texts(props, "options");
        let held = expr::to_text(&self.current(id, element, props, "value", scope));
        let is_bound = Self::bound(element, "value", scope).is_some();
        let absent = element.props.get("value").and_then(|it| self.absent_in(it));
        let current = match held.is_empty() & !is_bound & absent.is_none() {
            true => options.first().cloned().unwrap_or_default(),
            false => held,
        };
        let touches = Self::touches(element, props, id);
        let rows = options.into_iter().enumerate().map(|(at, option)| {
            let picked = option == current;
            let mut effects = vec![Self::write(
                id,
                element,
                "value",
                scope,
                Value::String(option.clone()),
            )];
            effects.extend(touches.iter().cloned());
            let click = self.click(effects, Self::on(element, "change"), scope);
            let dot = design::radio(picked, &self.theme);
            design::focus_shown(
                div()
                    .id(format!("{id}-option-{at}"))
                    .min_h(self.ladder.hit)
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .focusable()
                    .role(Role::RadioButton)
                    .aria_label(option.clone())
                    .aria_toggled(picked.into())
                    .on_click(click)
                    .consumes_click()
                    .child(dot)
                    .child(
                        cell_taking_the_room_left(format!("{id}-option-{at}-words"))
                            .text_type(self.ladder.body)
                            .text_color(self.theme.foreground)
                            .child(option),
                    ),
                &self.theme,
                |style| style,
            )
        });
        let horizontal = text(props, "direction").as_deref() == Some("horizontal");
        let group = div()
            .id(format!("{id}-group"))
            .flex()
            .role(Role::RadioGroup)
            .aria_label(text(props, "label").unwrap_or_else(|| say!(choices).to_owned()))
            .children(rows);
        let group = match horizontal {
            true => group.flex_row().flex_wrap().items_center().gap(space::MD),
            false => group.flex_col(),
        };
        self.labelled(
            id,
            text(props, "label"),
            group,
            self.problem(id, element, scope),
        )
    }

    fn slider(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let min = number(props, "min").unwrap_or(0.0);
        let max = number(props, "max").unwrap_or(100.0).max(min);
        let step = number(props, "step")
            .filter(|step| *step > 0.0)
            .unwrap_or(1.0);
        let value = expr::number(&self.current(id, element, props, "value", scope))
            .unwrap_or(min)
            .clamp(min, max);
        let label = text(props, "label").unwrap_or_else(|| say!(value).to_owned());
        let next = |delta: f64| {
            let next = expr::figure((value + delta).clamp(min, max));
            let says = Effect::Say(format!("{label} {}", expr::to_text(&next)));
            (Self::write(id, element, "value", scope, next), says)
        };
        let moved = |delta: f64| {
            let (write, says) = next(delta);
            self.click(vec![write, says], Self::on(element, "change"), scope)
        };
        let turned = |delta: f64| {
            let (write, _) = next(delta);
            let act = self.act(vec![write], Self::on(element, "change"), scope);
            move |_: Option<&view::accesskit::ActionData>, window: &mut Window, app: &mut App| {
                act(window, app)
            }
        };
        let less = design::icon_button(
            format!("{id}-less"),
            design::icon("minus", self.ladder.icon),
            say!(less_label, label),
            &self.ladder,
            &self.theme,
            moved(-step),
        )
        .enabled(value > min);
        let more = design::icon_button(
            format!("{id}-more"),
            design::icon("plus", self.ladder.icon),
            say!(more_label, label),
            &self.ladder,
            &self.theme,
            moved(step),
        )
        .enabled(value < max);
        let span = max - min;
        let fraction = if span > 0.0 {
            (value - min) / span
        } else {
            0.0
        };
        let row = div()
            .id(format!("{id}-slider"))
            .w_full()
            .flex()
            .items_center()
            .gap(space::XS)
            .role(Role::Slider)
            .aria_label(label.clone())
            .aria_numeric_value(value)
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(max)
            .aria_numeric_value_step(step)
            .on_a11y_action(Action::Increment, turned(step))
            .on_a11y_action(Action::Decrement, turned(-step))
            .child(less)
            .child(
                div()
                    .flex_1()
                    .child(self.bar(format!("{id}-track"), fraction as f32)),
            )
            .child(more)
            .child(
                div()
                    .min_w(rems(2.5))
                    .text_type(self.ladder.body)
                    .text_color(self.theme.foreground)
                    .child(expr::to_text(&expr::figure(value))),
            );
        self.labelled(id, text(props, "label"), row, None)
    }

    fn button(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let kind = match text(props, "variant").as_deref() {
            Some("secondary") => Kind::Outline,
            Some("danger") => Kind::Danger,
            _ => Kind::Primary,
        };
        let press = Self::on(element, "press");
        let settled = self.surface.get().settled(&press, scope);
        let is_offered_again = !self.hooks.asks_its_reader & (settled == Some(Settled::Approved));
        if let Some(settled) = settled.filter(|_| !is_offered_again) {
            return self.settled(id, settled);
        }
        let ran_last = is_offered_again && self.surface.get().ran_last(&press, scope);
        let sent = ran_last.then(|| self.settled(&format!("{id}-sent"), Settled::Approved));
        let is_kept_in = scope.withheld & press.iter().any(Surface::is_op);
        let enabled = !(is_kept_in | flag(props, "disabled").unwrap_or(false));
        let asks_op = self.surface.get().asks_op(&press, scope);
        let may_say_no = asks_op & self.hooks.asks_its_reader;
        let reject = may_say_no.then(|| self.reject(id, press.clone(), scope, enabled));
        let expanded = self.surface.get().expanded(id, &press, scope);
        let (runs, scope, from) = (self.runs(), scope.clone(), id.to_owned());
        let click = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            runs.run(window, app, |surface| {
                surface.handle_from(Some(&from), &[], &press, &scope)
            });
        };
        let button = design::button(
            id.to_owned(),
            text(props, "label").unwrap_or_default(),
            &self.ladder,
            &self.theme,
            click,
        )
        .kind(kind)
        .enabled(enabled);
        let button = match expanded {
            Some(open) => button.shows_more(open),
            None => button,
        };
        match (reject, sent) {
            (Some(reject), _) => at_right().child(reject).child(button).into_any_element(),
            (None, Some(sent)) => beside().child(button).child(sent).into_any_element(),
            (None, None) => button.into_any_element(),
        }
    }

    fn reject(&self, id: &str, press: Vec<Value>, scope: &Scope, enabled: bool) -> AnyElement {
        let (surface, scope) = (self.surface.clone(), scope.clone());
        let reject = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            change(&surface, app, |surface| surface.reject(&press, &scope));
        };
        design::button(
            format!("{id}-reject"),
            say!(reject),
            &self.ladder,
            &self.theme,
            reject,
        )
        .kind(Kind::Outline)
        .enabled(enabled)
        .into_any_element()
    }

    fn settled(&self, id: &str, settled: Settled) -> AnyElement {
        let theme = self.theme;
        let (words, foreground, background) = match settled {
            Settled::Sending => (say!(sending), theme.foreground, theme.surface_raised),
            Settled::Approved => {
                let words = match self.hooks.asks_its_reader {
                    true => say!(approved),
                    false => say!(sent),
                };
                (words, theme.success, theme.success_soft)
            }
            Settled::Cancelled => (say!(cancelled), theme.foreground, theme.surface_raised),
            Settled::InDoubt => (say!(not_confirmed), theme.warning, theme.warning_soft),
        };
        let badge = design::badge(
            id.to_owned(),
            words.to_owned(),
            &self.ladder,
            foreground,
            background,
        );
        let badge = match settled {
            Settled::Sending => design::spinner_after(badge, &theme),
            Settled::Approved | Settled::Cancelled | Settled::InDoubt => badge,
        };
        match self.hooks.asks_its_reader {
            true => at_right().child(badge).into_any_element(),
            false => badge.into_any_element(),
        }
    }

    fn link(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let label = text(props, "label").unwrap_or_default();
        let href = text(props, "href").filter(|_| !scope.withheld);
        let safe = href.as_deref().and_then(crate::url::safe);
        let leads = safe.map(|href| typed_link::mail(&href).unwrap_or(href));
        let link = match leads {
            Some(href) => design::link(id.to_owned(), label, href, &self.ladder, &self.theme)
                .text_type(self.ladder.body)
                .text_color(self.theme.link)
                .text_decoration_1()
                .text_decoration_color(self.theme.link),
            None => div()
                .id(id.to_owned())
                .min_h(self.ladder.hit)
                .flex()
                .items_center()
                .text_type(self.ladder.secondary)
                .text_color(self.theme.muted)
                .font_family(design::fonts::FAMILY_MONO)
                .when(!self.ladder.narrow, |link| link.whitespace_nowrap())
                .child(label),
        };
        let press = Self::on(element, "press");
        match press.is_empty() {
            true => link.into_any_element(),
            false => design::focus_shown(link.focusable(), &self.theme, |style| style)
                .role(Role::Link)
                .on_click(self.click(Vec::new(), press, scope))
                .consumes_click()
                .into_any_element(),
        }
    }

    fn dropdown(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let current = expr::to_text(&self.current(id, element, props, "value", scope));
        let open = self.surface.get().is_open(id);
        let label = text(props, "label").unwrap_or_default();
        let toggle = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let trigger = design::button(
            self.in_its_place(&format!("{id}-trigger")),
            label.clone(),
            &self.ladder,
            &self.theme,
            toggle,
        )
        .kind(Kind::Outline)
        .selected(open);
        let options: Vec<(String, String)> = records(props, "items")
            .iter()
            .map(|item| (field_of(item, "label"), field_of(item, "value")))
            .collect();
        let pick = |value: &str| {
            let effects = vec![
                Self::write(id, element, "value", scope, Value::String(value.to_owned())),
                Effect::Toggle(id.to_owned()),
            ];
            self.act(effects, Self::on(element, "select"), scope)
        };
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XXS)
            .child(trigger)
            .when(open, |menu| {
                menu.child(self.choices(id, label, &options, &current, pick))
            })
            .into_any_element()
    }

    fn toggle(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let pressed = expr::truthy(&self.current(id, element, props, "pressed", scope));
        let effect = Self::write(id, element, "pressed", scope, Value::Bool(!pressed));
        let press = self.click(vec![effect], Self::on(element, "change"), scope);
        let kind = match text(props, "variant").as_deref() {
            Some("outline") => Kind::Outline,
            _ => Kind::Quiet,
        };
        design::button(
            id.to_owned(),
            text(props, "label").unwrap_or_default(),
            &self.ladder,
            &self.theme,
            press,
        )
        .kind(kind)
        .selected(pressed)
        .into_any_element()
    }

    fn toggle_group(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let multiple = text(props, "type").as_deref() == Some("multiple");
        let current = expr::to_text(&self.current(id, element, props, "value", scope));
        let held: Vec<String> = match multiple {
            true => current
                .split(',')
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect(),
            false => vec![current],
        };
        let buttons = records(props, "items")
            .into_iter()
            .enumerate()
            .map(|(at, item)| {
                let value = field_of(&item, "value");
                let on = held.contains(&value);
                let next = match (multiple, on) {
                    (true, true) => Some(
                        held.iter()
                            .filter(|held| **held != value)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                    (true, false) => Some(
                        held.iter()
                            .chain([&value])
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(","),
                    ),
                    (false, true) => None,
                    (false, false) => Some(value.clone()),
                };
                let press = match next {
                    Some(next) => {
                        let effect = Self::write(id, element, "value", scope, Value::String(next));
                        self.click(vec![effect], Self::on(element, "change"), scope)
                    }
                    None => self.click(Vec::new(), Vec::new(), scope),
                };
                design::button(
                    format!("{id}-{at}"),
                    field_of(&item, "label"),
                    &self.ladder,
                    &self.theme,
                    press,
                )
                .kind(Kind::Quiet)
                .selected(on)
            });
        div()
            .id(id.to_owned())
            .flex()
            .flex_wrap()
            .gap(space::XXS)
            .role(Role::Group)
            .aria_label(text(props, "label").unwrap_or_else(|| say!(choices).to_owned()))
            .children(buttons)
            .into_any_element()
    }

    fn button_group(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let current = expr::to_text(&self.current(id, element, props, "selected", scope));
        let buttons = records(props, "buttons");
        let picked = buttons
            .iter()
            .position(|button| field_of(button, "value") == current);
        let acts: Vec<Act> = buttons
            .iter()
            .map(|button| {
                let effect = Self::write(
                    id,
                    element,
                    "selected",
                    scope,
                    Value::String(field_of(button, "value")),
                );
                self.act(vec![effect], Self::on(element, "change"), scope)
            })
            .collect();
        let choices = buttons.iter().enumerate().map(|(at, button)| {
            (
                ElementId::from(format!("{id}-{at}")),
                SharedString::from(field_of(button, "label")),
            )
        });
        design::segmented(
            id.to_owned(),
            say!(choices),
            &self.ladder,
            &self.theme,
            picked,
            choices,
            move |index, window, app| {
                if let Some(act) = acts.get(index) {
                    act(window, app);
                }
            },
        )
        .into_any_element()
    }

    fn pagination(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let total = number(props, "totalPages").unwrap_or(1.0).max(1.0) as i64;
        let page = expr::number(&self.current(id, element, props, "page", scope))
            .unwrap_or(1.0)
            .clamp(1.0, total as f64) as i64;
        let go = |to: i64| {
            let effect = Self::write(id, element, "page", scope, json!(to));
            let says = Effect::Say(say!(page_to_of_total, to, total));
            self.click(vec![effect, says], Self::on(element, "change"), scope)
        };
        let mut pages: Vec<Option<i64>> = Vec::new();
        match total <= 7 {
            true => pages.extend((1..=total).map(Some)),
            false => {
                pages.push(Some(1));
                if page > 3 {
                    pages.push(None);
                }
                pages.extend(((page - 1).max(2)..=(page + 1).min(total - 1)).map(Some));
                if page < total - 2 {
                    pages.push(None);
                }
                pages.push(Some(total));
            }
        }
        let back = design::icon_button(
            format!("{id}-back"),
            design::icon("chevron-left", self.ladder.icon),
            say!(previous_page),
            &self.ladder,
            &self.theme,
            go(page - 1),
        )
        .enabled(page > 1);
        let next = design::icon_button(
            format!("{id}-next"),
            design::icon("chevron-right", self.ladder.icon),
            say!(next_page),
            &self.ladder,
            &self.theme,
            go(page + 1),
        )
        .enabled(page < total);
        let numbers = pages
            .into_iter()
            .enumerate()
            .map(|(at, number)| match number {
                Some(number) => design::button(
                    format!("{id}-page-{number}"),
                    number.to_string(),
                    &self.ladder,
                    &self.theme,
                    go(number),
                )
                .named(say!(page_number, number))
                .kind(Kind::Quiet)
                .small()
                .selected(number == page)
                .into_any_element(),
                None => div()
                    .id(format!("{id}-gap-{at}"))
                    .px(space::XS)
                    .text_color(self.theme.muted)
                    .child("…")
                    .into_any_element(),
            });
        div()
            .id(id.to_owned())
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::XXS)
            .role(Role::Navigation)
            .aria_label(say!(pages))
            .child(back)
            .children(numbers)
            .child(next)
            .into_any_element()
    }

    fn metric(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let label = text(props, "label").unwrap_or_default();
        let value = match props.get("value").filter(|value| !value.is_null()) {
            Some(value) => value.clone(),
            None => text(props, "statePath")
                .map(|path| expr::read(&self.state, &path))
                .unwrap_or(Value::Null),
        };
        let figure = format!(
            "{}{}{}",
            text(props, "prefix").unwrap_or_default(),
            formatted(&value, text(props, "format").as_deref()),
            text(props, "suffix").unwrap_or_default()
        );
        let change = text(props, "change").map(|change| {
            let (ink, arrow, read) = match text(props, "changeType").as_deref() {
                Some("positive") => (
                    self.theme.success,
                    Some("arrow-up"),
                    say!(up_change, change),
                ),
                Some("negative") => (
                    self.theme.danger,
                    Some("arrow-down"),
                    say!(down_change, change),
                ),
                _ => (self.theme.muted, None, change.clone()),
            };
            design::read_as(div().id(format!("{id}-change")), read)
                .text_type(self.ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .flex()
                .items_center()
                .gap(space::HAIR)
                .children(arrow.map(|arrow| design::icon(arrow, design::text::SECONDARY.size)))
                .child(change)
        });
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(match self.hooks.stance {
                Stance::Boxed => design::eyebrow(label, &self.ladder, &self.theme),
                Stance::Ruled => self.caption(label),
            })
            .child(
                div()
                    .id(format!("{id}-figure"))
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(space::XS)
                    .child(
                        div()
                            .text_type(self.ladder.heading)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(self.theme.foreground)
                            .child(figure),
                    )
                    .children(change),
            )
            .children(text(props, "detail").map(|detail| self.muted(detail)))
            .into_any_element()
    }

    fn caption(&self, words: String) -> Div {
        div()
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(words)
    }

    fn icon(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let Some(name) = text(props, "name") else {
            return div().into_any_element();
        };
        let size = match text(props, "size").as_deref() {
            Some("sm") => rems(1.),
            Some("lg") => rems(1.5),
            _ => rems(1.25),
        };
        let tone = match text(props, "color").as_deref() {
            Some("muted") => self.theme.muted,
            Some("primary") => self.theme.primary,
            Some("success") => self.theme.success,
            Some("warning") => self.theme.warning,
            Some("danger") => self.theme.danger,
            _ => self.theme.foreground,
        };
        div()
            .id(id.to_owned())
            .flex_none()
            .flex()
            .child(design::icon(&lucide_file(&name), size).text_color(tone))
            .into_any_element()
    }

    fn rating(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let value = expr::number(&self.current(id, element, props, "value", scope)).unwrap_or(0.0);
        let max = number(props, "max").unwrap_or(5.0).clamp(0.0, MOST_STARS) as usize;
        let interactive = flag(props, "interactive").unwrap_or(true);
        let stars = (1..=max).map(|place| {
            let filled = ((place - 1) as f64) < value;
            let tone = match filled {
                true => self.theme.warning,
                false => self.theme.faint,
            };
            let next = match place as f64 == value {
                true => json!(0),
                false => json!(place),
            };
            let star = div()
                .id(format!("{id}-star-{place}"))
                .p(space::XXS)
                .child(design::icon("star", self.ladder.icon).text_color(tone));
            match interactive {
                true => {
                    let effect = Self::write(id, element, "value", scope, next);
                    let press = self.click(vec![effect], Self::on(element, "change"), scope);
                    let star = star
                        .role(Role::Button)
                        .aria_label(say!(place_of_max, place, max))
                        .aria_toggled((place as f64 == value).into())
                        .focusable()
                        .on_click(press)
                        .consumes_click();
                    design::focus_shown(star, &self.theme, |style| style)
                }
                false => star,
            }
        });
        let label = text(props, "label");
        let stands = say!(
            value_of_max,
            value = expr::to_text(&expr::figure(value)),
            max
        );
        let read = match &label {
            Some(label) => format!("{label}: {stands}"),
            None => stands,
        };
        let role = match interactive {
            true => Role::Group,
            false => Role::Image,
        };
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .gap(space::XS)
            .children(label.map(|label| self.muted(label)))
            .child(
                div()
                    .id(format!("{id}-stars"))
                    .flex()
                    .role(role)
                    .aria_label(read)
                    .children(stars),
            )
            .into_any_element()
    }

    fn approval(&self, withheld: bool) -> Option<AnyElement> {
        let pending = self.surface.get().pending(withheld)?;
        let id = match withheld {
            true => format!("{}-{WITHHELD_APPROVAL}", self.key),
            false => format!("{}-{APPROVAL}", self.key),
        };
        let approve = {
            let runs = self.runs();
            move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                runs.run(window, app, |surface| surface.approve(withheld));
            }
        };
        let cancel = {
            let (surface, was_asked) = (self.surface.clone(), self.hooks.asks_its_reader);
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                change(&surface, app, |surface| match was_asked {
                    true => surface.cancel(withheld),
                    false => surface.put_back(withheld),
                });
            }
        };
        let verbs = design::form_verbs(
            design::button(
                self.in_its_place(&format!("{id}-cancel")),
                say!(cancel),
                &self.ladder,
                &self.theme,
                cancel,
            )
            .kind(Kind::Outline),
            design::button(
                format!("{id}-approve"),
                pending.approve.clone(),
                &self.ladder,
                &self.theme,
                approve,
            )
            .kind(Kind::Primary),
        );
        let as_whom = pending.sends.as_ref().map(|op| match &pending.shows {
            Shows::Worded(_) => say!(this_is_done_in_your_name).to_owned(),
            _ => say!(this_is_sent_in_your_name, program = op.program),
        });
        let message = Some(pending.message).filter(|message| !message.is_empty());
        let told = match &pending.shows {
            Shows::Told(said) | Shows::Worded(said) => self.told(said),
            Shows::Unasked | Shows::Asked | Shows::Written => Vec::new(),
        };
        let said_of_it = told.iter().map(|(label, value)| {
            let stop = match value.ends_with(['.', '?', '!']) {
                true => "",
                false => ".",
            };
            match label.is_empty() {
                true => format!("{value}{stop}"),
                false => format!("{label}: {value}{stop}"),
            }
        });
        let about = [message.clone(), as_whom.clone()].into_iter().flatten();
        let about: Vec<String> = about.chain(said_of_it).collect();
        let sends = as_whom.map(|as_whom| {
            div()
                .id(format!("{id}-sends"))
                .text_type(self.ladder.label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(self.theme.foreground)
                .child(as_whom)
        });
        let told = told.into_iter().map(|line| self.told_line(line));
        let told: Vec<AnyElement> = told.collect();
        let sent = pending.sends.as_ref();
        let sent = sent.map(|op| self.what_is_sent(&id, op, &pending.shows));
        Some(
            self.panel(id.clone())
                .w_full()
                .border_color(self.theme.warning)
                .bg(self.theme.warning_soft)
                .role(Role::AlertDialog)
                .aria_label(pending.title.clone())
                .aria_description(about.join(" "))
                .child(self.title(pending.title))
                .children(message.map(|message| self.muted(message)))
                .children(sends)
                .children(told)
                .children(sent)
                .child(verbs)
                .into_any_element(),
        )
    }

    /// What its program says an op does, then each thing it names, under its label.
    fn told(&self, said: &Description) -> Vec<(String, String)> {
        let does = (String::new(), said.title.clone());
        let named = said.fields.iter();
        let named = named.map(|field| (field.label.clone(), self.named(&field.value)));
        std::iter::once(does).chain(named).collect()
    }

    fn named(&self, value: &Named) -> String {
        match value {
            Named::Account(account) => {
                let faces = self.hooks.faces.as_ref();
                match faces.and_then(|faces| faces.name(*account)) {
                    Some(name) => format!("{name} (#{account})"),
                    None => described::text(value),
                }
            }
            Named::List(values) => {
                let values: Vec<String> = values.iter().map(|value| self.named(value)).collect();
                values.join(", ")
            }
            value => described::text(value),
        }
    }

    fn told_line(&self, (label, value): (String, String)) -> AnyElement {
        let label = (!label.is_empty())
            .then(|| div().flex_none().text_color(self.theme.muted).child(label));
        div()
            .w_full()
            .flex()
            .items_start()
            .gap(space::SM)
            .text_type(self.ladder.label)
            .text_color(self.theme.foreground)
            .children(label)
            .child(div().flex_1().min_w_0().child(value))
            .into_any_element()
    }

    /// The program an op goes to and the op as it is written, behind a press wherever that program is
    /// asked for words.
    fn what_is_sent(&self, card: &str, op: &OpRequest, shows: &Shows) -> AnyElement {
        let id = format!("{card}-detail");
        let holds = serde_json::to_string_pretty(&op.op).unwrap_or_default();
        let written = div()
            .id(id.clone())
            .w_full()
            .p(space::SM)
            .bg(self.theme.code)
            .overflow_x_scroll()
            .role(Role::Group)
            .aria_label(say!(what_is_sent))
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.foreground)
            .child(format!("{}\n{holds}", op.program));
        if matches!(shows, Shows::Unasked | Shows::Written) {
            return written.into_any_element();
        }
        let open = self.surface.get().is_open(&id);
        let (toggle, scope) = (vec![Effect::Toggle(id.clone())], Scope::default());
        let toggle = self.click(toggle, Vec::new(), &scope);
        let words = say!(what_is_sent).to_owned();
        div()
            .w_full()
            .child(self.opener(format!("{id}-head"), words, open, toggle))
            .children(open.then_some(written))
            .into_any_element()
    }

    fn standing(&self) -> Option<AnyElement> {
        let words = self.surface.get().standing(self.hooks.written)?;
        let line = self.caption(words).id(format!("{}-standing", self.key));
        Some(line.into_any_element())
    }

    fn notice(&self) -> Option<AnyElement> {
        let notice = self.surface.get().notice()?;
        Some(design::quiet(notice, &self.theme).into_any_element())
    }
}
