//! What a drawn spec keeps between renders: its hydrator, its state model, each field's text, what
//! is open or touched, what it asks, and an action waiting for approval; and the actions that
//! change it.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::{Map, Value, json};
use view::design::wanted::Wanted;
use view::design::{Ladder, Moves, Once, Results, Said, Stood, Told};
use view::faces::Faces;
use view::methods::Description;
use view::prelude::*;
use view::{AppContext, Div, Ended, Host, Stateful, TextField};

use crate::catalog::{OP_ACTION, follow_ups};
use crate::checks;
use crate::draw::{Hooks, OpRequest, Setting, render};
use crate::expr::{self, Scope};
use crate::live::{Asker, Asks};
use crate::pointer::{self, Write};
use crate::send::{describing, sending};
use crate::settled::{self, Mark, Record, Settled, mark};
use crate::spec::{Hydrator, Spec};
use json_render_spec::overrun;

pub(crate) const WITHHELD_APPROVAL: &str = "withheld-approval";
pub(crate) const APPROVAL: &str = "approval";

/// The screens a view draws, one [`Surface`] by the key it gives each, whose faces they show and
/// where this device keeps what their reader settled on them; a clone holds the same ones.
#[derive(Clone, Default)]
pub struct Surfaces(Rc<RefCell<Drawn>>);

#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) surfaces: BTreeMap<String, Entity<Surface>>,
    record: Rc<Record>,
    reading: Option<Task<()>>,
    faces: Option<Entity<Faces>>,
    wanted: Wanted<BTreeSet<String>>,
    _asker: Option<Entity<Asker>>,
}

impl Surfaces {
    /// What a view keeps from its `attach` on: only there can its screens ask what their `queries`
    /// ask. The `Default` one asks nothing, and its screens stand as written.
    pub fn new(cx: &mut App) -> Self {
        let screens = Self::default();
        let (drawn, wanted) = (Rc::downgrade(&screens.0), screens.wanted());
        let asker = cx.new(|cx| Asker::new(drawn, &wanted, cx));
        screens.0.borrow_mut()._asker = Some(asker);
        screens
    }

    pub(crate) fn wanted(&self) -> Wanted<BTreeSet<String>> {
        self.0.borrow().wanted.clone()
    }

    pub fn get(&self, key: &str, cx: &mut App) -> Entity<Surface> {
        let drawn = &mut *self.0.borrow_mut();
        let record = &drawn.record;
        let surface = drawn.surfaces.entry(key.to_owned());
        let made = surface.or_insert_with(|| {
            cx.new(|_| Surface {
                screen: key.to_owned(),
                record: record.clone(),
                ..Surface::default()
            })
        });
        made.clone()
    }

    pub fn unread(&self, key: &str, source: &str, cx: &mut App) -> Option<String> {
        self.get(key, cx).update(cx, |surface, _| {
            surface.hydrate(source);
            surface.unread(source)
        })
    }

    pub fn draw(
        &self,
        key: &str,
        source: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
    ) -> AnyElement {
        self.draw_as(Setting::default(), key, source, ladder, theme, cx)
    }

    pub fn draw_as(
        &self,
        setting: Setting<'_>,
        key: &str,
        source: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
    ) -> AnyElement {
        let surface = self.get(key, cx);
        let faces = self.0.borrow().faces.clone();
        let Setting {
            stance,
            written,
            place,
            asks_its_reader,
        } = setting;
        let hooks = Hooks {
            stance,
            submit: Some(sending(&surface)),
            describe: Some(describing(&surface)),
            faces: faces.map(|faces| faces.get().clone()),
            written,
            place: place.map(str::to_owned),
            asks_its_reader,
        };
        let drawn = render(&surface, key, source, ladder, theme, &hooks, cx);
        self.asking(key, &surface, drawn)
    }

    /// Whose face stands for each account a spec names, from the view's own accounts.
    pub fn wear(&self, accounts: &Faces, cx: &mut App) {
        let held = self.0.borrow().faces.clone();
        let Some(held) = held else {
            let faces = cx.new(|_| accounts.clone());
            self.0.borrow_mut().faces = Some(faces);
            self.draw_again(cx);
            return;
        };
        if held.get().same_as(accounts) {
            return;
        }
        held.update(cx, |faces, cx| {
            *faces = accounts.clone();
            cx.notify();
        });
    }

    /// Keeps which ops are settled under `key` of this device; another key is another reader, whose
    /// screens start over.
    pub fn keep_at(&self, key: Option<String>, cx: &mut App) {
        if self.0.borrow().record.key() == key.as_deref() {
            return;
        }
        let record = Rc::new(Record::at(key.clone()));
        let before = {
            let mut drawn = self.0.borrow_mut();
            drawn.record = record.clone();
            drawn.reading = None;
            std::mem::take(&mut drawn.surfaces)
        };
        notify_all(before.into_values().collect(), cx);
        let Some(key) = key else {
            return;
        };
        let host = cx.host();
        let kept = settled::read(&host, &key);
        let drawn = Rc::downgrade(&self.0);
        let reading = cx.spawn(async move |cx| match kept.await {
            Ok(kept) => {
                record.take(kept);
                record.save(&host);
                let drawn = drawn.upgrade().map(Surfaces);
                let drawn =
                    drawn.map(|drawn| drawn.0.borrow().surfaces.values().cloned().collect());
                notify_all(drawn.unwrap_or_default(), cx);
            }
            Err(refusal) => host.log(format!("the ops settled on a screen refused: {refusal}")),
        });
        self.0.borrow_mut().reading = Some(reading);
    }

    fn draw_again(&self, cx: &mut App) {
        let drawn = self.0.borrow().surfaces.values().cloned().collect();
        notify_all(drawn, cx);
    }
}

pub(crate) fn notify_all<C: AppContext>(surfaces: Vec<Entity<Surface>>, cx: &mut C) {
    for surface in surfaces {
        surface.update(cx, |_, cx| cx.notify());
    }
}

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
    /// says what the event came to, where it shows away from what was pressed
    Say(String),
}

/// How a card shows the op it would send. What its program says it does comes first, and the op as it
/// is written stays a press away.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shows {
    #[default]
    Unasked,
    Asked,
    /// What the op holds, by its program's schema, beside what that program says of it if it does.
    Told(Description),
    /// Its program says the whole of what it does, so the card need not name who it goes to.
    Worded(Description),
    /// Nothing puts it into words.
    Written,
}

/// An action held for the reader's approval: what the card says, the op it sends exactly as
/// shown, and the actions it lets run.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub title: String,
    pub message: String,
    pub sends: Option<OpRequest>,
    pub shows: Shows,
    pub approve: String,
    pub bindings: Vec<Value>,
    pub scope: Scope,
}

struct Approval {
    button: Option<String>,
    pending: Pending,
}

/// What a spec's source says, read once for as far as it goes, whichever draw meets it first, and
/// the state model: what its reader wrote, over what the source starts it with.
#[derive(Default)]
struct Hydrated {
    hydrator: Hydrator,
    spec: Rc<Spec>,
    seeded: Value,
    state: Rc<Value>,
}

/// The row and the column of one cell of a chart. A chart of one row, as a line graph is, has row 0.
pub(crate) type Spot = [usize; 2];

/// One drawn spec: its source as read, its state model, what is open, touched or typed, the actions
/// waiting for approval (by whether an answer may have set them off, so one never takes the place of
/// the other), and what became of the ops approved on it.
#[derive(Default)]
pub struct Surface {
    screen: String,
    hydrated: Hydrated,
    fields: RefCell<HashMap<String, TextField>>,
    local: HashMap<String, Value>,
    open: BTreeSet<String>,
    touched: BTreeSet<String>,
    pending: BTreeMap<bool, Approval>,
    record: Rc<Record>,
    following: BTreeMap<Mark, (Value, Scope)>,
    /// The op that ran last while this screen is open, until another is sent from it.
    ran_last: Option<Mark>,
    notice: Option<String>,
    results: Results,
    alerts: Told,
    minted: BTreeMap<Vec<String>, u64>,
    asks: Asks,
    once: Once<String>,
    came: Moves<String, bool>,
    pointed: RefCell<Option<(String, Spot)>>,
    stood: RefCell<HashMap<String, Stood>>,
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

impl Surface {
    fn mark(&self, op: &OpRequest) -> Mark {
        mark(&self.screen, &format!("{} {}", op.program, op.op))
    }

    fn state_mut(&mut self) -> &mut Value {
        Rc::make_mut(&mut self.hydrated.state)
    }

    fn mint(&mut self, list: &str, value: &Value) -> Value {
        match value {
            Value::String(text) if text == "$id" => {
                let minted = self.minted.entry(pointer::segments(list)).or_default();
                *minted += 1;
                Value::String(format!("id-{minted}"))
            }
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), self.mint(list, value)))
                    .collect(),
            ),
            Value::Array(items) => {
                Value::Array(items.iter().map(|item| self.mint(list, item)).collect())
            }
            other => other.clone(),
        }
    }

    pub(crate) fn spec(&self) -> Rc<Spec> {
        self.hydrated.spec.clone()
    }

    pub(crate) fn asks(&self) -> &Asks {
        &self.asks
    }

    pub(crate) fn asks_mut(&mut self) -> &mut Asks {
        &mut self.asks
    }

    /// Puts `value` at `path` unless the screen would then draw more than there is room for.
    pub(crate) fn lay(&mut self, path: &str, value: Value) -> Result<(), String> {
        let before = self.state();
        self.set(path, value);
        match overrun(&self.spec(), &self.state()) {
            None => Ok(()),
            Some(issue) => {
                self.hydrated.state = before;
                Err(issue.message)
            }
        }
    }

    pub(crate) fn set(&mut self, path: &str, value: Value) {
        pointer::write(self.state_mut(), path, value, Write::Set);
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
            Effect::Say(words) => self.results.say(words.clone()),
        }
    }

    fn params(&self, binding: &Value, scope: &Scope) -> Map<String, Value> {
        let params = binding.get("params").and_then(Value::as_object);
        params
            .map(|params| {
                params
                    .iter()
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            expr::resolve_param(value, &self.state(), scope),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn is_op(binding: &Value) -> bool {
        binding.get("action").and_then(Value::as_str) == Some(OP_ACTION)
    }

    fn asks_first(binding: &Value) -> bool {
        Self::is_op(binding) || binding.get("confirm").is_some()
    }

    fn request(&self, binding: &Value, scope: &Scope) -> Option<OpRequest> {
        if scope.withheld | !Self::is_op(binding) {
            return None;
        }
        let params = self.params(binding, scope);
        Some(OpRequest {
            program: params.get("program").map(expr::to_text).unwrap_or_default(),
            op: params.get("op").cloned().unwrap_or(Value::Null),
        })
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
                    let value = self.mint(&path, params.get("value").unwrap_or(&Value::Null));
                    pointer::write(self.state_mut(), &format!("{path}/-"), value, Write::Add);
                }
                if let Some(clear) = text("clearStatePath") {
                    self.set(&clear, Value::String(String::new()));
                }
            }
            "removeState" => {
                let index = params.get("index").and_then(expr::number);
                if let Some((path, index)) = text("statePath").zip(index) {
                    pointer::remove(self.state_mut(), &format!("{path}/{}", index as usize));
                }
            }
            "validateForm" => {
                let path = text("statePath").unwrap_or_else(|| "/formValidation".to_owned());
                let outcome = self.validate_form();
                self.set(&path, outcome);
            }
            OP_ACTION => op = self.request(binding, scope),
            other => self.tell(say!(other_is_not_action_this, other)),
        }
        if op.is_none() {
            self.follow_up(binding, "onSuccess", scope);
        }
        op
    }

    fn marks(&self, binding: &Value, scope: &Scope) -> Option<Mark> {
        let op = self.request(binding, scope)?;
        Some(self.mark(&op))
    }

    fn asked(&self, bindings: &[Value], scope: &Scope) -> Option<Mark> {
        bindings
            .iter()
            .find_map(|binding| self.marks(binding, scope))
    }

    fn follow_up(&mut self, binding: &Value, outcome: &str, scope: &Scope) {
        for step in &follow_ups(binding, outcome) {
            if let Some(Value::Object(writes)) = step.get("set") {
                for (path, value) in writes {
                    let value = expr::resolve(value, &self.state(), scope);
                    self.set(path, value);
                }
            }
            if step.get("action").is_some() {
                let _ = self.run(None, std::slice::from_ref(step), scope);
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
            Some(path) => expr::read(&self.state(), path),
            None => self.local.get(id).cloned().unwrap_or_else(|| {
                let prop = natural.iter().find_map(|name| element_props.get(*name));
                prop.map(|value| expr::resolve(value, &self.state(), scope))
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
                    .map(|args| expr::resolve(args, &self.state(), scope))
                    .unwrap_or(Value::Null);
                let message = check.get("message").and_then(Value::as_str).unwrap_or(kind);
                (!checks::passes(kind, &value, &args)).then(|| message.to_owned())
            })
            .collect()
    }

    fn validate_form(&mut self) -> Value {
        let spec = self.spec();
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

    fn watchers(&self, before: &Value) -> Vec<(Vec<Value>, Scope)> {
        let spec = self.spec();
        let mut fired = Vec::new();
        for (key, element) in &spec.elements {
            let is_withheld = spec.withheld.contains(key);
            for (path, bindings) in &element.watch {
                let moved = pointer::get(before, path) != pointer::get(&self.state(), path);
                if moved {
                    let scope = Scope {
                        withheld: is_withheld | spec.withheld.reaches(path),
                        ..Scope::default()
                    };
                    fired.push((bindings.clone(), scope));
                }
            }
        }
        fired
    }

    fn run(&mut self, button: Option<&str>, bindings: &[Value], scope: &Scope) -> Vec<OpRequest> {
        let mut ops = Vec::new();
        for (at, binding) in bindings.iter().enumerate() {
            if Self::is_op(binding) & scope.withheld {
                self.tell(say!(not_sent_it_could_tell));
                return ops;
            }
            if Self::asks_first(binding) {
                let held = Approval {
                    button: button.map(str::to_owned),
                    pending: self.hold(binding, &bindings[at..], scope),
                };
                self.pending.insert(scope.withheld, held);
                return ops;
            }
            ops.extend(self.perform(binding, scope));
        }
        ops
    }

    fn hold(&self, binding: &Value, rest: &[Value], scope: &Scope) -> Pending {
        let said = |name: &str| {
            binding
                .get("confirm")
                .and_then(|confirm| confirm.get(name))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let action = binding
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let sends = self.request(binding, scope);
        let default_title = match &sends {
            Some(op) => say!(send_op_to_program, program = op.program),
            None => say!(run_action, action),
        };
        let approve = match &sends {
            Some(_) => say!(send_as_you).to_owned(),
            None => said("confirmLabel").unwrap_or_else(|| say!(approve).to_owned()),
        };
        Pending {
            title: said("title").unwrap_or(default_title),
            message: said("message").unwrap_or_default(),
            sends,
            shows: Shows::default(),
            approve,
            bindings: rest.to_vec(),
            scope: scope.clone(),
        }
    }
}

impl Surface {
    /// Reads `source` as far as it goes. What stood under an earlier text stands on only where this
    /// one keeps in all that one did: an answer the one kept in would leave by the other.
    pub fn hydrate(&mut self, source: &str) -> Rc<Spec> {
        let spec = self.hydrated.hydrator.feed(source);
        if !spec.withheld.covers(&self.hydrated.spec.withheld) {
            self.start_over();
        }
        let hydrated = &mut self.hydrated;
        if spec.state != hydrated.seeded {
            fill_missing(Rc::make_mut(&mut hydrated.state), &spec.state);
            hydrated.seeded = spec.state.clone();
        }
        hydrated.spec = spec.clone();
        spec
    }

    fn start_over(&mut self) {
        let hydrated = Hydrated {
            hydrator: std::mem::take(&mut self.hydrated.hydrator),
            ..Hydrated::default()
        };
        *self = Self {
            screen: std::mem::take(&mut self.screen),
            record: self.record.clone(),
            asks: self.asks.anew(),
            hydrated,
            ..Self::default()
        };
    }

    /// Why the source it last read does not draw.
    pub fn unread(&self, source: &str) -> Option<String> {
        let spec = self.spec();
        let root = spec.root.as_ref();
        let stands = root.is_some_and(|root| spec.elements.contains_key(root));
        if spec.complete & stands {
            return None;
        }
        let issues = json_render_spec::check(source).into_iter();
        let why = issues.map(|issue| issue.message).next();
        Some(why.unwrap_or_else(|| say!(json_names_no_root).to_owned()))
    }

    pub(crate) fn plays(&self, part: String, app: &App) -> bool {
        self.once.plays(part, app)
    }

    pub(crate) fn waited(&self, id: &str, came: bool, app: &App) -> bool {
        let moved = self.came.row(id.to_owned(), came, app);
        came & moved.is_some_and(|moved| !moved.from)
    }

    /// A hand went to this spot of `chart`, or left the chart. One spot of a screen is under a hand
    /// at a time.
    pub(crate) fn point(&mut self, chart: &str, at: Option<Spot>) {
        let pointed = self.pointed.get_mut();
        match at {
            Some(at) => *pointed = Some((chart.to_owned(), at)),
            None => {
                pointed.take_if(|(under, _)| under == chart);
            }
        }
    }

    /// The spot of `chart` under a hand, asked once in every render that draws the chart, with the
    /// spots it has now. A chart that left the screen from under a hand never hears it leave, and
    /// neither does a spot its data no longer has: both let the hand go here.
    pub(crate) fn pointed(
        &self,
        chart: &str,
        is_drawn: impl FnOnce(Spot) -> bool,
        app: &App,
    ) -> Option<Spot> {
        let mut stood = self.stood.borrow_mut();
        let stood = stood.entry(chart.to_owned()).or_default().until(app);
        let mut pointed = self.pointed.borrow_mut();
        pointed.take_if(|(under, at)| under == chart && !(stood && is_drawn(*at)));
        let here = pointed.as_ref().filter(|(under, _)| under == chart);
        here.map(|(_, at)| *at)
    }

    pub fn state(&self) -> Rc<Value> {
        self.hydrated.state.clone()
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.open.contains(id)
    }

    pub fn local(&self, id: &str) -> Option<Value> {
        self.local.get(id).cloned()
    }

    pub fn notice(&self) -> Option<String> {
        self.notice.clone()
    }

    pub fn tell(&mut self, notice: impl Into<String>) {
        let notice = notice.into();
        self.results.say(notice.clone());
        self.notice = Some(notice);
    }

    pub(crate) fn told(&self, alerts: &[String], app: &App) -> [Stateful<Div>; 2] {
        let place = match self.spec().complete {
            true => "alerts",
            false => "alerts-to-come",
        };
        let alerts = (!alerts.is_empty()).then(|| Said::alert(alerts.join(" ")));
        [
            self.results.told(app),
            self.alerts.tells(place, alerts, app),
        ]
    }

    pub(crate) fn waits_for_its_reader(&self) -> Vec<String> {
        let cards = [(false, APPROVAL), (true, WITHHELD_APPROVAL)];
        let cards = (cards.into_iter())
            .filter(|(withheld, _)| self.pending.contains_key(withheld))
            .map(|(_, card)| format!("{card}-cancel"));
        let (spec, state) = (self.spec(), self.state());
        let dialogs = spec.elements.iter().filter(|(_, element)| {
            let path = element.props.get("openPath").and_then(Value::as_str);
            let is_open = path.is_some_and(|path| expr::truthy(&expr::read(&state, path)));
            is_open & matches!(element.kind.as_str(), "Dialog" | "Drawer")
        });
        cards
            .chain(dialogs.map(|(key, _)| format!("{key}-close")))
            .collect()
    }

    /// What waits for approval of what an answer may have set off (`withheld`), or of the rest.
    pub fn pending(&self, withheld: bool) -> Option<Pending> {
        self.pending.get(&withheld).map(|held| held.pending.clone())
    }

    pub(crate) fn expanded(&self, button: &str, bindings: &[Value], scope: &Scope) -> Option<bool> {
        bindings.iter().any(Self::asks_first).then(|| {
            let held = self.pending.get(&scope.withheld);
            held.and_then(|held| held.button.as_deref()) == Some(button)
        })
    }

    /// The op held for approval that its program was not asked about yet.
    pub(crate) fn unasked_op(&self) -> Option<OpRequest> {
        let mut held = self.pending.values().map(|held| &held.pending);
        let unasked = held.find(|pending| pending.sends.is_some())?;
        (unasked.shows == Shows::Unasked).then(|| unasked.sends.clone())?
    }

    pub(crate) fn show_op(&mut self, op: &OpRequest, shows: &Shows) {
        let held = self.pending.values_mut().map(|held| &mut held.pending);
        for pending in held.filter(|pending| pending.sends.as_ref() == Some(op)) {
            pending.shows = shows.clone();
        }
    }

    /// The field that shows `text` of the model: it holds the caret, never a text of its own.
    pub fn field(&self, id: &str, text: &str) -> TextField {
        let mut fields = self.fields.borrow_mut();
        let field = fields.entry(id.to_owned());
        let field = field.or_insert_with(|| TextField::new(text));
        if field.text() != text {
            field.reset(text);
        }
        field.clone()
    }

    pub fn shown_problems(
        &self,
        id: &str,
        element_props: &Map<String, Value>,
        scope: &Scope,
    ) -> Vec<String> {
        match self.touched.contains(id) {
            true => self.problems(id, element_props, scope),
            false => Vec::new(),
        }
    }

    pub fn handle(
        &mut self,
        effects: &[Effect],
        bindings: &[Value],
        scope: &Scope,
    ) -> Vec<OpRequest> {
        self.handle_from(None, effects, bindings, scope)
    }

    pub(crate) fn handle_from(
        &mut self,
        button: Option<&str>,
        effects: &[Effect],
        bindings: &[Value],
        scope: &Scope,
    ) -> Vec<OpRequest> {
        let before = self.state();
        for effect in effects {
            self.apply(effect);
        }
        let mut ops = self.run(button, bindings, scope);
        ops.extend(self.run_watchers(&before));
        ops
    }

    fn run_watchers(&mut self, before: &Value) -> Vec<OpRequest> {
        let mut ops = Vec::new();
        for (bindings, scope) in self.watchers(before) {
            ops.extend(self.run(None, &bindings, &scope));
        }
        ops
    }

    pub fn approve(&mut self, withheld: bool) -> Vec<OpRequest> {
        let Some(Approval { pending, button }) = self.pending.remove(&withheld) else {
            return Vec::new();
        };
        let before = self.state();
        let Some((first, rest)) = pending.bindings.split_first() else {
            return Vec::new();
        };
        let mut ops: Vec<OpRequest> = match pending.sends {
            Some(shown) => {
                let asked = self.mark(&shown);
                self.ran_last = None;
                self.record.settle(asked, Settled::Sending);
                let follows = (first.clone(), pending.scope.clone());
                self.following.insert(asked, follows);
                vec![shown]
            }
            None => self.perform(first, &pending.scope).into_iter().collect(),
        };
        ops.extend(self.run(button.as_deref(), rest, &pending.scope));
        ops.extend(self.run_watchers(&before));
        ops
    }

    pub fn cancel(&mut self, withheld: bool) {
        let Some(held) = self.pending.remove(&withheld) else {
            return;
        };
        self.results.say(say!(cancelled));
        if let Some(op) = held.pending.sends {
            self.record.settle(self.mark(&op), Settled::Cancelled);
        }
    }

    /// Drops what waits where nobody asked its reader for it, so the button offers it again.
    pub fn put_back(&mut self, withheld: bool) {
        if self.pending.remove(&withheld).is_some() {
            self.results.say(say!(cancelled));
        }
    }

    pub fn reject(&mut self, bindings: &[Value], scope: &Scope) {
        let Some(asks) = self.asked(bindings, scope) else {
            return;
        };
        let held = self.pending.get(&scope.withheld);
        let held = held.and_then(|held| held.pending.sends.as_ref());
        if held.map(|op| self.mark(op)) == Some(asks) {
            self.pending.remove(&scope.withheld);
        }
        self.results.say(say!(cancelled));
        self.record.settle(asks, Settled::Cancelled);
    }

    pub fn asks_op(&self, bindings: &[Value], scope: &Scope) -> bool {
        self.asked(bindings, scope).is_some()
    }

    /// How the approved `op` ended. One that may have run is never offered again.
    pub fn ended(&mut self, op: &OpRequest, ended: &Ended) {
        let asked = self.mark(op);
        match ended {
            Ended::Applied(_) => {
                self.record.settle(asked, Settled::Approved);
                self.ran_last = Some(asked);
                self.follow(asked, "onSuccess");
            }
            Ended::Unknown => {
                self.record.settle(asked, Settled::InDoubt);
                self.following.remove(&asked);
            }
            Ended::Refused(_) | Ended::Unsent(_) | Ended::Lost => self.offer_again(op),
        }
    }

    pub fn offer_again(&mut self, op: &OpRequest) {
        let asked = self.mark(op);
        self.record.forget(&asked);
        self.follow(asked, "onError");
    }

    fn follow(&mut self, asked: Mark, outcome: &str) {
        let Some((binding, scope)) = self.following.remove(&asked) else {
            return;
        };
        let before = self.state();
        self.follow_up(&binding, outcome, &scope);
        let _ = self.run_watchers(&before);
    }

    pub(crate) fn keep(&self, host: &Host) {
        self.record.save(host);
    }

    /// What became of the op these actions would send now.
    pub fn settled(&self, bindings: &[Value], scope: &Scope) -> Option<Settled> {
        bindings.iter().find_map(|binding| {
            let asks = self.marks(binding, scope)?;
            self.record.of(&asks)
        })
    }

    pub(crate) fn ran_last(&self, bindings: &[Value], scope: &Scope) -> bool {
        self.ran_last.is_some() & (self.asked(bindings, scope) == self.ran_last)
    }

    pub fn open_by_default(&self, id: &str, default_open: bool) -> bool {
        self.is_open(id) != default_open
    }
}
