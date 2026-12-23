//! The catalog drawn: each json-render component as the design kit draws it, under a pointer and
//! under a finger alike, its events running the surface's actions, and an op held on an approval
//! card until the reader approves it.
use std::rc::Rc;

use serde_json::{Map, Value, json};
use view::design::{self, Kind, Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea, wire};

use crate::catalog;
use crate::expr::{self, Scope};
use crate::settled::Settled;
use crate::spec::{Element, Spec};
use crate::surface::{Effect, Surface};

/// What a hosting view lets a spec do beyond itself.
#[derive(Clone, Default)]
pub struct Hooks {
    /// sends an op the reader approved; with none, the card says this view sends no ops
    pub submit: Option<Submit>,
    /// hears the reader cancel an op, so the host can keep it settled
    pub settled: Option<Settle>,
}

/// Sends an approved op as the reader.
pub type Submit = Rc<dyn Fn(OpRequest, &mut Window, &mut App)>;

/// Tells the host an op settled.
pub type Settle = Rc<dyn Fn(&mut App)>;

/// An op a spec asks to send: the program's name and the op as JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct OpRequest {
    pub program: String,
    pub op: Value,
}

type Refresh = Rc<dyn Fn(&mut App)>;
type Act = Rc<dyn Fn(&mut Window, &mut App)>;

struct Draw {
    surface: Surface,
    key: String,
    spec: Rc<Spec>,
    state: Value,
    ladder: Ladder,
    theme: Theme,
    hooks: Hooks,
    refresh: Refresh,
}

pub fn render<V: 'static>(
    surface: &Surface,
    key: &str,
    source: &str,
    ladder: &Ladder,
    theme: &Theme,
    hooks: &Hooks,
    cx: &mut Context<V>,
) -> AnyElement {
    let spec = surface.hydrate(source);
    let host = cx.weak_entity();
    let refresh: Refresh = Rc::new(move |app: &mut App| {
        let _ = host.update(app, |_, cx| cx.notify());
    });
    let draw = Draw {
        surface: surface.clone(),
        key: key.to_owned(),
        spec: spec.clone(),
        state: surface.state(),
        ladder: *ladder,
        theme: *theme,
        hooks: hooks.clone(),
        refresh,
    };
    let body = spec
        .root
        .as_deref()
        .and_then(|root| draw.element(root, &Scope::default(), &mut Vec::new(), false))
        .or_else(|| draw.undrawn(source));
    div()
        .id(format!("{key}-spec"))
        .w_full()
        .flex()
        .flex_col()
        .gap(space::SM)
        .children(body)
        .children(draw.approval())
        .children(draw.notice())
        .into_any_element()
}

fn send(
    surface: &Surface,
    hooks: &Hooks,
    ops: Vec<crate::OpRequest>,
    window: &mut Window,
    app: &mut App,
) {
    for op in ops {
        match &hooks.submit {
            Some(submit) => submit(op, window, app),
            None => {
                surface.sent(&op, false);
                surface.tell("This view sends no ops.");
            }
        }
    }
}

fn text(props: &Map<String, Value>, name: &str) -> Option<String> {
    props
        .get(name)
        .filter(|value| !value.is_null())
        .map(expr::to_text)
}

fn at_right() -> Div {
    div().self_stretch().flex().justify_end().gap(space::SM)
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

const SPANS_ITS_COLUMN: [&str; 19] = [
    "Card",
    "Stack",
    "Grid",
    "Tabs",
    "Accordion",
    "Collapsible",
    "Dialog",
    "Drawer",
    "Carousel",
    "Table",
    "Alert",
    "Progress",
    "Input",
    "Textarea",
    "Select",
    "Radio",
    "Slider",
    "BarGraph",
    "LineGraph",
];

const NARROWS_TO_ITS_ROW: [&str; 7] = [
    "Text", "Heading", "Metric", "Spinner", "Tooltip", "Checkbox", "Switch",
];

const PLOT_HEIGHT: f32 = 160.;
const BAR_SHADES: [f32; 6] = [1.0, 0.8, 0.6, 0.7, 0.9, 0.5];
const LINE_WIDTH: f32 = 300.;
const LINE_HEIGHT: f32 = 140.;
const LINE_PAD: f32 = 12.;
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

impl Draw {
    fn id(&self, key: &str, scope: &Scope) -> String {
        let suffix = scope
            .base
            .as_deref()
            .map(|base| base.replace('/', "-"))
            .unwrap_or_default();
        format!("{}-{key}{suffix}", self.key)
    }

    fn act(&self, effects: Vec<Effect>, bindings: Vec<Value>, scope: &Scope) -> Act {
        let surface = self.surface.clone();
        let hooks = self.hooks.clone();
        let refresh = self.refresh.clone();
        let scope = scope.clone();
        Rc::new(move |window, app| {
            let ops = surface.handle(&effects, &bindings, &scope);
            send(&surface, &hooks, ops, window, app);
            refresh(app);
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
            None => self.surface.local(id),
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
        match (issues.is_empty(), self.spec.complete, known) {
            (true, _, _) => {}
            (false, true, _) => return Some(self.issue(&id, &issues)),
            (false, false, false) => return None,
            (false, false, true) => {}
        }
        trail.push(key.to_owned());
        let children = self.children(element, scope, trail, filters_items);
        trail.pop();
        let props = match expr::resolve(&Value::Object(element.props.clone()), &self.state, scope) {
            Value::Object(props) => props,
            _ => Map::new(),
        };
        let drawn = self.component(&id, element, &props, scope, children);
        Some(Self::placed(&id, element, &props, drawn, in_row))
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
        let path = match &repeat.state_path {
            Value::String(path) => Some(path.clone()),
            Value::Object(map) => map
                .get("$item")
                .and_then(Value::as_str)
                .and_then(|field| expr::item_path(scope, field)),
            _ => None,
        };
        let Some(path) = path else {
            return out;
        };
        let items = expr::read(&self.state, &path);
        for (index, item) in items.as_array().into_iter().flatten().enumerate() {
            let inner = Scope {
                item: Some(item.clone()),
                index: Some(index),
                base: Some(format!("{path}/{index}")),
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
        let why = self.surface.unread(source)?;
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
            .text_type(self.ladder.caption)
            .text_color(self.theme.danger)
            .child(said)
            .into_any_element()
    }

    fn gap(word: Option<&str>) -> gpui::Rems {
        match word {
            Some("none") => rems(0.),
            Some("sm") => space::XS,
            Some("lg") => space::MD,
            Some("xl") => space::LG,
            _ => space::SM,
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
            "Grid" => self.grid(id, props, children),
            "Separator" => self.separator(props),
            "Tabs" => self.tabs(id, element, props, scope, children),
            "Accordion" => self.accordion(id, props, scope),
            "Collapsible" => self.collapsible(id, props, scope, children),
            "Dialog" | "Drawer" => self.dialog(id, element, props, scope, children),
            "Carousel" => self.carousel(id, props),
            "Table" => self.table(id, props),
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
            "LineGraph" => self.line_graph(id, props),
            _ => div().into_any_element(),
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
            _ => SPANS_ITS_COLUMN.contains(&kind),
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
        let narrows_to_its_row = in_row & NARROWS_TO_ITS_ROW.contains(&element.kind.as_str());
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
            .rounded_lg()
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.surface)
    }

    fn title(&self, words: String) -> Div {
        div()
            .text_type(self.ladder.label)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.theme.foreground)
            .child(words)
    }

    fn muted(&self, words: String) -> Div {
        div()
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(words)
    }

    fn card(&self, id: &str, props: &Map<String, Value>, children: Vec<AnyElement>) -> AnyElement {
        let card = self.panel(id.to_owned());
        let card = match text(props, "maxWidth").as_deref() {
            Some("sm") => card.w_full().max_w(rems(20.)),
            Some("md") => card.w_full().max_w(rems(24.)),
            Some("lg") => card.w_full().max_w(rems(28.)),
            _ => card.w_full(),
        };
        card.when(flag(props, "centered").unwrap_or(false), |card| {
            card.mx_auto()
        })
        .children(text(props, "title").map(|title| self.title(title)))
        .children(text(props, "description").map(|words| self.muted(words)))
        .children(children)
        .into_any_element()
    }

    fn stack(&self, id: &str, props: &Map<String, Value>, children: Vec<AnyElement>) -> AnyElement {
        let horizontal = text(props, "direction").as_deref() == Some("horizontal");
        let stack = div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .gap(Self::gap(text(props, "gap").as_deref()));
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

    fn grid(&self, id: &str, props: &Map<String, Value>, children: Vec<AnyElement>) -> AnyElement {
        let columns = number(props, "columns").unwrap_or(1.0).clamp(1.0, 6.0) as u16;
        div()
            .id(id.to_owned())
            .w_full()
            .grid()
            .grid_cols(columns)
            .gap(Self::gap(text(props, "gap").as_deref()))
            .children(children)
            .into_any_element()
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
        let row = tabs.iter().enumerate().map(|(at, tab)| {
            let value = field_of(tab, "value");
            let effect = Self::write(id, element, "value", scope, Value::String(value.clone()));
            let click = self.click(vec![effect], Self::on(element, "change"), scope);
            design::tab(
                format!("{id}-tab-{at}"),
                field_of(tab, "label"),
                value == current,
                &self.ladder,
                &self.theme,
                click,
            )
        });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(
                div()
                    .id(format!("{id}-list"))
                    .flex()
                    .overflow_x_scroll()
                    .border_b_1()
                    .border_color(self.theme.border)
                    .role(Role::TabList)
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
        let glyph = if open { "chevron-up" } else { "chevron-down" };
        let title_cell = cell_taking_the_room_left(format!("{id}-title"));
        let head = div()
            .id(id)
            .w_full()
            .min_h(self.ladder.hit)
            .flex()
            .items_center()
            .justify_between()
            .gap(space::SM)
            .cursor_pointer()
            .focusable()
            .role(Role::Button)
            .aria_expanded(open)
            .text_type(self.ladder.label)
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.foreground)
            .on_click(click)
            .child(title_cell.child(title))
            .child(design::icon(glyph, self.ladder.icon).text_color(self.theme.muted));
        design::focus_shown(head, &self.theme, |style| style)
    }

    fn accordion(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let items = records(props, "items");
        let multiple = text(props, "type").as_deref() == Some("multiple");
        let ids: Vec<String> = (0..items.len())
            .map(|at| format!("{id}-item-{at}"))
            .collect();
        let sections = items.iter().zip(&ids).map(|(item, item_id)| {
            let open = self.surface.is_open(item_id);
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
                .when(open, |section| {
                    section.child(
                        div()
                            .pb(space::SM)
                            .text_type(self.ladder.body)
                            .text_color(self.theme.muted)
                            .child(field_of(item, "content")),
                    )
                })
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
        let open = self
            .surface
            .open_by_default(id, flag(props, "defaultOpen").unwrap_or(false));
        let click = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let head = self
            .opener(
                format!("{id}-head"),
                text(props, "title").unwrap_or_default(),
                open,
                click,
            )
            .px(space::SM)
            .rounded_md()
            .border_1()
            .border_color(self.theme.border);
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(head)
            .when(open, |section| section.children(children))
            .into_any_element()
    }

    fn dialog(
        &self,
        id: &str,
        element: &Element,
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
            format!("{id}-close"),
            design::icon("x", self.ladder.icon),
            "Close",
            &self.ladder,
            &self.theme,
            close,
        );
        let drawer = element.kind == "Drawer";
        let head = div()
            .flex()
            .items_start()
            .justify_between()
            .gap(space::SM)
            .child(
                cell_taking_the_room_left(format!("{id}-heading"))
                    .gap(space::XXS)
                    .child(self.title(text(props, "title").unwrap_or_default()))
                    .children(text(props, "description").map(|words| self.muted(words))),
            )
            .child(shut);
        self.panel(id.to_owned())
            .w_full()
            .bg(self.theme.surface_raised)
            .border_color(self.theme.border_strong)
            .role(Role::Dialog)
            .aria_label(text(props, "title").unwrap_or_default())
            .when(drawer, |panel| panel.rounded_b_none())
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
            .children(cards)
            .into_any_element()
    }

    fn table(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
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
        let width = columns
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        let theme = self.theme;
        let ladder = self.ladder;
        let header = std::iter::once(columns);
        let cells = header.chain(rows).enumerate().flat_map(move |(r, row)| {
            (0..width).map(move |c| {
                div()
                    .min_w(px(0.))
                    .px(space::SM)
                    .py(space::XS)
                    .text_type(ladder.small)
                    .text_color(theme.foreground)
                    .when(r > 0, |cell| cell.border_t_1().border_color(theme.border))
                    .when(r == 0, |cell| {
                        cell.bg(theme.surface).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(row.get(c).cloned().unwrap_or_default())
            })
        });
        let grid = div()
            .id(format!("{id}-grid"))
            .min_w(px(0.))
            .grid()
            .grid_cols_max_content(width.max(1) as u16)
            .rounded_md()
            .border_1()
            .border_color(self.theme.border)
            .children(cells.collect::<Vec<_>>());
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XS)
            .overflow_x_scroll()
            .role(Role::Table)
            .child(grid)
            .children(text(props, "caption").map(|caption| self.muted(caption)))
            .into_any_element()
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
                .text_type(self.ladder.caption)
                .text_color(self.theme.muted),
            Some("muted") => line
                .text_type(self.ladder.secondary)
                .text_color(self.theme.muted),
            Some("lead") => line
                .text_type(self.ladder.title)
                .text_color(self.theme.muted),
            Some("code") => line
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(self.ladder.code)
                .px(space::XXS)
                .rounded_sm()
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
        let shown = match alt.is_empty() {
            true => "img".to_owned(),
            false => alt.clone(),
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
            .rounded_md()
            .bg(self.theme.surface_raised)
            .role(Role::Image)
            .aria_label(alt.clone())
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
        .rounded_md()
        .when(outlined, |badge| {
            badge.border_1().border_color(theme.border)
        })
        .into_any_element()
    }

    fn tone(&self, word: Option<&str>) -> (Hsla, Hsla, &'static str) {
        let theme = self.theme;
        match word {
            Some("success") => (theme.success, theme.success_soft, "circle-check"),
            Some("warning") => (theme.warning, theme.warning_soft, "triangle-alert"),
            Some("error") => (theme.danger, theme.danger_soft, "circle-alert"),
            _ => (theme.accent, theme.accent_soft, "info"),
        }
    }

    fn alert(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let (ink, soft, glyph) = self.tone(text(props, "type").as_deref());
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .gap(space::SM)
            .p(space::SM)
            .rounded_md()
            .border_1()
            .border_color(ink)
            .bg(soft)
            .role(Role::Alert)
            .aria_live(gpui::accesskit::Live::Assertive)
            .child(design::icon(glyph, self.ladder.icon).text_color(ink))
            .child(
                cell_taking_the_room_left(format!("{id}-words"))
                    .gap(space::XXS)
                    .child(
                        div()
                            .text_type(self.ladder.label)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .child(text(props, "title").unwrap_or_default()),
                    )
                    .children(text(props, "message").map(|message| {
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
            .aria_label(label.clone().unwrap_or_else(|| "Progress".to_owned()))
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
            false => block.rounded_md(),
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
        let said = label.clone().unwrap_or_else(|| "Loading".to_owned());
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
            .rounded_md()
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.surface_raised)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.foreground)
            .child(words)
    }

    fn tooltip(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let open = self.surface.is_open(id);
        let content = text(props, "content").unwrap_or_default();
        let hover = self.act(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let press = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let surface = self.surface.clone();
        let held = id.to_owned();
        let on_hover = move |inside: &bool, window: &mut Window, app: &mut App| {
            let open = surface.is_open(&held);
            if open != *inside {
                hover(window, app);
            }
        };
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .items_start()
            .gap(space::XXS)
            .child(
                div()
                    .id(format!("{id}-text"))
                    .cursor_pointer()
                    .text_type(self.ladder.body)
                    .text_color(self.theme.foreground)
                    .border_b_1()
                    .border_color(self.theme.border_strong)
                    .aria_description(content.clone())
                    .on_hover(on_hover)
                    .on_click(press)
                    .child(text(props, "text").unwrap_or_default()),
            )
            .when(open, |tip| tip.child(self.bubble(content)))
            .into_any_element()
    }

    fn popover(&self, id: &str, props: &Map<String, Value>, scope: &Scope) -> AnyElement {
        let open = self.surface.is_open(id);
        let press = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let trigger = design::button(
            format!("{id}-trigger"),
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
            .when(open, |pop| {
                pop.child(self.bubble(text(props, "content").unwrap_or_default()))
            })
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
        self.surface
            .problems(id, &element.props, scope)
            .into_iter()
            .next()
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
                div()
                    .text_type(self.ladder.caption)
                    .text_color(self.theme.danger)
                    .child(problem)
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
        let field = self.surface.field(id, &value);
        let label = text(props, "label").unwrap_or_default();
        let placeholder = text(props, "placeholder").unwrap_or_default();
        let target = Self::bound(element, "value", scope);
        let touches = Self::touches(element, props, id);
        let changed = {
            let surface = self.surface.clone();
            let hooks = self.hooks.clone();
            let refresh = self.refresh.clone();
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
                let ops = surface.handle(&effects, &bindings, &scope);
                send(&surface, &hooks, ops, window, app);
                refresh(app);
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
        options: &[(String, String)],
        current: &str,
        pick: impl Fn(&str) -> Act,
    ) -> Stateful<Div> {
        let rows = options.iter().enumerate().map(|(at, (label, value))| {
            let act = pick(value);
            design::button(
                format!("{id}-option-{at}"),
                label.clone(),
                &self.ladder,
                &self.theme,
                move |_, window, app| act(window, app),
            )
            .kind(Kind::Quiet)
            .selected(value == current)
        });
        div()
            .id(format!("{id}-options"))
            .flex()
            .flex_col()
            .p(space::XXS)
            .rounded_md()
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.surface_raised)
            .role(Role::ListBox)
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
        let open = self.surface.is_open(id);
        let shown = match current.is_empty() {
            true => text(props, "placeholder").unwrap_or_else(|| "Select...".to_owned()),
            false => current.clone(),
        };
        let toggle = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let trigger = design::button(
            format!("{id}-trigger"),
            shown,
            &self.ladder,
            &self.theme,
            toggle,
        )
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
                control.child(self.choices(id, &options, &current, pick))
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
        let current = match Self::bound(element, "value", scope).is_none() & held.is_empty() {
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
            let dot = div()
                .size(rems(1.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .border_1()
                .border_color(if picked {
                    self.theme.primary
                } else {
                    self.theme.border_strong
                })
                .when(picked, |dot| {
                    dot.child(div().size(rems(0.5)).rounded_full().bg(self.theme.primary))
                });
            design::focus_shown(
                div()
                    .id(format!("{id}-option-{at}"))
                    .min_h(self.ladder.hit)
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .cursor_pointer()
                    .focusable()
                    .role(Role::RadioButton)
                    .aria_label(option.clone())
                    .aria_toggled(picked.into())
                    .on_click(click)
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
        let moved = |delta: f64| {
            let next = (value + delta).clamp(min, max);
            let effect = Self::write(id, element, "value", scope, json!(next));
            self.click(vec![effect], Self::on(element, "change"), scope)
        };
        let less = design::icon_button(
            format!("{id}-less"),
            design::icon("minus", self.ladder.icon),
            "Less",
            &self.ladder,
            &self.theme,
            moved(-step),
        )
        .enabled(value > min);
        let more = design::icon_button(
            format!("{id}-more"),
            design::icon("plus", self.ladder.icon),
            "More",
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
            .aria_label(text(props, "label").unwrap_or_else(|| "Value".to_owned()))
            .aria_numeric_value(value)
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
                    .text_type(self.ladder.small)
                    .text_color(self.theme.foreground)
                    .child(expr::to_text(&json!(value))),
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
            Some("danger") => Kind::Plain,
            _ => Kind::Primary,
        };
        let press = Self::on(element, "press");
        if let Some(settled) = self.surface.settled(&press, scope) {
            return self.settled(id, settled);
        }
        let enabled = !flag(props, "disabled").unwrap_or(false);
        let reject = self
            .surface
            .asks_op(&press, scope)
            .then(|| self.reject(id, press.clone(), scope, enabled));
        let click = self.click(Vec::new(), press, scope);
        let button = design::button(
            id.to_owned(),
            text(props, "label").unwrap_or_default(),
            &self.ladder,
            &self.theme,
            click,
        )
        .kind(kind)
        .enabled(enabled);
        match reject {
            Some(reject) => at_right().child(reject).child(button).into_any_element(),
            None => button.into_any_element(),
        }
    }

    fn reject(&self, id: &str, press: Vec<Value>, scope: &Scope, enabled: bool) -> AnyElement {
        let surface = self.surface.clone();
        let hooks = self.hooks.clone();
        let refresh = self.refresh.clone();
        let scope = scope.clone();
        let reject = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            surface.reject(&press, &scope);
            if let Some(settled) = &hooks.settled {
                settled(app);
            }
            refresh(app);
        };
        design::button(
            format!("{id}-reject"),
            "Reject",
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
            Settled::Sending => ("Sending…", theme.foreground, theme.surface_raised),
            Settled::Approved => ("Approved", theme.success, theme.success_soft),
            Settled::Cancelled => ("Cancelled", theme.foreground, theme.surface_raised),
        };
        let badge = design::badge(
            id.to_owned(),
            words.to_owned(),
            &self.ladder,
            foreground,
            background,
        )
        .rounded_md();
        let badge = match settled {
            Settled::Sending => design::spinner_after(badge, words, &theme),
            Settled::Approved | Settled::Cancelled => badge,
        };
        at_right().child(badge).into_any_element()
    }

    fn link(
        &self,
        id: &str,
        element: &Element,
        props: &Map<String, Value>,
        scope: &Scope,
    ) -> AnyElement {
        let label = text(props, "label").unwrap_or_default();
        let link = match text(props, "href").as_deref().and_then(crate::url::safe) {
            Some(href) => design::link(id.to_owned(), label, href, &self.ladder, &self.theme),
            None => div()
                .id(id.to_owned())
                .min_h(self.ladder.hit)
                .flex()
                .items_center()
                .text_type(self.ladder.caption)
                .text_color(self.theme.muted)
                .font_family(design::fonts::FAMILY_MONO)
                .whitespace_nowrap()
                .role(Role::Link)
                .child(label),
        };
        let press = Self::on(element, "press");
        match press.is_empty() {
            true => link.into_any_element(),
            false => link
                .on_click(self.click(Vec::new(), press, scope))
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
        let open = self.surface.is_open(id);
        let toggle = self.click(vec![Effect::Toggle(id.to_owned())], Vec::new(), scope);
        let trigger = design::button(
            format!("{id}-trigger"),
            text(props, "label").unwrap_or_default(),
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
                menu.child(self.choices(id, &options, &current, pick))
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
            "Choices",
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
            self.click(vec![effect], Self::on(element, "change"), scope)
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
            "Previous page",
            &self.ladder,
            &self.theme,
            go(page - 1),
        )
        .enabled(page > 1);
        let next = design::icon_button(
            format!("{id}-next"),
            design::icon("chevron-right", self.ladder.icon),
            "Next page",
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
            .items_center()
            .gap(space::XXS)
            .role(Role::Navigation)
            .aria_label("Pages")
            .child(back)
            .children(numbers)
            .child(next)
            .into_any_element()
    }

    fn metric(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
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
            let (ink, arrow) = match text(props, "changeType").as_deref() {
                Some("positive") => (self.theme.success, "↑"),
                Some("negative") => (self.theme.danger, "↓"),
                _ => (self.theme.muted, ""),
            };
            div()
                .id(format!("{id}-change"))
                .text_type(self.ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .child(format!("{arrow}{change}"))
        });
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(design::eyebrow(
                text(props, "label").unwrap_or_default(),
                &self.ladder,
                &self.theme,
            ))
            .child(
                div()
                    .id(format!("{id}-figure"))
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(space::XS)
                    .child(
                        div()
                            .text_type(self.ladder.big_title)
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
            .text_type(self.ladder.caption)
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
                .role(Role::Button)
                .aria_label(format!("{place} of {max}"))
                .aria_toggled(filled.into())
                .child(design::icon("star", self.ladder.icon).text_color(tone));
            match interactive {
                true => {
                    let effect = Self::write(id, element, "value", scope, next);
                    star.cursor_pointer().focusable().on_click(self.click(
                        vec![effect],
                        Self::on(element, "change"),
                        scope,
                    ))
                }
                false => star,
            }
        });
        div()
            .id(id.to_owned())
            .flex()
            .flex_col()
            .gap(space::XS)
            .children(text(props, "label").map(|label| self.muted(label)))
            .child(
                div()
                    .id(format!("{id}-stars"))
                    .flex()
                    .role(Role::Group)
                    .children(stars),
            )
            .into_any_element()
    }

    fn bar_graph(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let data = records(props, "data");
        let figures = figures(&data);
        let top = figures.iter().copied().fold(1.0, f64::max);
        let columns = data
            .iter()
            .zip(&figures)
            .enumerate()
            .map(|(at, (point, figure))| {
                let fill = div()
                    .id(format!("{id}-fill-{at}"))
                    .w_full()
                    .min_h(px(4.))
                    .h(gpui::relative((figure / top).clamp(0.0, 1.0) as f32))
                    .rounded_t_md()
                    .bg(self
                        .theme
                        .primary
                        .opacity(BAR_SHADES[at % BAR_SHADES.len()]));
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_end()
                    .gap(space::XXS)
                    .child(self.caption(field_of(point, "value")))
                    .child(div().w_full().flex_1().flex().items_end().child(fill))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .justify_center()
                            .child(self.caption(field_of(point, "label")).truncate()),
                    )
            });
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(text(props, "title").map(|title| self.title(title)))
            .child(
                div()
                    .id(format!("{id}-plot"))
                    .h(px(PLOT_HEIGHT))
                    .flex()
                    .items_end()
                    .gap(space::XS)
                    .children(columns),
            )
            .into_any_element()
    }

    fn line_graph(&self, id: &str, props: &Map<String, Value>) -> AnyElement {
        let data = records(props, "data");
        let figures = figures(&data);
        let top = figures.iter().copied().fold(f64::MIN, f64::max);
        let bottom = figures.iter().copied().fold(f64::MAX, f64::min);
        let range = match top > bottom {
            true => top - bottom,
            false => 1.0,
        };
        let inner_width = LINE_WIDTH - 2.0 * LINE_PAD;
        let inner_height = LINE_HEIGHT - 2.0 * LINE_PAD;
        let last = figures.len().saturating_sub(1).max(1) as f32;
        let points: Vec<[f32; 2]> = figures
            .iter()
            .enumerate()
            .map(|(at, figure)| {
                let x = match figures.len() {
                    1 => LINE_PAD + inner_width / 2.0,
                    _ => LINE_PAD + at as f32 / last * inner_width,
                };
                let rise = ((figure - bottom) / range) as f32;
                [x, LINE_PAD + inner_height - rise * inner_height]
            })
            .collect();
        let curve: Vec<wire::CanvasSegment> = points
            .first()
            .map(|first| wire::CanvasSegment::Move(*first))
            .into_iter()
            .chain(points.windows(2).map(|pair| {
                let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
                let middle = (x0 + x1) / 2.0;
                wire::CanvasSegment::Bezier {
                    a: [middle, y0],
                    b: [middle, y1],
                    end: [x1, y1],
                }
            }))
            .collect();
        let curved = points.len() > 1;
        let floor = LINE_HEIGHT - LINE_PAD;
        let area = match (points.first(), points.last()) {
            (Some(first), Some(last)) if curved => {
                let mut outline = curve.clone();
                outline.extend([
                    wire::CanvasSegment::Line([last[0], floor]),
                    wire::CanvasSegment::Line([first[0], floor]),
                    wire::CanvasSegment::Close,
                ]);
                let shade = self.theme.primary.opacity(0.15);
                Some(drawn(wire::CanvasShape::Path(outline), Some(shade), None))
            }
            _ => None,
        };
        let line = curved.then(|| {
            let ink = stroke(self.theme.primary, 2.0);
            drawn(wire::CanvasShape::Path(curve), None, Some(ink))
        });
        let rules = [0.0, 0.25, 0.5, 0.75, 1.0].map(|share| {
            let y = LINE_PAD + inner_height * share;
            let rule = wire::CanvasShape::Line {
                from: [LINE_PAD, y],
                to: [LINE_WIDTH - LINE_PAD, y],
            };
            drawn(rule, None, Some(stroke(self.theme.border, 1.0)))
        });
        let dots = points.iter().map(|point| {
            let dot = wire::CanvasShape::Circle {
                center: *point,
                radius: 3.5,
            };
            drawn(dot, Some(self.theme.primary), None)
        });
        let commands: Vec<wire::CanvasCommand> = rules
            .into_iter()
            .chain(area)
            .chain(line)
            .chain(dots)
            .collect();
        let labels = data
            .iter()
            .map(|point| self.caption(field_of(point, "label")).min_w_0().truncate());
        div()
            .id(id.to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(space::XS)
            .children(text(props, "title").map(|title| self.title(title)))
            .child(
                div().id(format!("{id}-plot")).max_w_full().child(
                    view::canvas()
                        .w(px(LINE_WIDTH))
                        .h(px(LINE_HEIGHT))
                        .draw(commands),
                ),
            )
            .child(
                div()
                    .w(px(LINE_WIDTH))
                    .max_w_full()
                    .px(px(LINE_PAD))
                    .flex()
                    .justify_between()
                    .when(data.len() == 1, |row| row.justify_center())
                    .children(labels),
            )
            .into_any_element()
    }

    fn approval(&self) -> Option<AnyElement> {
        let pending = self.surface.pending()?;
        let id = format!("{}-approval", self.key);
        let approve = {
            let surface = self.surface.clone();
            let hooks = self.hooks.clone();
            let refresh = self.refresh.clone();
            move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                let ops = surface.approve();
                send(&surface, &hooks, ops, window, app);
                refresh(app);
            }
        };
        let cancel = {
            let surface = self.surface.clone();
            let hooks = self.hooks.clone();
            let refresh = self.refresh.clone();
            move |_: &ClickEvent, _: &mut Window, app: &mut App| {
                surface.cancel();
                if let Some(settled) = &hooks.settled {
                    settled(app);
                }
                refresh(app);
            }
        };
        let verbs = design::form_verbs(
            design::button(
                format!("{id}-cancel"),
                "Cancel",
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
        let sends = pending.sends.as_ref().map(|op| {
            div()
                .id(format!("{id}-sends"))
                .text_type(self.ladder.label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(self.theme.foreground)
                .child(format!("Sends this op to {} as you.", op.program))
        });
        let detail = pending.sends.as_ref().map(|op| {
            let detail = serde_json::to_string_pretty(&op.op).unwrap_or_default();
            div()
                .id(format!("{id}-detail"))
                .w_full()
                .p(space::SM)
                .rounded_md()
                .bg(self.theme.code)
                .overflow_x_scroll()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(self.ladder.code)
                .text_color(self.theme.foreground)
                .child(detail)
        });
        let message = Some(pending.message).filter(|message| !message.is_empty());
        Some(
            self.panel(id.clone())
                .w_full()
                .border_color(self.theme.warning)
                .bg(self.theme.warning_soft)
                .role(Role::AlertDialog)
                .aria_label(pending.title.clone())
                .child(self.title(pending.title))
                .children(message.map(|message| self.muted(message)))
                .children(sends)
                .children(detail)
                .child(verbs)
                .into_any_element(),
        )
    }

    fn notice(&self) -> Option<AnyElement> {
        let notice = self.surface.notice()?;
        Some(design::quiet(notice, &self.theme).into_any_element())
    }
}
