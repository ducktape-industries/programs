//! What of a spec may leave its reader's screen, read off the spec alone. The places `queries`
//! answer are sealed, and so is every place that something reading a sealed one may write; an element
//! that draws or sends one, and all under it, opens no link and sends no op, answered or not.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::catalog::{OP_ACTION, PropKind, component, follow_ups};
use crate::pointer::{row_field, segments};
use crate::spec::Element;

type Elements = BTreeMap<String, Element>;

pub(crate) type Steps = Vec<String>;

fn same_step(left: &str, right: &str) -> bool {
    let index = |step: &str| step.parse::<usize>().ok();
    let same_index = index(left).is_some_and(|left| index(right) == Some(left));
    same_index | (left == right)
}

/// Whether what is at `inner` is what is at `outer` or a part of it.
pub(crate) fn covers(outer: &[String], inner: &[String]) -> bool {
    let mut steps = outer.iter().zip(inner);
    let agree = steps.all(|(outer, inner)| same_step(outer, inner));
    agree & (outer.len() <= inner.len())
}

fn meets(left: &[String], right: &[String]) -> bool {
    covers(left, right) | covers(right, left)
}

/// The names a template fills.
pub(crate) fn filled(template: &str) -> impl Iterator<Item = &str> {
    let after = template.split("${").skip(1);
    after.filter_map(|rest| Some(rest.split_once('}')?.0.trim()))
}

/// The state paths a value, a condition or an action reads, or that one of them is itself read.
#[derive(Default)]
struct Reads {
    paths: Vec<Steps>,
    any: bool,
}

impl Reads {
    fn take(&mut self, value: &Value) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| self.take(item)),
            Value::Object(map) => {
                let text = |name: &str| map.get(name).and_then(Value::as_str);
                let named = ["$state", "$bindState"].into_iter().filter_map(text);
                self.paths.extend(named.map(segments));
                let names = text("$template").into_iter().flat_map(filled);
                self.paths.extend(names.map(segments));
                map.values().for_each(|value| self.take(value));
            }
            _ => {}
        }
    }

    fn take_path(&mut self, written: &Value) {
        match written {
            Value::String(path) => self.paths.push(segments(path)),
            Value::Null => {}
            _ => self.any = true,
        }
    }

    fn meet(&self, sealed: &[String]) -> bool {
        self.any | self.paths.iter().any(|path| meets(path, sealed))
    }
}

/// A place an input or an action writes.
enum Place {
    At(Steps),
    /// a field of the row it stands in
    InItsRow,
    /// wherever a path the state holds says
    Anywhere,
}

impl Place {
    fn at(path: &str) -> Self {
        let steps = segments(path).into_iter();
        Self::At(steps.take_while(|step| step != "-").collect())
    }

    /// Where a prop that takes a path writes.
    fn of_prop(written: &Value) -> Option<Self> {
        match written {
            Value::Null => None,
            Value::String(path) => Some(Self::at(path)),
            _ => Some(Self::Anywhere),
        }
    }

    /// Where an action's parameter that takes a path writes.
    fn of_param(written: &Value) -> Option<Self> {
        match row_field(written) {
            Some(_) => Some(Self::InItsRow),
            None => Self::of_prop(written),
        }
    }

    fn meets(&self, sealed: &[String]) -> bool {
        match self {
            Self::At(steps) => meets(steps, sealed),
            Self::InItsRow => false,
            Self::Anywhere => true,
        }
    }
}

/// One action with what follows it: what it reads and writes, and whether it sends an op or
/// validates the form.
#[derive(Default)]
struct Act {
    reads: Reads,
    writes: Vec<Place>,
    sends: bool,
    validates: bool,
}

impl Act {
    fn of(binding: &Value) -> Self {
        let mut act = Self::default();
        act.reads.take(binding);
        act.take(binding);
        act
    }

    fn take(&mut self, binding: &Value) {
        let param = |name: &str| binding.get("params").and_then(|params| params.get(name));
        let state_path = param("statePath").and_then(Place::of_param);
        match binding.get("action").and_then(Value::as_str) {
            Some("setState" | "removeState") => self.writes.extend(state_path),
            Some("pushState") => {
                let cleared = param("clearStatePath").and_then(Place::of_param);
                self.writes.extend(state_path.into_iter().chain(cleared));
            }
            Some("validateForm") => {
                self.validates = true;
                let outcome = state_path.unwrap_or_else(|| Place::at("/formValidation"));
                self.writes.push(outcome);
            }
            Some(OP_ACTION) => self.sends = true,
            _ => {}
        }
        for outcome in ["onSuccess", "onError"] {
            for step in follow_ups(binding, outcome) {
                let set = step.get("set").and_then(Value::as_object);
                let set = set.into_iter().flat_map(|set| set.keys());
                self.writes.extend(set.map(|path| Place::at(path)));
                self.take(&step);
            }
        }
    }
}

struct Part<'a> {
    element: &'a Element,
    reads: Reads,
    inputs: Vec<Place>,
    acts: Vec<Act>,
}

impl<'a> Part<'a> {
    fn of(element: &'a Element) -> Self {
        let mut reads = Reads::default();
        let mut inputs = Vec::new();
        element.props.values().for_each(|prop| reads.take(prop));
        element.visible.iter().for_each(|shown| reads.take(shown));
        let repeated = element.repeat.iter().map(|repeat| &repeat.state_path);
        for path in repeated.filter(|path| path.is_string()) {
            reads.take_path(path);
        }
        let props = component(&element.kind).map_or(&[][..], |component| component.props);
        let paths = props.iter().filter(|prop| prop.kind == PropKind::Path);
        for path in paths.filter_map(|prop| element.props.get(prop.name)) {
            reads.take_path(path);
            inputs.extend(Place::of_prop(path));
        }
        for bound in element.props.values().filter_map(Value::as_object) {
            let path = bound.get("$bindState").and_then(Value::as_str);
            inputs.extend(path.map(Place::at));
            inputs.extend(bound.contains_key("$bindItem").then_some(Place::InItsRow));
        }
        let mut acts: Vec<Act> = element.on.values().flatten().map(Act::of).collect();
        for (path, bindings) in &element.watch {
            acts.extend(bindings.iter().map(|binding| {
                let mut act = Act::of(binding);
                act.reads.paths.push(segments(path));
                act
            }));
        }
        Self {
            element,
            reads,
            inputs,
            acts,
        }
    }

    fn sends(&self) -> bool {
        self.acts.iter().any(|act| act.sends)
    }
}

/// Whether an element draws from what is at `path` of the state.
pub fn reads(element: &Element, path: &str) -> bool {
    Part::of(element).reads.meet(&segments(path))
}

/// Whether a prop, written as a value or an expression, reads what is at `path` of the state.
pub fn value_reads(value: &Value, path: &str) -> bool {
    let mut reads = Reads::default();
    reads.take(value);
    reads.meet(&segments(path))
}

/// Whether two state paths name one place, or one a part of the other.
pub fn paths_meet(left: &str, right: &str) -> bool {
    meets(&segments(left), &segments(right))
}

/// The state paths an element's props and condition read.
pub(crate) fn state_read(element: &Element) -> Vec<Steps> {
    Part::of(element).reads.paths
}

pub(crate) fn sends_an_op(element: &Element) -> bool {
    Part::of(element).sends()
}

struct Flow<'a> {
    parts: BTreeMap<&'a str, Part<'a>>,
    above: BTreeMap<&'a str, Vec<&'a str>>,
    sealed: Vec<Steps>,
    spreads: Vec<Steps>,
    withheld: BTreeSet<&'a str>,
}

impl<'a> Flow<'a> {
    fn of(elements: &'a Elements) -> Self {
        let mut above: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (key, element) in elements {
            for child in &element.children {
                above.entry(child).or_default().push(key);
            }
        }
        let parts = elements.iter();
        let parts = parts.map(|(key, element)| (&**key, Part::of(element)));
        Self {
            parts: parts.collect(),
            above,
            sealed: Vec::new(),
            spreads: Vec::new(),
            withheld: BTreeSet::new(),
        }
    }

    fn seal(&mut self, steps: Steps) {
        if self.sealed.iter().any(|held| covers(held, &steps)) {
            return;
        }
        self.sealed.push(steps.clone());
        self.spreads.push(steps);
    }

    fn rows_around(&self, key: &str) -> Vec<Steps> {
        let mut met: BTreeSet<&str> = BTreeSet::new();
        let mut rows = Vec::new();
        let mut climb: Vec<&str> = self.above.get(key).into_iter().flatten().copied().collect();
        while let Some(key) = climb.pop() {
            if !met.insert(key) {
                continue;
            }
            let part = self.parts.get(key);
            let repeat = part.and_then(|part| part.element.repeat.as_ref());
            let path = repeat.and_then(|repeat| repeat.state_path.as_str());
            rows.extend(path.map(segments));
            climb.extend(self.above.get(key).into_iter().flatten());
        }
        rows
    }

    fn written(&self, key: &str, places: &[Place]) -> Vec<Steps> {
        let mut steps = Vec::new();
        for place in places {
            match place {
                Place::At(at) => steps.push(at.clone()),
                Place::InItsRow => steps.extend(self.rows_around(key)),
                Place::Anywhere => steps.push(Steps::new()),
            }
        }
        steps
    }

    fn outcomes(&self) -> Vec<Steps> {
        let mut steps = Vec::new();
        for (key, part) in &self.parts {
            for act in part.acts.iter().filter(|act| act.validates) {
                steps.extend(self.written(key, &act.writes));
            }
        }
        steps
    }

    fn withhold(&mut self, key: &'a str) {
        let mut under = vec![key];
        while let Some(key) = under.pop() {
            if !self.withheld.insert(key) {
                continue;
            }
            let Some(part) = self.parts.get(key) else {
                continue;
            };
            let mut written = self.written(key, &part.inputs);
            for act in &part.acts {
                written.extend(self.written(key, &act.writes));
            }
            if part.element.props.contains_key("checks") {
                written.extend(self.outcomes());
            }
            under.extend(part.element.children.iter().map(String::as_str));
            written.into_iter().for_each(|steps| self.seal(steps));
        }
    }

    fn spread(&mut self, sealed: &[String]) {
        let mut reading = Vec::new();
        let mut written = Vec::new();
        for (key, part) in &self.parts {
            let mut reads_it = part.reads.meet(sealed);
            for act in &part.acts {
                let reads = act.reads.meet(sealed);
                reads_it |= reads & act.sends;
                if reads | act.writes.iter().any(|place| place.meets(sealed)) {
                    written.extend(self.written(key, &act.writes));
                }
            }
            if reads_it {
                reading.push(*key);
            }
        }
        written.into_iter().for_each(|steps| self.seal(steps));
        reading.into_iter().for_each(|key| self.withhold(key));
    }
}

/// What of a value stands at no sealed place and does not merely hold one, or none where nothing does.
fn unsealed(value: &Value, sealed: &[&[String]]) -> Option<Value> {
    if sealed.is_empty() {
        return Some(value.clone());
    }
    if sealed.iter().any(|steps| steps.is_empty()) {
        return None;
    }
    let part = |step: &str, value: &Value| {
        let below = sealed.iter().filter(|steps| same_step(&steps[0], step));
        let below: Vec<&[String]> = below.map(|steps| &steps[1..]).collect();
        unsealed(value, &below)
    };
    match value {
        Value::Object(map) => {
            let parts = map.iter();
            let parts = parts.filter_map(|(name, value)| Some((name.clone(), part(name, value)?)));
            let parts: Map<String, Value> = parts.collect();
            (!parts.is_empty()).then_some(Value::Object(parts))
        }
        Value::Array(items) => {
            let parts = items.iter().enumerate();
            let parts = parts.map(|(at, item)| part(&at.to_string(), item).unwrap_or_default());
            let mut parts: Vec<Value> = parts.collect();
            let last = parts.iter().rposition(|part| !part.is_null());
            parts.truncate(last.map_or(0, |last| last + 1));
            (!parts.is_empty()).then_some(Value::Array(parts))
        }
        _ => None,
    }
}

/// What an answer may reach on a screen, whichever it is and whether or not it came: the places of
/// its state, and the elements that open no link and send no op.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Withheld {
    places: Vec<Steps>,
    elements: BTreeSet<String>,
}

impl Withheld {
    pub fn elements(&self) -> impl Iterator<Item = &String> {
        self.elements.iter()
    }

    pub fn contains(&self, element: &str) -> bool {
        self.elements.contains(element)
    }

    /// Whether an answer may have reached some of what is at `path`.
    pub fn reaches(&self, path: &str) -> bool {
        let path = segments(path);
        self.places.iter().any(|place| meets(place, &path))
    }

    /// Whether it withholds all that `other` does: only then does what stood under `other` keep in
    /// under it.
    pub fn covers(&self, other: &Self) -> bool {
        let is_covered = |steps: &Steps| self.places.iter().any(|place| covers(place, steps));
        other.places.iter().all(is_covered) & other.elements.is_subset(&self.elements)
    }

    /// The state without what an answer may have reached: the same whatever was answered.
    pub fn open(&self, state: &Value) -> Value {
        let places: Vec<&[String]> = self.places.iter().map(Vec::as_slice).collect();
        unsealed(state, &places).unwrap_or_default()
    }
}

/// What a screen that is answered at `answered` withholds.
pub(crate) fn withheld<'a>(
    elements: &Elements,
    answered: impl Iterator<Item = &'a String>,
) -> Withheld {
    let answered: Vec<Steps> = answered.map(|path| segments(path)).collect();
    if answered.is_empty() {
        return Withheld::default();
    }
    let mut flow = Flow::of(elements);
    answered.into_iter().for_each(|steps| flow.seal(steps));
    while let Some(sealed) = flow.spreads.pop() {
        flow.spread(&sealed);
    }
    Withheld {
        elements: flow.withheld.into_iter().map(str::to_owned).collect(),
        places: flow.sealed,
    }
}
