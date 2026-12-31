//! The catalog: json-render 0.24.0's shadcn components (`@json-render/shadcn/catalog`) and the
//! json-render.dev playground's `Metric`, `Icon`, `Rating`, `BarGraph` and `LineGraph`, with
//! `DonutGraph` and `HeatMap` of our own; their props, events and children; and the check of a spec.
use serde_json::Value;

use crate::extent::overrun;
use crate::queries;
use crate::spec::{Element, Spec, read_whole};

/// What a prop may hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropKind {
    /// a string
    Text,
    /// a string that names its element: a title, or what a control is called by
    Name,
    /// a string that a control holds: which of its choices is picked, or what is typed in it
    Held,
    /// a number
    Number,
    /// true or false
    Flag,
    /// one of these words
    Choice(&'static [&'static str]),
    /// a list of strings
    Texts,
    /// rows of strings
    Rows,
    /// a list of objects with these fields
    Records(&'static [&'static str]),
    /// a list of numbers
    Numbers,
    /// a list of numbers under each name
    Figures,
    /// a list of form checks
    Checks,
    /// a string or a number
    Scalar,
    /// a state path, whose value the component reads itself
    Path,
}

/// A prop: its name, what it holds, and whether a spec must give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prop {
    pub name: &'static str,
    pub kind: PropKind,
    pub required: bool,
}

/// A component: its props, the events it emits, whether it draws children, and what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    pub name: &'static str,
    pub props: &'static [Prop],
    pub events: &'static [&'static str],
    pub children: bool,
    pub description: &'static str,
}

impl Component {
    pub fn signature(&self) -> String {
        let props = self.props.iter().map(|prop| {
            let mark = if prop.required { "" } else { "?" };
            format!("{}{mark}: {}", prop.name, describe(prop.kind))
        });
        let props: Vec<String> = props.collect();
        format!("{} ({}). {}", self.name, props.join("; "), self.description)
    }
}

const fn needs(name: &'static str, kind: PropKind) -> Prop {
    Prop {
        name,
        kind,
        required: true,
    }
}

const fn may(name: &'static str, kind: PropKind) -> Prop {
    Prop {
        name,
        kind,
        required: false,
    }
}

use PropKind::{
    Checks, Choice, Figures, Flag, Held, Name, Number, Numbers, Path, Records, Rows, Scalar, Text,
    Texts,
};

const VALIDATE_ON: PropKind = Choice(&["change", "blur", "submit"]);
const OPTIONS: PropKind = Records(&["label", "value"]);

pub static CATALOG: &[Component] = &[
    Component {
        name: "Card",
        props: &[
            may("title", Name),
            may("description", Text),
            may("maxWidth", Choice(&["sm", "md", "lg", "full"])),
            may("centered", Flag),
            may("className", Text),
        ],
        events: &[],
        children: true,
        description: "Container card for content sections. Use for forms/content boxes, NOT for page headers.",
    },
    Component {
        name: "Stack",
        props: &[
            may("direction", Choice(&["horizontal", "vertical"])),
            may("gap", Choice(&["none", "sm", "md", "lg", "xl"])),
            may("align", Choice(&["start", "center", "end", "stretch"])),
            may(
                "justify",
                Choice(&["start", "center", "end", "between", "around"]),
            ),
            may("className", Text),
        ],
        events: &[],
        children: true,
        description: "Flex container for layouts",
    },
    Component {
        name: "Grid",
        props: &[
            may("columns", Number),
            may("gap", Choice(&["sm", "md", "lg", "xl"])),
            may("className", Text),
        ],
        events: &[],
        children: true,
        description: "Grid layout (1-6 columns)",
    },
    Component {
        name: "Separator",
        props: &[may("orientation", Choice(&["horizontal", "vertical"]))],
        events: &[],
        children: false,
        description: "Visual separator line",
    },
    Component {
        name: "Tabs",
        props: &[
            needs("tabs", OPTIONS),
            may("defaultValue", Held),
            may("value", Held),
        ],
        events: &["change"],
        children: true,
        description: "Tab navigation. Use { $bindState } on value for active tab binding.",
    },
    Component {
        name: "Accordion",
        props: &[
            needs("items", Records(&["title", "content"])),
            may("type", Choice(&["single", "multiple"])),
        ],
        events: &[],
        children: false,
        description: "Collapsible sections. Items as [{title, content}]. Type 'single' (default) or 'multiple'.",
    },
    Component {
        name: "Collapsible",
        props: &[needs("title", Name), may("defaultOpen", Flag)],
        events: &[],
        children: true,
        description: "Collapsible section with trigger. Children render inside.",
    },
    Component {
        name: "Dialog",
        props: &[
            needs("title", Name),
            may("description", Text),
            needs("openPath", Path),
        ],
        events: &[],
        children: true,
        description: "Modal dialog. Set openPath to a boolean state path. Use setState to toggle.",
    },
    Component {
        name: "Drawer",
        props: &[
            needs("title", Name),
            may("description", Text),
            needs("openPath", Path),
        ],
        events: &[],
        children: true,
        description: "Bottom sheet drawer. Set openPath to a boolean state path. Use setState to toggle.",
    },
    Component {
        name: "Carousel",
        props: &[may("items", Records(&["title", "description"]))],
        events: &[],
        children: false,
        description: "Horizontally scrollable carousel of cards.",
    },
    Component {
        name: "Table",
        props: &[
            needs("columns", Texts),
            needs("rows", Rows),
            may("caption", Text),
            may("bars", Figures),
            may("accounts", Numbers),
        ],
        events: &[],
        children: false,
        description: "Data table. columns: header labels. rows: 2D array of cell strings, e.g. [[\"Alice\",\"admin\"],[\"Bob\",\"user\"]]. bars: the numbers behind the columns that are drawn as bars, one a row under the column's label, e.g. {\"Hours\":[61,48.5]}; the cells stay the words you write (\"61h\", \"1.2M\"), and the bar and the order come from the number alone. With bars, pressing a label orders the rows: by the numbers given, or by the words of a column that has none. accounts: one account number a row, whose face leads it.",
    },
    Component {
        name: "Heading",
        props: &[
            needs("text", Text),
            may("level", Choice(&["h1", "h2", "h3", "h4"])),
        ],
        events: &[],
        children: false,
        description: "Heading text (h1-h4)",
    },
    Component {
        name: "Text",
        props: &[
            needs("text", Text),
            may(
                "variant",
                Choice(&["body", "caption", "muted", "lead", "code"]),
            ),
        ],
        events: &[],
        children: false,
        description: "Paragraph text",
    },
    Component {
        name: "Image",
        props: &[
            may("src", Text),
            needs("alt", Name),
            may("width", Number),
            may("height", Number),
        ],
        events: &[],
        children: false,
        description: "Image component. Renders an img tag when src is provided, otherwise a placeholder.",
    },
    Component {
        name: "Avatar",
        props: &[
            may("src", Text),
            needs("name", Text),
            may("size", Choice(&["sm", "md", "lg"])),
        ],
        events: &[],
        children: false,
        description: "User avatar with fallback initials",
    },
    Component {
        name: "Badge",
        props: &[
            needs("text", Text),
            may(
                "variant",
                Choice(&["default", "secondary", "destructive", "outline"]),
            ),
        ],
        events: &[],
        children: false,
        description: "Status badge",
    },
    Component {
        name: "Alert",
        props: &[
            needs("title", Name),
            may("message", Text),
            may("type", Choice(&["info", "success", "warning", "error"])),
        ],
        events: &[],
        children: false,
        description: "Alert banner",
    },
    Component {
        name: "Progress",
        props: &[
            needs("value", Number),
            may("max", Number),
            may("label", Name),
        ],
        events: &[],
        children: false,
        description: "Progress bar (value 0-100)",
    },
    Component {
        name: "Skeleton",
        props: &[
            may("width", Text),
            may("height", Text),
            may("rounded", Flag),
        ],
        events: &[],
        children: false,
        description: "Loading placeholder skeleton",
    },
    Component {
        name: "Spinner",
        props: &[may("size", Choice(&["sm", "md", "lg"])), may("label", Name)],
        events: &[],
        children: false,
        description: "Loading spinner indicator",
    },
    Component {
        name: "Tooltip",
        props: &[needs("content", Text), needs("text", Name)],
        events: &[],
        children: false,
        description: "Hover tooltip. Shows content on hover over text.",
    },
    Component {
        name: "Popover",
        props: &[needs("trigger", Name), needs("content", Text)],
        events: &[],
        children: false,
        description: "Popover that appears on click of trigger.",
    },
    Component {
        name: "Input",
        props: &[
            needs("label", Name),
            needs("name", Text),
            may("type", Choice(&["text", "email", "password", "number"])),
            may("placeholder", Name),
            may("value", Held),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
        ],
        events: &["submit", "focus", "blur"],
        children: false,
        description: "Text input field. Use { $bindState } on value for two-way binding. Use checks for validation (e.g. required, email, minLength). validateOn controls timing (default: blur).",
    },
    Component {
        name: "Textarea",
        props: &[
            needs("label", Name),
            needs("name", Text),
            may("placeholder", Name),
            may("rows", Number),
            may("value", Held),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
        ],
        events: &[],
        children: false,
        description: "Multi-line text input. Use { $bindState } on value for binding. Use checks for validation. validateOn controls timing (default: blur).",
    },
    Component {
        name: "Select",
        props: &[
            needs("label", Name),
            needs("name", Text),
            needs("options", Texts),
            may("placeholder", Name),
            may("value", Held),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
        ],
        events: &["change"],
        children: false,
        description: "Dropdown select input. Use { $bindState } on value for binding. Use checks for validation. validateOn controls timing (default: change).",
    },
    Component {
        name: "Checkbox",
        props: &[
            needs("label", Name),
            needs("name", Text),
            may("checked", Flag),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
        ],
        events: &["change"],
        children: false,
        description: "Checkbox input. Use { $bindState } on checked for binding. Use checks for validation. validateOn controls timing (default: change).",
    },
    Component {
        name: "Radio",
        props: &[
            needs("label", Name),
            needs("name", Text),
            needs("options", Texts),
            may("value", Held),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
            may("direction", Choice(&["vertical", "horizontal"])),
        ],
        events: &["change"],
        children: false,
        description: "Radio button group. Use { $bindState } on value for binding. Use checks for validation. validateOn controls timing (default: change).",
    },
    Component {
        name: "Switch",
        props: &[
            needs("label", Name),
            needs("name", Text),
            may("checked", Flag),
            may("checks", Checks),
            may("validateOn", VALIDATE_ON),
        ],
        events: &["change"],
        children: false,
        description: "Toggle switch. Use { $bindState } on checked for binding. Use checks for validation. validateOn controls timing (default: change).",
    },
    Component {
        name: "Slider",
        props: &[
            may("label", Name),
            may("min", Number),
            may("max", Number),
            may("step", Number),
            may("value", Number),
        ],
        events: &["change"],
        children: false,
        description: "Range slider input. Use { $bindState } on value for binding.",
    },
    Component {
        name: "Button",
        props: &[
            needs("label", Name),
            may("variant", Choice(&["primary", "secondary", "danger"])),
            may("disabled", Flag),
        ],
        events: &["press"],
        children: false,
        description: "Clickable button. Bind on.press for handler.",
    },
    Component {
        name: "Link",
        props: &[
            needs("label", Name),
            needs("href", Text),
            may("target", Choice(&["_self", "_blank"])),
        ],
        events: &["press"],
        children: false,
        description: "Anchor link. Bind on.press for click handler.",
    },
    Component {
        name: "DropdownMenu",
        props: &[
            needs("label", Name),
            needs("items", OPTIONS),
            may("value", Held),
        ],
        events: &["select"],
        children: false,
        description: "Dropdown menu with trigger button and selectable items. Use { $bindState } on value for selected item binding.",
    },
    Component {
        name: "Toggle",
        props: &[
            needs("label", Name),
            may("pressed", Flag),
            may("variant", Choice(&["default", "outline"])),
        ],
        events: &["change"],
        children: false,
        description: "Toggle button. Use { $bindState } on pressed for state binding.",
    },
    Component {
        name: "ToggleGroup",
        props: &[
            needs("items", OPTIONS),
            may("type", Choice(&["single", "multiple"])),
            may("value", Held),
        ],
        events: &["change"],
        children: false,
        description: "Group of toggle buttons. Type 'single' (default) or 'multiple'. Use { $bindState } on value.",
    },
    Component {
        name: "ButtonGroup",
        props: &[needs("buttons", OPTIONS), may("selected", Held)],
        events: &["change"],
        children: false,
        description: "Segmented button group. Use { $bindState } on selected for selected value.",
    },
    Component {
        name: "Pagination",
        props: &[needs("totalPages", Number), may("page", Number)],
        events: &["change"],
        children: false,
        description: "Page navigation. Use { $bindState } on page for current page number.",
    },
    Component {
        name: "Metric",
        props: &[
            needs("label", Name),
            may("value", Scalar),
            may("statePath", Path),
            may("format", Choice(&["number", "currency", "percent"])),
            may("detail", Text),
            may("change", Text),
            may("changeType", Choice(&["positive", "negative", "neutral"])),
            may("prefix", Text),
            may("suffix", Text),
        ],
        events: &[],
        children: false,
        description: "Key metric / stat display. Shows a large value with label and optional change indicator. Use for dashboard KPIs. The value may instead be the state at statePath, formatted as a number, currency or percent, with a detail line under it.",
    },
    Component {
        name: "Icon",
        props: &[
            needs("name", Text),
            may("size", Choice(&["sm", "md", "lg"])),
            may(
                "color",
                Choice(&[
                    "default", "muted", "primary", "success", "warning", "danger",
                ]),
            ),
        ],
        events: &[],
        children: false,
        description: "Lucide icon by name. PascalCase: MapPin, Mail, Globe, Calendar, Star, Heart, Check, X, ArrowRight, Phone, Building, Clock, Shield, Zap, Users, Eye, Download, Upload, Search, Filter, Settings, Bell, ChevronRight, ExternalLink, Info, AlertTriangle, CheckCircle, XCircle. Use in horizontal Stacks with Text for icon+label patterns. Never use emoji — always use Icon.",
    },
    Component {
        name: "Rating",
        props: &[
            needs("value", Number),
            may("max", Number),
            may("label", Name),
            may("interactive", Flag),
        ],
        events: &["change"],
        children: false,
        description: "Interactive star rating. Use { $bindState } on value for binding. Set interactive: false for read-only display.",
    },
    Component {
        name: "BarGraph",
        props: &[
            may("title", Name),
            needs("data", Records(&["label", "value"])),
            may("direction", Choice(&["vertical", "horizontal"])),
        ],
        events: &[],
        children: false,
        description: "Bar chart, one bar a record. direction horizontal lays the bars down with each label in full before its bar: use it to compare people or anything with a long name. A record may add account, an account number, whose face leads a lying bar, and said, the words its value is written in, like $912,300.",
    },
    Component {
        name: "DonutGraph",
        props: &[
            may("title", Name),
            needs("data", Records(&["label", "value"])),
            may("total", Scalar),
            may("caption", Text),
        ],
        events: &[],
        children: false,
        description: "Shares of a whole around a ring, each record's label and percent beside it. total: what stands in the middle, as it should read, e.g. \"61h\". caption: the line under it.",
    },
    Component {
        name: "LineGraph",
        props: &[
            may("title", Name),
            needs("data", Records(&["label", "value"])),
            may("series", Texts),
        ],
        events: &[],
        children: false,
        description: "Line chart with points. series lays several lines over one plot to compare them: each record then holds a number under each of these names in place of value, e.g. data [{\"label\":\"Mon\",\"tech\":4,\"grace\":5}] with series [\"tech\",\"grace\"]. A line over the plot says the highest and where it stands.",
    },
    Component {
        name: "HeatMap",
        props: &[
            may("title", Name),
            needs("rows", Texts),
            needs("columns", Texts),
            needs("values", Rows),
            may("peak", Text),
        ],
        events: &[],
        children: false,
        description: "How much falls on each row and column, by depth, e.g. weekdays by hours. rows and columns: their labels. values: one list of numbers a row, null where there is none. Up to 12 columns, each cell shows its number. A line over the map says the highest and where it stands; peak says where in your words.",
    },
];

pub const EXTENDED: [&str; 5] = ["Table", "BarGraph", "DonutGraph", "LineGraph", "HeatMap"];

pub const CHECKS: [&str; 14] = [
    "required",
    "email",
    "url",
    "numeric",
    "minLength",
    "maxLength",
    "min",
    "max",
    "pattern",
    "matches",
    "equalTo",
    "lessThan",
    "greaterThan",
    "requiredIf",
];

pub const BUILT_IN_ACTIONS: [&str; 4] = ["setState", "pushState", "removeState", "validateForm"];

pub const OP_ACTION: &str = "op";

pub fn component(name: &str) -> Option<&'static Component> {
    CATALOG.iter().find(|component| component.name == name)
}

/// A problem with a spec: the element it is in (empty for the spec itself) and what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub element: String,
    pub message: String,
}

fn is_expression(value: &Value) -> bool {
    value
        .as_object()
        .is_some_and(|map| map.keys().any(|key| key.starts_with('$')))
}

fn fits(kind: PropKind, value: &Value) -> bool {
    if is_expression(value) {
        return true;
    }
    let strings = |items: &Vec<Value>| items.iter().all(Value::is_string);
    let numbers = |items: &Vec<Value>| items.iter().all(|item| item.is_number() | item.is_null());
    match (kind, value) {
        (_, Value::Null) => true,
        (Text | Name | Held | Path, Value::String(_)) => true,
        (Number, Value::Number(_)) => true,
        (Flag, Value::Bool(_)) => true,
        (Scalar, Value::String(_) | Value::Number(_)) => true,
        (Choice(words), Value::String(word)) => words.contains(&word.as_str()),
        (Texts, Value::Array(items)) => strings(items),
        (Numbers, Value::Array(items)) => numbers(items),
        (Figures, Value::Object(named)) => named
            .values()
            .all(|list| is_expression(list) | list.as_array().is_some_and(numbers)),
        (Rows, Value::Array(rows)) => rows.iter().all(|row| {
            row.as_array()
                .is_some_and(|cells| cells.iter().all(|cell| !cell.is_object()))
        }),
        (Records(_), Value::Array(items)) => items.iter().all(Value::is_object),
        (Checks, Value::Array(items)) => items.iter().all(|check| {
            let kind = check
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default();
            CHECKS.contains(&kind)
        }),
        _ => false,
    }
}

fn describe(kind: PropKind) -> String {
    match kind {
        Text | Name | Held => "a string".to_owned(),
        Path => "a state path".to_owned(),
        Number => "a number".to_owned(),
        Flag => "true or false".to_owned(),
        Scalar => "a string or a number".to_owned(),
        Choice(words) => format!("one of {}", words.join(", ")),
        Texts => "a list of strings".to_owned(),
        Numbers => "a list of numbers".to_owned(),
        Figures => "an object with a list of numbers under each name".to_owned(),
        Rows => "a list of rows of strings".to_owned(),
        Records(fields) => format!("a list of objects with {}", fields.join(", ")),
        Checks => format!("a list of checks, each of type {}", CHECKS.join(", ")),
    }
}

fn action_issues(key: &str, bindings: &[Value], out: &mut Vec<Issue>) {
    for binding in bindings {
        let action = binding
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let known = BUILT_IN_ACTIONS.contains(&action) | (action == OP_ACTION);
        if !known {
            out.push(Issue {
                element: key.to_owned(),
                message: format!("action {action:?} is not in the catalog"),
            });
        }
        for outcome in ["onSuccess", "onError"] {
            let acting: Vec<Value> = follow_ups(binding, outcome)
                .into_iter()
                .filter(|step| step.get("action").is_some())
                .collect();
            action_issues(key, &acting, out);
        }
    }
}

pub fn follow_ups(binding: &Value, outcome: &str) -> Vec<Value> {
    match binding.get(outcome) {
        Some(Value::Array(steps)) => steps.clone(),
        Some(step) => vec![step.clone()],
        None => Vec::new(),
    }
}

pub fn element_issues(key: &str, element: &Element) -> Vec<Issue> {
    let mut out = Vec::new();
    let Some(component) = component(&element.kind) else {
        out.push(Issue {
            element: key.to_owned(),
            message: format!("{} is not a component of the catalog", element.kind),
        });
        return out;
    };
    for prop in component.props {
        match element.props.get(prop.name) {
            None if prop.required => out.push(Issue {
                element: key.to_owned(),
                message: format!("{} needs {}", component.name, prop.name),
            }),
            Some(value) if !fits(prop.kind, value) => out.push(Issue {
                element: key.to_owned(),
                message: format!(
                    "{}'s {} must be {}",
                    component.name,
                    prop.name,
                    describe(prop.kind)
                ),
            }),
            _ => {}
        }
    }
    for bindings in element.on.values().chain(element.watch.values()) {
        action_issues(key, bindings, &mut out);
    }
    out
}

pub fn validate(spec: &Spec) -> Vec<Issue> {
    let mut out = Vec::new();
    match spec.root.as_deref() {
        None => out.push(Issue {
            element: String::new(),
            message: "the JSON names no root".to_owned(),
        }),
        Some(root) if !spec.elements.contains_key(root) => out.push(Issue {
            element: String::new(),
            message: format!("the root {root} is not an element"),
        }),
        _ => {}
    }
    for (key, element) in &spec.elements {
        out.extend(element_issues(key, element));
        for child in &element.children {
            if !spec.elements.contains_key(child) {
                out.push(Issue {
                    element: key.clone(),
                    message: format!("child {child} is not an element"),
                });
            }
        }
    }
    out.extend(queries::issues(spec));
    out.extend(overrun(spec, &spec.state));
    out
}

pub fn check(source: &str) -> Vec<Issue> {
    match read_whole(source) {
        Ok(spec) => validate(&spec),
        Err(message) => vec![Issue {
            element: String::new(),
            message,
        }],
    }
}
