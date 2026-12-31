//! What a spec asks the network as its reader: `queries` names, by state path, a program, a query
//! of it and what of the answer stands at that path. The words are judged by the program's own
//! schema, the same way for whoever writes a spec and for whoever draws it.
use std::collections::{BTreeMap, BTreeSet};

use borsh_json::{Interface, spoken};
use serde_json::{Map, Value};

use crate::catalog::Issue;
use crate::flow::{self, Steps, covers, filled, sends_an_op};
use crate::pointer::{self, segments};
use crate::spec::{Element, Spec};

/// The word by which a query names its reader's account.
pub const ME: &str = "$me";
/// The word by which a query names the date it is where its reader is.
pub const TODAY: &str = "$today";

const FIELDS: [&str; 4] = ["program", "query", "at", "each"];

const NOT_OPENED: &str = "it reads what queries answer, or stands under what does, so its link opens nothing and its op is not sent: no reader’s answer leaves by them. Draw the link or the button where nothing around it reads an answer";

/// What stands at one state path: the answer of a program's query, the part of it taken (`at`), and
/// what each item of that part becomes (`each`).
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub program: String,
    pub query: Value,
    pub at: String,
    pub each: Option<Value>,
}

/// A spec's questions by the state path each answer stands at, or why one is no question.
pub type Questions = BTreeMap<String, Result<Question, String>>;

fn is_place(path: &str) -> bool {
    let steps = segments(path);
    let names_one = !steps.iter().any(|step| step == "-");
    path.starts_with('/') & names_one & !steps.is_empty()
}

fn reads_state(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            let itself = ["$state", "$bindState"];
            let itself = itself.iter().any(|name| map.contains_key(*name));
            let template = map.get("$template").and_then(Value::as_str);
            let by_template = template
                .into_iter()
                .flat_map(filled)
                .any(|name| name.starts_with('/'));
            itself | by_template | map.values().any(reads_state)
        }
        Value::Array(items) => items.iter().any(reads_state),
        _ => false,
    }
}

/// The fields of its row a value or a condition reads.
fn fields_read(value: &Value, out: &mut Vec<Steps>) {
    match value {
        Value::Object(map) => {
            let text = |name: &str| map.get(name).and_then(Value::as_str);
            out.extend(text("$item").map(segments));
            let names = text("$template").into_iter().flat_map(filled);
            out.extend(names.filter(|name| !name.starts_with('/')).map(segments));
            map.values().for_each(|value| fields_read(value, out));
        }
        Value::Array(items) => items.iter().for_each(|item| fields_read(item, out)),
        _ => {}
    }
}

fn is_worked_out(map: &Map<String, Value>) -> bool {
    map.keys().any(|key| key.starts_with('$'))
}

fn makes(each: &Value, steps: &[String]) -> bool {
    let Some((step, rest)) = steps.split_first() else {
        return true;
    };
    let part = match each {
        Value::Object(map) if is_worked_out(map) => return true,
        Value::Object(map) => map.get(step),
        Value::Array(items) => step.parse::<usize>().ok().and_then(|at| items.get(at)),
        _ => None,
    };
    part.is_some_and(|part| makes(part, rest))
}

fn is_as_made(each: &Value, written: &Value) -> bool {
    match (each, written) {
        (Value::Object(each), _) if is_worked_out(each) => true,
        (Value::Object(each), Value::Object(written)) => {
            let made = each.iter();
            let mut made = made.map(|(name, each)| (each, written.get(name)));
            let same_names = each.len() == written.len();
            same_names && made.all(|(each, field)| field.is_some_and(|it| is_as_made(each, it)))
        }
        (Value::Array(each), Value::Array(written)) => {
            let mut made = each.iter().zip(written);
            (each.len() == written.len()) && made.all(|(each, item)| is_as_made(each, item))
        }
        (Value::Object(_) | Value::Array(_), _) => false,
        (_, written) => !(written.is_object() | written.is_array()),
    }
}

fn says(value: &Value, said: &str) -> bool {
    match value {
        Value::String(word) => word == said,
        Value::Array(items) => items.iter().any(|item| says(item, said)),
        Value::Object(map) => map.values().any(|field| says(field, said)),
        _ => false,
    }
}

fn with(value: &Value, said: &str, is: &Value) -> Value {
    match value {
        Value::String(word) if word == said => is.clone(),
        Value::Array(items) => items.iter().map(|item| with(item, said, is)).collect(),
        Value::Object(map) => {
            let fields = map.iter();
            let fields = fields.map(|(name, field)| (name.clone(), with(field, said, is)));
            Value::Object(fields.collect())
        }
        other => other.clone(),
    }
}

impl Question {
    fn read(asked: &Value) -> Result<Self, String> {
        let map = asked
            .as_object()
            .ok_or("it is an object with a program and a query")?;
        if let Some(other) = map.keys().find(|key| !FIELDS.contains(&key.as_str())) {
            let known = FIELDS.join(", ");
            return Err(format!("it has no field {other}: its fields are {known}"));
        }
        let program = map.get("program").and_then(Value::as_str);
        let program = program
            .filter(|program| !program.is_empty())
            .ok_or("it names no program")?;
        let query = map.get("query").filter(|query| !query.is_null());
        let query = query.ok_or("it asks no query")?;
        let at = match map.get("at") {
            None | Some(Value::Null) => "",
            Some(Value::String(at)) if at.is_empty() | is_place(at) => at,
            Some(_) => return Err("its at is a path into the answer, like /tasks/items".into()),
        };
        let each = map.get("each").filter(|each| !each.is_null());
        if each.is_some_and(reads_state) {
            return Err("its each reads the item alone, by $item and $index".into());
        }
        Ok(Self {
            program: program.to_owned(),
            query: spoken(query),
            at: at.to_owned(),
            each: each.cloned(),
        })
    }

    fn stands_with(&self, written: &Value) -> Result<(), String> {
        if self.asks_for_its_reader() {
            return Err("it asks for its reader by $me, so state holds nothing at its path: what one account reads is not what another does".into());
        }
        let Some(each) = &self.each else {
            return Ok(());
        };
        let rows = written.as_array();
        let as_made = rows.is_some_and(|rows| rows.iter().all(|row| is_as_made(each, row)));
        match as_made {
            true => Ok(()),
            false => {
                Err("what state holds at its path is not a list of what its each makes".into())
            }
        }
    }

    pub fn asks_for_its_reader(&self) -> bool {
        says(&self.query, ME)
    }

    pub fn asks_for_the_day(&self) -> bool {
        says(&self.query, TODAY)
    }

    /// The query as account `me` asks it on the day it is there, written like 2026-12-31.
    pub fn asked(&self, me: Option<u64>, today: Option<&str>) -> Value {
        let mut query = self.query.clone();
        if let Some(me) = me {
            query = with(&query, ME, &Value::from(me));
        }
        if let Some(today) = today {
            query = with(&query, TODAY, &Value::from(today));
        }
        query
    }

    fn reaches(&self, interface: &Interface, below: &[String]) -> Result<(), String> {
        let steps: Steps = segments(&self.at)
            .into_iter()
            .chain(below.iter().cloned())
            .collect();
        let reached = interface.reply_at(&steps.join("."));
        reached.map(|_| ()).map_err(|fault| fault.to_string())
    }

    fn fits_each(&self, interface: &Interface) -> Result<(), String> {
        let Some(each) = &self.each else {
            return Ok(());
        };
        let row = Steps::from(["0".to_owned()]);
        (self.reaches(interface, &row)).map_err(|why| format!("each takes a list: {why}"))?;
        let mut fields = Vec::new();
        fields_read(each, &mut fields);
        for field in fields {
            let below: Steps = row.iter().cloned().chain(field).collect();
            (self.reaches(interface, &below)).map_err(|why| format!("each: {why}"))?;
        }
        Ok(())
    }

    fn holds(&self, interface: &Interface, below: &[String]) -> Result<(), String> {
        let read = || below.join("/");
        match (&self.each, below.split_first()) {
            (None, _) => self
                .reaches(interface, below)
                .map_err(|why| format!("an element reads {} of it: {why}", read())),
            (Some(each), Some((_, field))) if !makes(each, field) => Err(format!(
                "an element reads {} of it, which each makes no part of",
                read()
            )),
            _ => Ok(()),
        }
    }

    /// The part of a whole answer it takes.
    pub fn part<'a>(&self, reply: &'a Value) -> Result<&'a Value, String> {
        let part = pointer::get(reply, &self.at);
        part.ok_or_else(|| format!("{} answers nothing at {}", self.program, self.at))
    }
}

/// Why the program `interface` is of would not take the question at `path` from account `me`, or
/// answers nothing where the spec reads it.
pub fn misfit(
    spec: &Spec,
    path: &str,
    question: &Question,
    interface: &Interface,
    me: Option<u64>,
) -> Option<String> {
    let fits = || {
        let encoded = interface.encode_query(&question.asked(me, None));
        encoded.map_err(|fault| fault.to_string())?;
        question.reaches(interface, &[])?;
        question.fits_each(interface)?;
        let read = read_below(spec, &segments(path));
        let mut read = read.iter();
        read.try_for_each(|below| question.holds(interface, below))
    };
    fits().err()
}

struct Below<'a> {
    spec: &'a Spec,
    answered: &'a [String],
    found: BTreeSet<Steps>,
    met: BTreeSet<(&'a str, Steps)>,
}

impl<'a> Below<'a> {
    fn note(&mut self, read: Steps) {
        let below = covers(self.answered, &read).then(|| read[self.answered.len()..].to_vec());
        self.found.extend(below.filter(|below| !below.is_empty()));
    }

    fn row(&mut self, row: &[String], values: impl Iterator<Item = &'a Value>) {
        let mut fields = Vec::new();
        values.for_each(|value| fields_read(value, &mut fields));
        for field in fields {
            self.note(row.iter().cloned().chain(field).collect());
        }
    }

    fn rows(&mut self, element: &'a Element, of: Steps) {
        let first = |of: Steps| -> Steps { of.into_iter().chain(["0".to_owned()]).collect() };
        let room = self.spec.bytes;
        let row = first(of);
        self.row(&row, element.visible.iter());
        let children = element.children.iter();
        let mut under: Vec<(&str, Steps)> = children.map(|child| (&**child, row.clone())).collect();
        while let Some((key, row)) = under.pop() {
            let is_new = self.met.insert((key, row.clone()));
            let has_room = self.met.len() <= room;
            let element = self.spec.elements.get(key);
            let Some(element) = element.filter(|_| is_new & has_room) else {
                continue;
            };
            self.row(&row, element.props.values());
            let inner = match &element.repeat {
                None => {
                    self.row(&row, element.visible.iter());
                    row
                }
                Some(repeat) => {
                    let Some(field) = pointer::row_field(&repeat.state_path) else {
                        continue;
                    };
                    let list: Steps = row.into_iter().chain(segments(field)).collect();
                    self.note(list.clone());
                    first(list)
                }
            };
            under.extend(
                element
                    .children
                    .iter()
                    .map(|child| (&**child, inner.clone())),
            );
        }
    }
}

/// Each part of what is answered at `answered` the spec reads, a row standing for every row.
fn read_below(spec: &Spec, answered: &[String]) -> BTreeSet<Steps> {
    let mut below = Below {
        spec,
        answered,
        found: BTreeSet::new(),
        met: BTreeSet::new(),
    };
    for element in spec.elements.values() {
        for read in flow::state_read(element) {
            below.note(read);
        }
        let repeated = element.repeat.as_ref();
        let path = repeated.and_then(|repeat| repeat.state_path.as_str());
        let of_the_answer = path.map(segments).filter(|path| covers(answered, path));
        if let Some(path) = of_the_answer {
            below.rows(element, path);
        }
    }
    below.found
}

/// Each question `queries` holds, judged beside what `state` holds at its path.
pub(crate) fn read(queries: Option<&Value>, state: &Value) -> Questions {
    let Some(queries) = queries.filter(|queries| !queries.is_null()) else {
        return Questions::new();
    };
    let Some(queries) = queries.as_object() else {
        let why = "it is an object with a question under each state path";
        return [(String::new(), Err(why.to_owned()))].into();
    };
    let places: Vec<(&String, Steps)> = queries.keys().map(|path| (path, segments(path))).collect();
    let read = |path: &String, asked: &Value| {
        if !is_place(path) {
            return Err("its key is a state path, like /rows".to_owned());
        }
        let steps = segments(path);
        let around = |(other, outer): &&(&String, Steps)| (*other != path) & covers(outer, &steps);
        if let Some((outer, _)) = places.iter().find(around) {
            return Err(format!("it stands within {outer}, which is answered whole"));
        }
        let question = Question::read(asked)?;
        match pointer::get(state, path) {
            None | Some(Value::Null) => {}
            Some(written) => question.stands_with(written)?,
        }
        Ok(question)
    };
    let questions = queries.iter();
    let questions = questions.map(|(path, asked)| (path.clone(), read(path, asked)));
    questions.collect()
}

/// What is said of the question at `path`.
pub fn named(path: &str, said: &str) -> String {
    format!("queries {path}: {said}")
}

pub(crate) fn issues(spec: &Spec) -> Vec<Issue> {
    let unread = spec.queries.iter().filter_map(|(path, question)| {
        let why = question.as_ref().err()?;
        Some(Issue {
            element: String::new(),
            message: named(path, why),
        })
    });
    let kept_in = spec.withheld.elements().filter_map(|key| {
        let element = spec.elements.get(key)?;
        let is_a_link = (element.kind == "Link") & element.props.contains_key("href");
        (is_a_link | sends_an_op(element)).then(|| Issue {
            element: key.clone(),
            message: NOT_OPENED.to_owned(),
        })
    });
    unread.chain(kept_in).collect()
}
