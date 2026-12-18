//! What a drawn spec keeps between renders: its hydrator, its state model, each field's text,
//! what is open or touched, and an action waiting for approval; and the actions that change it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::{Map, Value, json};
use view::TextField;

use crate::catalog::{OP_ACTION, follow_ups};
use crate::checks;
use crate::draw::OpRequest;
use crate::expr::{self, Scope};
use crate::pointer::{self, Write};
use crate::spec::{Hydrator, Spec};

/// One drawn spec's kept state, a handle: a clone is the same surface.
#[derive(Clone, Default)]
pub struct Surface(Rc<RefCell<Kept>>);

/// The surfaces a view draws, by the key it gives each; a clone holds the same ones.
#[derive(Clone, Default)]
pub struct Surfaces(Rc<RefCell<HashMap<String, Surface>>>);

impl Surfaces {
    pub fn get(&self, key: &str) -> Surface {
        self.0
            .borrow_mut()
            .entry(key.to_owned())
            .or_default()
            .clone()
    }

    pub fn revision_under(&self, prefix: &str) -> u64 {
        self.0
            .borrow()
            .iter()
            .filter(|(key, _)| key.starts_with(prefix))
            .map(|(_, surface)| surface.revision())
            .sum()
    }

    /// Each surface's ops sent or cancelled, by the surface's key, those with any.
    pub fn settled(&self) -> BTreeMap<String, BTreeMap<String, Settled>> {
        self.0
            .borrow()
            .iter()
            .map(|(key, surface)| (key.clone(), surface.settled_kept()))
            .filter(|(_, settled)| !settled.is_empty())
            .collect()
    }

    pub fn keep(&self, kept: KeptSettled) {
        for (key, settled) in kept {
            let settled = settled.into_iter().map(|(asked, approved)| {
                let settled = match approved {
                    true => Settled::Approved,
                    false => Settled::Cancelled,
                };
                (asked, settled)
            });
            self.get(&key).keep_settled(settled);
        }
    }

    pub fn kept(&self) -> KeptSettled {
        let surfaces = self.settled().into_iter();
        surfaces
            .map(|(key, settled)| {
                let approved = settled
                    .into_iter()
                    .map(|(asked, settled)| (asked, settled == Settled::Approved));
                (key, approved.collect())
            })
            .collect()
    }
}

/// Each surface's ops sent (true) or cancelled (false), by the surface's key, as a host keeps them.
pub type KeptSettled = BTreeMap<String, BTreeMap<String, bool>>;

/// A change an event makes before its actions run.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// writes a value at a state path
    State(String, Value),
    /// keeps an unbound component's own value
    Local(String, Value),
    /// opens what is shut, or shuts what is open
    Toggle(String),
    /// shuts every one of these but the first, which it opens
    OpenOnly(String, Vec<String>),
    /// shows a field's problems from now on
    Touch(String),
}

/// What became of an op held for approval, shown in place of the press that asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settled {
    /// approved, and the host is sending it
    Sending,
    /// approved and sent
    Approved,
    /// the reader cancelled or rejected it
    Cancelled,
}

/// An action held for the reader's approval: what the card says, the op it sends exactly as
/// shown, and the actions it lets run.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub title: String,
    pub message: String,
    pub sends: Option<OpRequest>,
    pub approve: String,
    pub bindings: Vec<Value>,
    pub scope: Scope,
}

#[derive(Default)]
struct Kept {
    hydrator: Hydrator,
    spec: Rc<Spec>,
    state: Value,
    seeded: Value,
    fields: HashMap<String, TextField>,
    local: HashMap<String, Value>,
    open: BTreeSet<String>,
    touched: BTreeSet<String>,
    pending: Option<Pending>,
    settled: BTreeMap<String, Settled>,
    following: BTreeMap<String, (Value, Scope)>,
    notice: Option<String>,
    minted: u64,
    revision: u64,
}

fn sends(op: &OpRequest) -> String {
    format!("{} {}", op.program, op.op)
}

fn fill_missing(state: &mut Value, seed: &Value) {
    match (state, seed) {
        (Value::Object(state), Value::Object(seed)) => {
            for (key, value) in seed {
                match state.get_mut(key) {
                    Some(held) => fill_missing(held, value),
                    None => {
                        state.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (state @ Value::Null, seed) => *state = seed.clone(),
        _ => {}
    }
}

impl Kept {
    fn mint(&mut self, value: &Value) -> Value {
        match value {
            Value::String(text) if text == "$id" => {
                self.minted += 1;
                Value::String(format!("id-{}", self.minted))
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), self.mint(value)))
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(|item| self.mint(item)).collect()),
            other => other.clone(),
        }
    }

    fn set(&mut self, path: &str, value: Value) {
        pointer::write(&mut self.state, path, value, Write::Set);
    }

    fn apply(&mut self, effect: &Effect) {
        match effect {
            Effect::State(path, value) => self.set(path, value.clone()),
            Effect::Local(id, value) => {
                self.local.insert(id.clone(), value.clone());
            }
            Effect::Toggle(id) => {
                if !self.open.remove(id) {
                    self.open.insert(id.clone());
                }
            }
            Effect::OpenOnly(id, siblings) => {
                let was_open = self.open.contains(id);
                for sibling in siblings {
                    self.open.remove(sibling);
                }
                if !was_open {
                    self.open.insert(id.clone());
                }
            }
            Effect::Touch(id) => {
                self.touched.insert(id.clone());
            }
        }
    }

    fn params(&self, binding: &Value, scope: &Scope) -> Map<String, Value> {
        let params = binding.get("params").and_then(Value::as_object);
        params
            .map(|params| {
                params
                    .iter()
                    .map(|(key, value)| {
                        (key.clone(), expr::resolve_param(value, &self.state, scope))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn perform(&mut self, binding: &Value, scope: &Scope) -> Option<OpRequest> {
        let action = binding
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = self.params(binding, scope);
        let text = |name: &str| params.get(name).and_then(Value::as_str).map(str::to_owned);
        let mut op = None;
        match action {
            "setState" => {
                if let Some(path) = text("statePath") {
                    self.set(&path, params.get("value").cloned().unwrap_or(Value::Null));
                }
            }
            "pushState" => {
                if let Some(path) = text("statePath") {
                    let value = self.mint(params.get("value").unwrap_or(&Value::Null));
                    pointer::write(&mut self.state, &format!("{path}/-"), value, Write::Add);
                }
                if let Some(clear) = text("clearStatePath") {
                    self.set(&clear, Value::String(String::new()));
                }
            }
            "removeState" => {
                let index = params.get("index").and_then(expr::number);
                if let Some((path, index)) = text("statePath").zip(index) {
                    pointer::remove(&mut self.state, &format!("{path}/{}", index as usize));
                }
            }
            "validateForm" => {
                let path = text("statePath").unwrap_or_else(|| "/formValidation".to_owned());
                let outcome = self.validate_form();
                self.set(&path, outcome);
            }
            OP_ACTION => {
                let program = text("program").unwrap_or_default();
                let body = params.get("op").cloned().unwrap_or(Value::Null);
                op = Some(OpRequest { program, op: body });
            }
            other => self.notice = Some(format!("{other} is not an action this view knows")),
        }
        if op.is_none() {
            self.follow_up(binding, "onSuccess", scope);
        }
        op
    }

    fn asks(&self, binding: &Value, scope: &Scope) -> Option<String> {
        let action = binding.get("action").and_then(Value::as_str)?;
        if action != OP_ACTION {
            return None;
        }
        let params = self.params(binding, scope);
        let op = OpRequest {
            program: params.get("program").map(expr::to_text).unwrap_or_default(),
            op: params.get("op").cloned().unwrap_or(Value::Null),
        };
        Some(sends(&op))
    }

    fn asked(&self, bindings: &[Value], scope: &Scope) -> Option<String> {
        bindings
            .iter()
            .find_map(|binding| self.asks(binding, scope))
    }

    fn follow_up(&mut self, binding: &Value, outcome: &str, scope: &Scope) {
        for step in &follow_ups(binding, outcome) {
            if let Some(Value::Object(writes)) = step.get("set") {
                for (path, value) in writes {
                    let value = expr::resolve(value, &self.state, scope);
                    self.set(path, value);
                }
            }
            if step.get("action").is_some() {
                let _ = self.run(std::slice::from_ref(step), scope);
            }
        }
    }

    fn field_value(&self, id: &str, element_props: &Map<String, Value>, scope: &Scope) -> Value {
        let natural = ["value", "checked", "pressed", "selected"];
        let bound = expr::bindings(element_props, scope);
        let path = natural
            .iter()
            .find_map(|name| bound.get(*name).and_then(Value::as_str));
        match path {
            Some(path) => expr::read(&self.state, path),
            None => self.local.get(id).cloned().unwrap_or_else(|| {
                let prop = natural.iter().find_map(|name| element_props.get(*name));
                prop.map(|value| expr::resolve(value, &self.state, scope))
                    .unwrap_or(Value::Null)
            }),
        }
    }

    fn problems(&self, id: &str, element_props: &Map<String, Value>, scope: &Scope) -> Vec<String> {
        let Some(Value::Array(list)) = element_props.get("checks") else {
            return Vec::new();
        };
        let value = self.field_value(id, element_props, scope);
        list.iter()
            .filter_map(|check| {
                let kind = check.get("type").and_then(Value::as_str)?;
                let args = check
                    .get("args")
                    .map(|args| expr::resolve(args, &self.state, scope))
                    .unwrap_or(Value::Null);
                let message = check.get("message").and_then(Value::as_str).unwrap_or(kind);
                (!checks::passes(kind, &value, &args)).then(|| message.to_owned())
            })
            .collect()
    }

    fn validate_form(&mut self) -> Value {
        let spec = self.spec.clone();
        let mut errors = Map::new();
        for (key, element) in &spec.elements {
            if !element.props.contains_key("checks") {
                continue;
            }
            let scope = Scope::default();
            let name = element
                .props
                .get("name")
                .map(expr::to_text)
                .unwrap_or_else(|| key.clone());
            let found = self.problems(key, &element.props, &scope);
            self.touched.insert(key.clone());
            if !found.is_empty() {
                errors.insert(name, json!(found));
            }
        }
        json!({ "valid": errors.is_empty(), "errors": errors })
    }

    fn watchers(&self, before: &Value) -> Vec<Value> {
        let spec = self.spec.clone();
        let mut fired = Vec::new();
        for element in spec.elements.values() {
            for (path, bindings) in &element.watch {
                let moved = pointer::get(before, path) != pointer::get(&self.state, path);
                if moved {
                    fired.extend(bindings.iter().cloned());
                }
            }
        }
        fired
    }

    fn run(&mut self, bindings: &[Value], scope: &Scope) -> Vec<OpRequest> {
        let mut ops = Vec::new();
        for (at, binding) in bindings.iter().enumerate() {
            let action = binding
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let confirm = binding.get("confirm");
            let is_op = action == OP_ACTION;
            if is_op | confirm.is_some() {
                self.pending = Some(self.hold(binding, confirm, &bindings[at..], scope));
                return ops;
            }
            ops.extend(self.perform(binding, scope));
        }
        ops
    }

    fn hold(
        &self,
        binding: &Value,
        confirm: Option<&Value>,
        rest: &[Value],
        scope: &Scope,
    ) -> Pending {
        let said = |name: &str| {
            confirm
                .and_then(|confirm| confirm.get(name))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let params = self.params(binding, scope);
        let action = binding
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let sends = (action == OP_ACTION).then(|| OpRequest {
            program: params.get("program").map(expr::to_text).unwrap_or_default(),
            op: params.get("op").cloned().unwrap_or(Value::Null),
        });
        let default_title = match &sends {
            Some(op) => format!("Send an op to {}?", op.program),
            None => format!("Run {action}?"),
        };
        let approve = match &sends {
            Some(_) => "Send as you".to_owned(),
            None => said("confirmLabel").unwrap_or_else(|| "Approve".to_owned()),
        };
        Pending {
            title: said("title").unwrap_or(default_title),
            message: said("message").unwrap_or_default(),
            sends,
            approve,
            bindings: rest.to_vec(),
            scope: scope.clone(),
        }
    }
}

impl Surface {
    pub fn hydrate(&self, source: &str) -> Rc<Spec> {
        let mut kept = self.0.borrow_mut();
        let spec = kept.hydrator.feed(source);
        if spec.state != kept.seeded {
            fill_missing(&mut kept.state, &spec.state);
            kept.seeded = spec.state.clone();
        }
        kept.spec = spec.clone();
        spec
    }

    pub fn state(&self) -> Value {
        self.0.borrow().state.clone()
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.0.borrow().open.contains(id)
    }

    pub fn local(&self, id: &str) -> Option<Value> {
        self.0.borrow().local.get(id).cloned()
    }

    pub fn notice(&self) -> Option<String> {
        self.0.borrow().notice.clone()
    }

    pub fn tell(&self, notice: impl Into<String>) {
        let mut kept = self.0.borrow_mut();
        kept.notice = Some(notice.into());
        kept.revision += 1;
    }

    pub fn revision(&self) -> u64 {
        self.0.borrow().revision
    }

    pub fn pending(&self) -> Option<Pending> {
        self.0.borrow().pending.clone()
    }

    pub fn field(&self, id: &str, text: &str) -> TextField {
        let mut kept = self.0.borrow_mut();
        let field = kept
            .fields
            .entry(id.to_owned())
            .or_insert_with(|| TextField::new(text));
        if field.text() != text {
            field.reset(text);
        }
        field.clone()
    }

    pub fn problems(
        &self,
        id: &str,
        element_props: &Map<String, Value>,
        scope: &Scope,
    ) -> Vec<String> {
        let kept = self.0.borrow();
        match kept.touched.contains(id) {
            true => kept.problems(id, element_props, scope),
            false => Vec::new(),
        }
    }

    pub fn handle(&self, effects: &[Effect], bindings: &[Value], scope: &Scope) -> Vec<OpRequest> {
        let mut kept = self.0.borrow_mut();
        kept.revision += 1;
        let before = kept.state.clone();
        for effect in effects {
            kept.apply(effect);
        }
        let mut ops = kept.run(bindings, scope);
        let fired = kept.watchers(&before);
        ops.extend(kept.run(&fired, &Scope::default()));
        ops
    }

    pub fn approve(&self) -> Vec<OpRequest> {
        let mut kept = self.0.borrow_mut();
        let Some(pending) = kept.pending.take() else {
            return Vec::new();
        };
        kept.revision += 1;
        let before = kept.state.clone();
        let Some((first, rest)) = pending.bindings.split_first() else {
            return Vec::new();
        };
        let mut ops: Vec<OpRequest> = match pending.sends {
            Some(shown) => {
                kept.settled.insert(sends(&shown), Settled::Sending);
                let follows = (first.clone(), pending.scope.clone());
                kept.following.insert(sends(&shown), follows);
                vec![shown]
            }
            None => kept.perform(first, &pending.scope).into_iter().collect(),
        };
        ops.extend(kept.run(rest, &pending.scope));
        let fired = kept.watchers(&before);
        ops.extend(kept.run(&fired, &Scope::default()));
        ops
    }

    pub fn cancel(&self) {
        let mut kept = self.0.borrow_mut();
        if let Some(op) = kept.pending.take().and_then(|pending| pending.sends) {
            kept.settled.insert(sends(&op), Settled::Cancelled);
        }
        kept.revision += 1;
    }

    pub fn reject(&self, bindings: &[Value], scope: &Scope) {
        let mut kept = self.0.borrow_mut();
        let Some(asks) = kept.asked(bindings, scope) else {
            return;
        };
        let held = kept
            .pending
            .as_ref()
            .and_then(|pending| pending.sends.as_ref());
        if held.map(sends).as_ref() == Some(&asks) {
            kept.pending = None;
        }
        kept.settled.insert(asks, Settled::Cancelled);
        kept.revision += 1;
    }

    pub fn asks_op(&self, bindings: &[Value], scope: &Scope) -> bool {
        self.0.borrow().asked(bindings, scope).is_some()
    }

    /// Whether the host sent the approved `op`: sent, it settles as approved; not, it is offered again.
    pub fn sent(&self, op: &OpRequest, sent: bool) {
        let mut kept = self.0.borrow_mut();
        let asked = sends(op);
        match sent {
            true => kept.settled.insert(asked.clone(), Settled::Approved),
            false => kept.settled.remove(&asked),
        };
        if let Some((binding, scope)) = kept.following.remove(&asked) {
            let outcome = match sent {
                true => "onSuccess",
                false => "onError",
            };
            let before = kept.state.clone();
            kept.follow_up(&binding, outcome, &scope);
            let fired = kept.watchers(&before);
            let _ = kept.run(&fired, &Scope::default());
        }
        kept.revision += 1;
    }

    /// What became of the op these actions would send now.
    pub fn settled(&self, bindings: &[Value], scope: &Scope) -> Option<Settled> {
        let kept = self.0.borrow();
        bindings.iter().find_map(|binding| {
            let asks = kept.asks(binding, scope)?;
            kept.settled.get(&asks).copied()
        })
    }

    /// The ops sent or cancelled here, by what each sends, for a host to keep.
    pub fn settled_kept(&self) -> BTreeMap<String, Settled> {
        let kept = self.0.borrow();
        let settled = kept.settled.iter();
        settled
            .filter(|(_, settled)| **settled != Settled::Sending)
            .map(|(asked, settled)| (asked.clone(), *settled))
            .collect()
    }

    /// Settles ops as a host kept them, leaving any settled here since.
    pub fn keep_settled(&self, settled: impl IntoIterator<Item = (String, Settled)>) {
        let mut kept = self.0.borrow_mut();
        for (asked, settled) in settled {
            kept.settled.entry(asked).or_insert(settled);
        }
        kept.revision += 1;
    }

    pub fn open_by_default(&self, id: &str, default_open: bool) -> bool {
        self.is_open(id) != default_open
    }
}
