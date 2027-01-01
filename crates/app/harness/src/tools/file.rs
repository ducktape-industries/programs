//! Tools written as files, an agent's own, shared or brought in a running program's code: TOML that
//! names an input and the queries, ops, service and workspace calls it sends, `$` naming earlier
//! results; checked as it or what runs changes (`folder`, `brought`) and as a call runs it.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ::program::within::{Sealed, filler};
use ::program::{BlobId, Error, ExecCtx, HashKind, QueryCtx, code, invalid, not_found};
use abi::role::halo::http;
use files_trait::{Node, Snapshot, Which, home};
use identity_role::AccountNumber;
use pending_trait::{Delivery, stream};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::files::Content;
use super::{Run, Seat, Write, object};
use crate::calls::refusal;
use crate::copies::read;
use crate::pictures::{self, Format, Picture};
use crate::schema::{self, Interface, Keeps, schema_of};
use crate::state::{Requested, Streamed, ToolAsked};
use crate::{PART, ToolKind, ToolSource};

mod brought;
mod flow;
mod folder;
mod shown;

#[cfg(test)]
pub(crate) use brought::Brought;
pub(crate) use brought::{BROUGHT, TEXTS};
use folder::ToolRead;
pub(crate) use folder::{FILES, FOLDERS};
pub(crate) use shown::{Found, Kept, Shown};

pub(crate) const SHARED: &str = "/shared/tools";

pub(crate) fn folders(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<String>, Error> {
    let own = home(ctx, agent)?.map(|home| format!("{home}/tools"));
    Ok(own.into_iter().chain([SHARED.to_owned()]).collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    name: String,
    doing: Option<String>,
    icon: Option<String>,
    kind: Option<Said>,
    description: String,
    #[serde(default)]
    input: BTreeMap<String, Field>,
    #[serde(default)]
    step: Vec<flow::Step>,
    script: Option<String>,
    returns: Option<Returns>,
    #[serde(default)]
    answer: super::Answer,
}

// what a file says of itself that its steps do not show: an op of it that only reads is one it asks
// for the answer, as where that arrives blocks later
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Said {
    Looks,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    schema: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    query: Option<String>,
    op: Option<String>,
    service: Option<String>,
    workspace: Option<WantedMachine>,
    compute: Option<Wanted>,
    tool: Option<String>,
    method: Option<String>,
    target: Option<String>,
    stream: Option<bool>,
    body: Option<Value>,
    keep: Option<String>,
    #[serde(rename = "as")]
    bind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WantedMachine {
    #[serde(default)]
    labels: Vec<String>,
    node: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wanted {
    #[serde(default)]
    labels: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Returns {
    text: Option<String>,
    json: Option<String>,
    elsewhere: Option<String>,
    unanswered_at: Option<UnansweredAt>,
}

// the place whose messages the answer holds: harness adds those an agent left without an answer
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct UnansweredAt {
    program: String,
    kind: String,
    id: String,
    thread: Option<String>,
}

#[derive(Clone)]
enum Returned {
    Text(String),
    Json {
        json: String,
        // where it is true, the answer brings the search of the whole network
        elsewhere: Option<String>,
        unanswered_at: Option<UnansweredAt>,
    },
}

impl Returned {
    fn said(&self) -> &str {
        match self {
            Returned::Text(text) | Returned::Json { json: text, .. } => text,
        }
    }

    fn texts(&self) -> impl Iterator<Item = &str> {
        let (elsewhere, place) = match self {
            Returned::Text(_) => (None, None),
            Returned::Json {
                elsewhere,
                unanswered_at,
                ..
            } => (elsewhere.as_deref(), unanswered_at.as_ref()),
        };
        let place = place.into_iter().flat_map(|place| {
            [Some(place.id.as_str()), place.thread.as_deref()]
                .into_iter()
                .flatten()
        });
        [self.said()].into_iter().chain(elsewhere).chain(place)
    }
}

fn returned(returns: Option<Returns>) -> Result<Option<Returned>, String> {
    let Some(Returns {
        text,
        json,
        elsewhere,
        unanswered_at,
    }) = returns
    else {
        return Ok(None);
    };
    let adds = elsewhere.is_some() || unanswered_at.is_some();
    match (text, json) {
        (Some(text), None) if !adds => Ok(Some(Returned::Text(text))),
        (None, Some(json)) => Ok(Some(Returned::Json {
            json,
            elsewhere,
            unanswered_at,
        })),
        (Some(_), None) => {
            Err("[returns] elsewhere and unanswered_at go with json, which they add to".to_owned())
        }
        _ => Err("[returns] holds text or json, one of them".to_owned()),
    }
}

const CONVERSATION: &str = "conversation";

const TYPES: [&str; 6] = ["string", "integer", "number", "boolean", "object", "array"];

impl Field {
    fn fits(&self, value: &Value) -> bool {
        match self.kind.as_str() {
            "string" => value.is_string(),
            "integer" => value.is_i64() || value.is_u64(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "object" => value.is_object(),
            _ => value.is_array(),
        }
    }
}

#[derive(Clone)]
enum Sends {
    Query(Arc<Interface>),
    Op(Arc<Interface>),
    Service {
        method: http::Method,
        target: String,
        stream: bool,
    },
    Workspace {
        labels: Vec<String>,
        node: Option<String>,
        stream: bool,
    },
    Compute {
        labels: Vec<String>,
    },
}

struct Checked {
    sends: Sends,
    program: String,
    body: Option<Value>,
    keep: Option<String>,
    bind: Option<String>,
}

impl Checked {
    fn label(&self, n: usize) -> String {
        let sends = match &self.sends {
            Sends::Query(_) => "query",
            Sends::Op(_) => "op",
            Sends::Service { .. } => "service",
            Sends::Workspace { .. } => "workspace",
            Sends::Compute { .. } => "compute",
        };
        format!("step {n} ({sends} {})", self.program)
    }

    fn asked_by(&self, label: &str) -> Result<&Interface, Error> {
        match &self.sends {
            Sends::Query(interface) => Ok(interface),
            _ => Err(invalid(format!("{label}: a read sends queries alone"))),
        }
    }

    fn streams(&self) -> bool {
        matches!(
            self.sends,
            Sends::Service { stream: true, .. }
                | Sends::Workspace { stream: true, .. }
                | Sends::Compute { .. }
        )
    }
}

impl Sends {
    fn kind(&self) -> ToolKind {
        match self {
            Sends::Query(_)
            | Sends::Service {
                method: http::Method::Get,
                ..
            } => ToolKind::Looks,
            Sends::Op(_) | Sends::Service { .. } => ToolKind::Writes,
            Sends::Workspace { .. } | Sends::Compute { .. } => ToolKind::Runs,
        }
    }
}

pub(crate) struct FileTool {
    pub name: String,
    pub shown: Shown,
    pub description: String,
    input: BTreeMap<String, Field>,
    steps: Vec<Checked>,
    flow: flow::Block,
    returns: Option<Returned>,
}

impl FileTool {
    pub(crate) fn schema(&self) -> Value {
        let properties: Map<String, Value> = self
            .input
            .iter()
            .map(|(name, field)| {
                let mut property = field.schema.clone();
                property.insert("type".into(), json!(field.kind));
                property.insert("description".into(), json!(field.description));
                (name.clone(), Value::Object(property))
            })
            .collect();
        let required: Vec<&str> = self
            .input
            .iter()
            .filter(|(_, field)| !field.optional)
            .map(|(name, _)| name.as_str())
            .collect();
        object(Value::Object(properties), &required)
    }

    // the call's input against `[input]`, every field it gets wrong named at once
    pub(crate) fn check(&self, input: &Value) -> Result<(), String> {
        let name = &self.name;
        let Some(fields) = input.as_object() else {
            return Err(format!("{name} input: expected an object of its fields"));
        };
        let unknown = fields
            .keys()
            .filter(|field| !self.input.contains_key(*field))
            .map(|field| {
                let fields: Vec<&str> = self.input.keys().map(String::as_str).collect();
                let fields = fields.join(", ");
                format!("there is no field {field}; the fields are {fields}")
            });
        let wrong = self
            .input
            .iter()
            .filter_map(|(field, wanted)| match fields.get(field) {
                None | Some(Value::Null) if wanted.optional => None,
                None => Some(format!("field {field} is missing")),
                Some(value) if !wanted.fits(value) => {
                    Some(format!("field {field} is no {}", wanted.kind))
                }
                Some(_) => None,
            });
        let problems: Vec<String> = unknown.chain(wrong).collect();
        match problems.is_empty() {
            true => Ok(()),
            false => Err(format!("{name} input: {}", problems.join("; "))),
        }
    }
}

// what a reference is: a run of text, or a name and the keys and indexes below it
#[derive(Debug, PartialEq)]
enum Piece<'t> {
    Text(String),
    Ref(Vec<&'t str>),
}

fn ident(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn pieces(text: &str) -> Result<Vec<Piece<'_>>, String> {
    let mut pieces = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        plain.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            plain.push('$');
            rest = after;
            continue;
        }
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
            .unwrap_or(rest.len());
        let path = rest[..end].trim_end_matches('.');
        let segments: Vec<&str> = path.split('.').collect();
        let named = ident(segments[0]) && segments.iter().all(|segment| !segment.is_empty());
        if !named {
            return Err(format!(
                "`{text}`: a $ starts no name here; write $$ for a dollar sign"
            ));
        }
        if !plain.is_empty() {
            pieces.push(Piece::Text(std::mem::take(&mut plain)));
        }
        pieces.push(Piece::Ref(segments));
        rest = &rest[path.len()..];
    }
    plain.push_str(rest);
    if !plain.is_empty() {
        pieces.push(Piece::Text(plain));
    }
    Ok(pieces)
}

// every reference in `value`'s strings names an input or an earlier step
fn references(value: &Value, known: &BTreeSet<String>) -> Result<(), String> {
    match value {
        Value::String(text) => {
            for piece in pieces(text)? {
                if let Piece::Ref(path) = piece
                    && !known.contains(path[0])
                {
                    return Err(format!(
                        "${} names no input and no earlier step's `as`",
                        path.join(".")
                    ));
                }
            }
            Ok(())
        }
        Value::Array(items) => items.iter().try_for_each(|item| references(item, known)),
        Value::Object(fields) => fields
            .values()
            .try_for_each(|field| references(field, known)),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

// a string with a `$` in it is filled in only when the tool runs: the schema takes it for any type
fn hole(value: &Value) -> bool {
    value.as_str().is_some_and(|text| text.contains('$'))
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn lookup<'b>(path: &[&str], bound: &'b Map<String, Value>) -> Result<&'b Value, String> {
    let mut value = bound
        .get(path[0])
        .ok_or_else(|| format!("${} is not set", path[0]))?;
    for (depth, segment) in path.iter().enumerate().skip(1) {
        let below = match value {
            Value::Object(fields) => fields.get(*segment),
            Value::Array(items) => segment.parse::<usize>().ok().and_then(|at| items.get(at)),
            _ => None,
        };
        value = below.ok_or_else(|| {
            format!(
                "${} has no {segment}: it is {}",
                path[..depth].join("."),
                kind(value)
            )
        })?;
    }
    Ok(value)
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

// a string of the file filled in: a reference alone is its value, kept as the type it is, and
// references inside other text are written into it
fn said(text: &str, bound: &Map<String, Value>) -> Result<Value, String> {
    let pieces = pieces(text)?;
    if let [Piece::Ref(path)] = pieces.as_slice() {
        return lookup(path, bound).cloned();
    }
    Ok(Value::String(written(&pieces, bound)?))
}

fn written(pieces: &[Piece], bound: &Map<String, Value>) -> Result<String, String> {
    let mut text = String::new();
    for piece in pieces {
        match piece {
            Piece::Text(plain) => text.push_str(plain),
            Piece::Ref(path) => text.push_str(&text_of(lookup(path, bound)?)),
        }
    }
    Ok(text)
}

fn encoded(text: &str, kept: &[u8]) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) || kept.contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn targeted(pieces: &[Piece], bound: &Map<String, Value>) -> Result<String, String> {
    let mut target = String::new();
    let mut query = false;
    for piece in pieces {
        match piece {
            Piece::Text(plain) => {
                target.push_str(plain);
                query |= plain.contains('?');
            }
            Piece::Ref(path) => {
                let kept: &[u8] = if query { b"" } else { b"/" };
                target.push_str(&encoded(&text_of(lookup(path, bound)?), kept));
            }
        }
    }
    Ok(target)
}

// the labels a step wants, each filled in as a body's string is, and still a string
fn wanted(labels: &[String], bound: &Map<String, Value>) -> Result<Vec<String>, String> {
    labels
        .iter()
        .map(|label| match said(label, bound)? {
            Value::String(text) => Ok(text),
            other => Err(format!("label `{label}` is {}, not a string", kind(&other))),
        })
        .collect()
}

fn named_node(node: &str, bound: &Map<String, Value>) -> Result<Vec<u8>, String> {
    let said = said(node, bound)?;
    let key = said.as_str().and_then(design::unhex);
    key.filter(|key| key.len() == 32)
        .ok_or_else(|| format!("node `{node}` is no node's key, 64 hex digits"))
}

fn dropped(value: &Value, absent: &BTreeSet<String>) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    matches!(
        pieces(text).as_deref(),
        Ok([Piece::Ref(path)]) if path.len() == 1 && absent.contains(path[0])
    )
}

fn filled(
    value: &Value,
    bound: &Map<String, Value>,
    absent: &BTreeSet<String>,
) -> Result<Value, String> {
    match value {
        Value::String(text) => said(text, bound),
        Value::Array(items) => items
            .iter()
            .map(|item| filled(item, bound, absent))
            .collect::<Result<_, _>>()
            .map(Value::Array),
        Value::Object(fields) => fields
            .iter()
            .filter(|(_, field)| !dropped(field, absent))
            .map(|(key, field)| Ok((key.clone(), filled(field, bound, absent)?)))
            .collect::<Result<Map<_, _>, String>>()
            .map(Value::Object),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(value.clone()),
    }
}

// what one load asks once: each program's interface, and what an agent is doing with each tool of a
// computer, which nobody says where no program has any
#[derive(Default)]
struct Schemas {
    interfaces: BTreeMap<String, Result<Arc<Interface>, String>>,
    doing: Option<BTreeMap<String, String>>,
}

impl Schemas {
    fn of(&mut self, ctx: &dyn Keeps, program: &str) -> Result<Arc<Interface>, String> {
        self.interfaces
            .entry(program.to_owned())
            .or_insert_with(|| {
                let interface = schema_of(ctx, program).map(Arc::new);
                interface.map_err(|error| refusal(&error))
            })
            .clone()
    }

    fn doing(&mut self, ctx: &QueryCtx, tool: &str) -> String {
        let doing = self.doing.get_or_insert_with(|| {
            let tools = workspace_trait::tools(ctx).unwrap_or_default().into_iter();
            tools.map(|tool| (tool.name, tool.doing)).collect()
        });
        let words = doing.get(tool).cloned();
        words.unwrap_or_else(|| "using the computer".to_owned())
    }
}

// a tool file's name is its file's, fits the model API's rule for tool names
// (^[a-zA-Z0-9_-]{1,64}$, Anthropic's tool-use docs), and is none of harness's own
fn named(stem: &str, name: &str) -> Result<(), String> {
    if name != stem {
        return Err(format!(
            "its name is {name}, and a tool file is named as its file is: {stem}"
        ));
    }
    let fits = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-');
    if !fits {
        return Err("a tool's name is 1 to 64 letters, digits, _ and -".to_owned());
    }
    if super::find(name).is_some() {
        return Err(format!(
            "{name} is harness's own tool, which a file does not take the place of"
        ));
    }
    Ok(())
}

fn parsed(text: &str) -> Result<Written, String> {
    toml::from_str(text).map_err(|error| {
        let line = error
            .span()
            .map(|span| text[..span.start.min(text.len())].lines().count().max(1));
        match line {
            Some(line) => format!("line {line}: {}", error.message()),
            None => error.message().to_owned(),
        }
    })
}

fn checked(
    ctx: &dyn Keeps,
    stem: &str,
    path: &str,
    at: Option<Snapshot>,
    schemas: &mut Schemas,
) -> Result<FileTool, String> {
    let (_, bytes) = read(ctx.query_ctx(), path, at).map_err(|error| refusal(&error))?;
    let text = String::from_utf8(bytes).map_err(|_| "the file is no UTF-8 text".to_owned())?;
    made(ctx, stem, &text, schemas)
}

fn made(
    ctx: &dyn Keeps,
    stem: &str,
    text: &str,
    schemas: &mut Schemas,
) -> Result<FileTool, String> {
    let written = parsed(text)?;
    named(stem, &written.name)?;
    for (field, wanted) in &written.input {
        if !ident(field) {
            return Err(format!(
                "input {field}: an input's name is a letter or _, then letters, digits and _"
            ));
        }
        if field == CONVERSATION {
            return Err(format!(
                "input {field}: ${CONVERSATION} is the conversation that calls the tool"
            ));
        }
        if !TYPES.contains(&wanted.kind.as_str()) {
            return Err(format!(
                "input {field}: type {} is none of {}",
                wanted.kind,
                TYPES.join(", ")
            ));
        }
    }
    if written.script.is_some() {
        return Err("a tool file holds steps only: there is no script body".to_owned());
    }
    if written.step.is_empty() {
        return Err("it has no [[step]]".to_owned());
    }
    let mut known: BTreeSet<String> = written.input.keys().cloned().collect();
    known.insert(CONVERSATION.to_owned());
    let mut steps = Vec::new();
    let flow = flow::checked(ctx, written.step, &mut known, schemas, &mut steps, true)?;
    let returns = returned(written.returns)?;
    if let Some(returns) = &returns {
        if steps.iter().any(Checked::streams) {
            return Err(
                "its last step streams, and a stream's end is the call's result: there is no [returns]"
                    .to_owned(),
            );
        }
        for text in returns.texts() {
            references(&json!(text), &known).map_err(|why| format!("returns: {why}"))?;
        }
    }
    let only_says_it_started =
        written.answer == super::Answer::Result && steps.iter().any(Checked::streams);
    let shown = Shown {
        doing: (written.doing)
            .unwrap_or_else(|| undescribed(ctx.query_ctx(), &written.name, &steps, schemas)),
        icon: written.icon,
        kind: match written.kind {
            Some(Said::Looks) => Some(ToolKind::Looks),
            None => steps.iter().map(|step| step.sends.kind()).max(),
        },
        answer: match only_says_it_started {
            true => super::Answer::Started,
            false => written.answer,
        },
    };
    Ok(FileTool {
        name: written.name,
        shown,
        description: written.description,
        input: written.input,
        steps,
        flow,
        returns,
    })
}

fn undescribed(ctx: &QueryCtx, name: &str, steps: &[Checked], schemas: &mut Schemas) -> String {
    let on_a_computer = |step: &Checked| match step.sends {
        Sends::Workspace { .. } => Some(schemas.doing(ctx, &step.program)),
        Sends::Compute { .. } => Some("running a build".to_owned()),
        Sends::Query(_) | Sends::Op(_) | Sends::Service { .. } => None,
    };
    let words = steps.iter().find_map(on_a_computer);
    words.unwrap_or_else(|| format!("using {}", super::spelled(name)))
}

fn service_sends(
    n: usize,
    last: bool,
    service: &str,
    method: Option<String>,
    target: Option<String>,
    stream: Option<bool>,
) -> Result<Sends, String> {
    if !crate::providers::lowercase_name(service) || service == egress_trait::WEB {
        return Err(format!(
            "step {n}: {service} is no egress service's name: a registered service, lowercase letters, digits, -, _ and ., and not http"
        ));
    }
    let method = match method.as_deref().unwrap_or("POST") {
        "GET" => http::Method::Get,
        "POST" => http::Method::Post,
        "PUT" => http::Method::Put,
        "PATCH" => http::Method::Patch,
        "DELETE" => http::Method::Delete,
        other => {
            return Err(format!(
                "step {n}: method {other} is none of GET, POST, PUT, PATCH and DELETE"
            ));
        }
    };
    let Some(target) = target.filter(|target| target.starts_with('/')) else {
        return Err(format!(
            "step {n}: a service step names its target, a path on the service like /v1/run"
        ));
    };
    let stream = stream.unwrap_or(false);
    if stream && !last {
        return Err(format!(
            "step {n}: only the last step streams, since a stream's end is the call's result"
        ));
    }
    Ok(Sends::Service {
        method,
        target,
        stream,
    })
}

fn workspace_sends(
    n: usize,
    last: bool,
    wanted: WantedMachine,
    tool: Option<String>,
    stream: Option<bool>,
) -> Result<(Sends, String), String> {
    let WantedMachine { labels, node } = wanted;
    let Some(tool) = tool else {
        return Err(format!(
            "step {n}: a workspace step names its tool, as tool = \"bash\""
        ));
    };
    let stream = stream.unwrap_or(false);
    if stream && !last {
        return Err(format!(
            "step {n}: only the last step streams, since a stream's end is the call's result"
        ));
    }
    let sends = Sends::Workspace {
        labels,
        node,
        stream,
    };
    Ok((sends, tool))
}

fn compute_sends(
    n: usize,
    last: bool,
    wanted: Wanted,
    stream: Option<bool>,
    bodied: bool,
) -> Result<(Sends, String), String> {
    if stream == Some(false) || !last {
        return Err(format!(
            "step {n}: a compute step streams its run, so it is the last step"
        ));
    }
    if !bodied {
        return Err(format!(
            "step {n}: a compute step's body is the run: its command, inputs and keep"
        ));
    }
    let labels = wanted.labels;
    Ok((Sends::Compute { labels }, runner_trait::NAME.to_owned()))
}

fn step_checked(
    ctx: &dyn Keeps,
    n: usize,
    last: bool,
    step: Step,
    known: &mut BTreeSet<String>,
    schemas: &mut Schemas,
) -> Result<Checked, String> {
    let served = step.method.is_some() || step.target.is_some() || step.stream.is_some();
    let program_step = step.query.is_some() || step.op.is_some();
    if program_step && served {
        return Err(format!(
            "step {n}: method, target and stream belong to a service step"
        ));
    }
    let addressed = step.method.is_some() || step.target.is_some();
    if step.workspace.is_some() && addressed {
        return Err(format!(
            "step {n}: a workspace step names its tool, not a method or target"
        ));
    }
    if step.compute.is_some() && addressed {
        return Err(format!(
            "step {n}: a compute step names what it wants of an offer, not a method or target"
        ));
    }
    if step.tool.is_some() && step.workspace.is_none() {
        return Err(format!("step {n}: tool belongs to a workspace step"));
    }
    if program_step && step.body.is_none() {
        return Err(format!("step {n}: a query or op step has a body"));
    }
    let interface = |program: &str, schemas: &mut Schemas| {
        schemas
            .of(ctx, program)
            .map_err(|why| format!("step {n}: {why}"))
    };
    let named = (
        step.query,
        step.op,
        step.service,
        step.workspace,
        step.compute,
    );
    let (sends, program) = match named {
        (Some(program), None, None, None, None) => {
            (Sends::Query(interface(&program, schemas)?), program)
        }
        (None, Some(program), None, None, None) => {
            (Sends::Op(interface(&program, schemas)?), program)
        }
        (None, None, Some(service), None, None) => {
            let sends = service_sends(n, last, &service, step.method, step.target, step.stream)?;
            (sends, service)
        }
        (None, None, None, Some(wanted), None) => {
            workspace_sends(n, last, wanted, step.tool, step.stream)?
        }
        (None, None, None, None, Some(wanted)) => {
            compute_sends(n, last, wanted, step.stream, step.body.is_some())?
        }
        _ => {
            return Err(format!(
                "step {n}: a step names one program, service, workspace or run, as query = \"<program>\", op = \"<program>\", service = \"<egress service>\", workspace = {{ labels = [...], node = \"<key>\" }} or compute = {{ labels = [...] }}"
            ));
        }
    };
    let checked = Checked {
        sends,
        program,
        body: step.body,
        keep: step.keep,
        bind: step.bind,
    };
    let label = checked.label(n);
    if let Some(keep) = &checked.keep {
        if matches!(checked.sends, Sends::Query(_)) || checked.streams() {
            return Err(format!(
                "{label}: keep holds an HTTP answer, so it belongs to an op step or a service step answered whole"
            ));
        }
        references(&Value::String(keep.clone()), known).map_err(|why| format!("{label}: {why}"))?;
    }
    if let Some(body) = &checked.body {
        references(body, known).map_err(|why| format!("{label}: {why}"))?;
    }
    if let Sends::Service { target, .. } = &checked.sends {
        references(&Value::String(target.clone()), known)
            .map_err(|why| format!("{label}: {why}"))?;
    }
    if let Sends::Workspace { labels, .. } | Sends::Compute { labels } = &checked.sends {
        references(&json!(labels), known).map_err(|why| format!("{label}: labels: {why}"))?;
    }
    if let Sends::Workspace {
        node: Some(node), ..
    } = &checked.sends
    {
        references(&json!(node), known).map_err(|why| format!("{label}: node: {why}"))?;
    }
    let fits = match (&checked.sends, &checked.body) {
        (Sends::Query(interface), Some(body)) => interface
            .query_fits(body, hole)
            .map_err(|fault| fault.to_string()),
        (Sends::Op(interface), Some(body)) => interface
            .op_fits(body, hole)
            .map_err(|fault| fault.to_string()),
        _ => Ok(()),
    };
    fits.map_err(|fault| format!("{label}: {fault}"))?;
    if let Some(bind) = &checked.bind {
        if checked.streams() {
            return Err(format!(
                "{label}: a streamed step's end is the call's result, so it has no `as`"
            ));
        }
        if !ident(bind) {
            return Err(format!(
                "{label}: `as` is a letter or _, then letters, digits and _"
            ));
        }
        if !known.insert(bind.clone()) {
            return Err(format!(
                "{label}: as = \"{bind}\" is already an input's or an earlier step's name"
            ));
        }
    }
    Ok(checked)
}

fn stem(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    name.strip_suffix(".toml").filter(|stem| !stem.is_empty())
}

// the `*.toml` files directly in `folder` at the snapshot `at`
fn listed(ctx: &QueryCtx, folder: &str, at: Snapshot) -> Result<Vec<(String, String)>, Error> {
    let entries = files_trait::listed(ctx, Which::In(folder.to_owned()), Some(at))?;
    let files = entries.into_iter().filter_map(|entry| {
        let is_file = matches!(entry.node, Node::File { .. });
        let stem = stem(&entry.path).filter(|_| is_file)?.to_owned();
        Some((stem, entry.path))
    });
    Ok(files.collect())
}

pub(crate) struct Offered {
    pub name: String,
    pub description: String,
    pub source: ToolSource,
    pub schema: Value,
    pub kind: Option<ToolKind>,
}

#[derive(Default)]
pub(crate) struct Loaded {
    pub tools: Vec<Offered>,
    pub shadowed: Vec<String>,
    pub problems: Vec<String>,
}

impl Loaded {
    fn offer(&mut self, name: String, read: ToolRead, source: ToolSource) {
        let told = match read {
            ToolRead::Offered {
                description,
                schema,
                shown,
            } => Ok((description, schema, shown.kind)),
            ToolRead::LeftOut { why } => Err(why),
        };
        let told = told.and_then(|(description, schema, kind)| {
            let schema = serde_json::from_str(&schema).map_err(|error| error.to_string())?;
            Ok((description, schema, kind))
        });
        match told {
            Ok((description, schema, kind)) => self.tools.push(Offered {
                name,
                description,
                source,
                schema,
                kind,
            }),
            Err(why) => self.problems.push(format!("tool {name}: {why}")),
        }
    }
}

impl Loaded {
    // what an agent whose settings name its tools has of these, and why it lacks any other named
    pub(crate) fn only(mut self, names: &[String]) -> Loaded {
        self.tools.retain(|tool| names.contains(&tool.name));
        let is_there = |name: &str| {
            let is_native = super::find(name).is_some() || crate::talks::is_its_own(name);
            is_native || self.tools.iter().any(|tool| tool.name == name)
        };
        let (of_a_tool, of_a_program): (Vec<String>, Vec<String>) =
            (self.problems.into_iter()).partition(|problem| problem.starts_with("tool "));
        let mut problems = Vec::new();
        let mut unknown = Vec::new();
        for name in names.iter().filter(|name| !is_there(name)) {
            let its_own = format!("tool {name}: ");
            match of_a_tool.iter().find(|why| why.starts_with(&its_own)) {
                Some(why) => problems.push(why.clone()),
                None => unknown.push(format!("{its_own}nothing here has that name")),
            }
        }
        let may_say_why = !unknown.is_empty();
        problems.extend(unknown);
        problems.extend(of_a_program.into_iter().filter(|_| may_say_why));
        self.problems = problems;
        self
    }
}

// the files tools of these names may be written in for the agent, each where `resolve` looks for it
pub(crate) fn paths<'a>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    names: impl Iterator<Item = &'a str>,
) -> Result<Vec<String>, Error> {
    let names: BTreeSet<&str> = names.filter(|name| named(name, name).is_ok()).collect();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let folders = folders(ctx, agent)?;
    let written = folders
        .iter()
        .flat_map(|folder| names.iter().map(move |name| written_at(folder, name)));
    Ok(written.collect())
}

// makes the rows of a table that `kept` holds the rows `now` does, writing only what differs
fn settle<V: PartialEq + store::Row<Value = V>>(
    ctx: &ExecCtx,
    table: store::Map<(String, String), V>,
    kept: Vec<((String, String), V)>,
    now: Vec<((String, String), &V)>,
) {
    let mut kept: BTreeMap<(String, String), V> = kept.into_iter().collect();
    for (key, value) in now {
        if kept.remove(&key).as_ref() != Some(value) {
            table.put(ctx, &key, value);
        }
    }
    for key in kept.keys() {
        table.remove(ctx, key);
    }
}

fn written_at(folder: &str, name: &str) -> String {
    format!("{folder}/{name}.toml")
}

// an agent's folders, or the shared one alone where its own is not known
pub(crate) fn looked_in(folders: &Result<Vec<String>, String>) -> Vec<String> {
    match folders {
        Ok(folders) => folders.clone(),
        Err(_) => vec![SHARED.to_owned()],
    }
}

// the tool files a list of tools is read from anew; `loaded` tells what does not list
pub(crate) fn unlisted(
    ctx: &QueryCtx,
    folders: &Result<Vec<String>, String>,
    roster: &[(String, BlobId)],
) -> Vec<String> {
    let files = looked_in(folders)
        .into_iter()
        .map(|within| folder::unlisted(ctx, &within, roster).unwrap_or_default());
    files.flatten().collect()
}

pub(crate) fn load(ctx: &dyn Keeps, agent: AccountNumber, roster: &[(String, BlobId)]) -> Loaded {
    let folders = folders(ctx.query_ctx(), agent).map_err(|error| refusal(&error));
    loaded(ctx, &folders, roster)
}

pub(crate) fn loaded(
    ctx: &dyn Keeps,
    folders: &Result<Vec<String>, String>,
    roster: &[(String, BlobId)],
) -> Loaded {
    let mut loaded = Loaded::default();
    let mut seen = BTreeSet::new();
    loaded.problems.extend(folders.as_ref().err().cloned());
    for within in looked_in(folders) {
        let (snapshot, files) = match folder::read(ctx, &within, roster) {
            Ok(Some(found)) => found,
            Ok(None) => continue,
            Err(error) => {
                let problem = format!("{within}: {}", refusal(&error));
                loaded.problems.push(problem);
                continue;
            }
        };
        for file in files {
            if !seen.insert(file.stem.clone()) {
                loaded.shadowed.push(file.path);
                continue;
            }
            let source = ToolSource::File {
                path: file.path,
                snapshot,
            };
            loaded.offer(file.stem, file.read, source);
        }
    }
    let brings = match brought::read(ctx, roster) {
        Ok(brings) => brings,
        Err(error) => {
            loaded.problems.push(refusal(&error));
            brought::Read::default()
        }
    };
    loaded.problems.extend(brings.problems);
    for (tool, kept) in brings.tools {
        if !seen.insert(tool.name.clone()) {
            let shadowed = format!("{} of {}", tool.name, tool.program);
            loaded.shadowed.push(shadowed);
            continue;
        }
        let source = ToolSource::Program {
            program: tool.program,
            code: tool.code,
        };
        loaded.offer(tool.name, kept.read, source);
    }
    loaded.tools.sort_by(|a, b| a.name.cmp(&b.name));
    loaded
}

// the system prompt's line on the tool files left out of the tool list, and why
pub(crate) fn left_out(problems: &[String]) -> Option<String> {
    (!problems.is_empty()).then(|| format!("- File tools left out: {}", problems.join("; ")))
}

pub(crate) fn resolve(
    ctx: &dyn Keeps,
    agent: AccountNumber,
    name: &str,
) -> Result<Option<FileTool>, String> {
    if named(name, name).is_err() {
        return Ok(None);
    }
    let mut schemas = Schemas::default();
    let folders = folders(ctx.query_ctx(), agent).map_err(|error| refusal(&error))?;
    for folder in folders {
        let path = written_at(&folder, name);
        let found = files_trait::file_at(ctx.query_ctx(), &path, None);
        if let Some(found) = found.map_err(|error| refusal(&error))? {
            return checked(ctx, name, &path, Some(found.snapshot), &mut schemas)
                .map(Some)
                .map_err(|problem| format!("tool {name}: {problem}"));
        }
    }
    let roster = schema::roster(ctx.query_ctx()).map_err(|error| refusal(&error))?;
    let text = brought::text(ctx, &roster, name).map_err(|error| refusal(&error))?;
    let Some(text) = text else {
        return Ok(None);
    };
    made(ctx, name, &text, &mut schemas)
        .map(Some)
        .map_err(|problem| format!("tool {name}: {problem}"))
}

struct Walk {
    tool: FileTool,
    cursor: flow::Cursor,
    bound: Map<String, Value>,
    absent: BTreeSet<String>,
    thread: u64,
    call: String,
    agent: AccountNumber,
}

// the tool's steps from the first, as the agent: a query answers in place, but outside the block
// where it asks what files hold; an op is a write whose output the next steps read
pub(crate) fn run(ctx: &ExecCtx, seat: &Seat, tool: FileTool, input: Value) -> Result<Run, Error> {
    walk(ctx, started(seat, tool, input)?)
}

impl FileTool {
    // a tool of one step answers as that step does; of more, the step is named
    fn refused_at(&self, label: &str, error: Error) -> Error {
        match self.steps.len() {
            1 => error,
            _ => labelled(label, error),
        }
    }

    /// The op a tool of one unconditional write sends with these arguments.
    pub(crate) fn written(&self, input: &Value) -> Option<(&str, Value)> {
        let [flow::Node::Send(n)] = self.flow.as_ref() else {
            return None;
        };
        let step = &self.steps[*n];
        if !matches!(step.sends, Sends::Op(_)) {
            return None;
        }
        let body = filled(step.body.as_ref()?, input.as_object()?, &BTreeSet::new()).ok()?;
        Some((&step.program, body))
    }

    pub(crate) fn reads(&self) -> bool {
        self.steps
            .iter()
            .all(|step| matches!(step.sends, Sends::Query(_)))
    }
}

// a tool whose every step is a query reads as a read tool does, off the block path
pub(crate) fn answer(
    ctx: &QueryCtx,
    seat: &Seat,
    tool: FileTool,
    input: Value,
) -> Result<Value, Error> {
    let mut walk = started(seat, tool, input)?;
    while let Some(index) = walk
        .cursor
        .next(&mut walk.bound, &walk.absent)
        .map_err(invalid)?
    {
        let label = walk.tool.steps[index].label(index + 1);
        let body = walk.tool.steps[index]
            .body
            .as_ref()
            .map(|body| filled(body, &walk.bound, &walk.absent))
            .transpose()
            .map_err(|why| invalid(format!("{label}: {why}")))?;
        let interface = walk.tool.steps[index].asked_by(&label)?;
        let payload = asked(interface, &label, body)?;
        answered_here(ctx, &mut walk, index, &label, payload)?;
    }
    Ok(finished(ctx, &walk))
}

fn asked(interface: &Interface, label: &str, body: Option<Value>) -> Result<Vec<u8>, Error> {
    interface
        .encode_query(&body.unwrap_or_default())
        .map_err(|fault| invalid(format!("{label}: {fault}")))
}

fn answered_here(
    ctx: &QueryCtx,
    walk: &mut Walk,
    index: usize,
    label: &str,
    payload: Vec<u8>,
) -> Result<(), Error> {
    let step = &walk.tool.steps[index];
    let interface = step.asked_by(label)?;
    let answer = crate::reading::raw_for(ctx, walk.agent, step.program.clone(), interface, payload);
    queried(walk, index, label, answer)
}

// whether a query step asks files for what files hold, which no block reads
fn asks_contents(ctx: &QueryCtx, program: &str, payload: &[u8]) -> Result<bool, Error> {
    let Some(files) = files_trait::seated(ctx) else {
        return Ok(false);
    };
    Ok(ctx.same_program(program, &files)? && files_trait::reads_contents(ctx, payload)?)
}

fn answered_outside(
    ctx: &ExecCtx,
    mut walk: Walk,
    index: usize,
    label: String,
    payload: Vec<u8>,
) -> Result<Run, Error> {
    let step = &walk.tool.steps[index];
    let (target, interface) = (step.program.clone(), step.asked_by(&label)?);
    let query = crate::readers::read(ctx, walk.agent, &target, |_| {
        Ok(crate::reading::asked_as(walk.agent, interface, payload))
    })
    .map_err(|error| walk.tool.refused_at(&label, error))?;
    let then = move |ctx: &ExecCtx, answers: Vec<Result<Vec<u8>, Error>>| {
        for answer in answers {
            queried(&mut walk, index, &label, answer)?;
        }
        self::walk(ctx, walk)
    };
    Ok(Run::Outside {
        asks: vec![(target, query)],
        then: Box::new(then),
    })
}

fn queried(
    walk: &mut Walk,
    index: usize,
    label: &str,
    answer: Result<Vec<u8>, Error>,
) -> Result<(), Error> {
    let step = &walk.tool.steps[index];
    let interface = step.asked_by(label)?;
    let answer = answer.map_err(|error| walk.tool.refused_at(label, error))?;
    let reply = interface.decode_reply(&answer).map_err(|fault| {
        let why = format!("{label}: the reply does not read: {fault}");
        Error::new(code::CORRUPT, why)
    })?;
    let name = step.bind.clone();
    bind(&mut walk.bound, name, reply);
    Ok(())
}

fn started(seat: &Seat, tool: FileTool, input: Value) -> Result<Walk, Error> {
    let Value::Object(mut bound) = input else {
        return Err(invalid(format!(
            "{} input: expected an object of its fields",
            tool.name
        )));
    };
    bound.retain(|name, value| {
        let optional = tool.input.get(name).is_some_and(|field| field.optional);
        !(optional && value.is_null())
    });
    let absent = tool
        .input
        .iter()
        .filter(|(name, field)| field.optional && !bound.contains_key(name.as_str()))
        .map(|(name, _)| name.clone())
        .collect();
    bound.insert(CONVERSATION.to_owned(), json!(seat.thread));
    Ok(Walk {
        cursor: flow::Cursor::new(tool.flow.clone()),
        tool,
        bound,
        absent,
        thread: seat.thread,
        call: seat.call.to_owned(),
        agent: seat.agent,
    })
}

fn labelled(label: &str, error: Error) -> Error {
    Error::new(error.code, format!("{label}: {}", error.message))
}

fn headed(method: http::Method, target: String, body: bool) -> http::Head {
    let headers = match body {
        true => vec![("content-type".to_owned(), "application/json".to_owned())],
        false => Vec::new(),
    };
    http::Head {
        method,
        target,
        headers,
    }
}

fn walk(ctx: &ExecCtx, mut walk: Walk) -> Result<Run, Error> {
    while let Some(index) = walk
        .cursor
        .next(&mut walk.bound, &walk.absent)
        .map_err(invalid)?
    {
        let step = &walk.tool.steps[index];
        let label = step.label(index + 1);
        let body = match &step.body {
            Some(body) => Some(
                filled(body, &walk.bound, &walk.absent)
                    .map_err(|why| invalid(format!("{label}: {why}")))?,
            ),
            None => None,
        };
        let keep = match &step.keep {
            Some(keep) => Some(
                kept_at(keep, &walk.bound, &walk.absent)
                    .map_err(|why| invalid(format!("{label}: {why}")))?,
            ),
            None => None,
        };
        match &step.sends {
            Sends::Query(interface) => {
                let payload = asked(interface, &label, body)?;
                if asks_contents(ctx, &step.program, &payload)? {
                    return answered_outside(ctx, walk, index, label, payload);
                }
                answered_here(ctx, &mut walk, index, &label, payload)?;
            }
            Sends::Op(interface) => {
                let payload = interface
                    .encode_op(&body.unwrap_or_default())
                    .map_err(|fault| invalid(format!("{label}: {fault}")))?;
                let write = Write {
                    target: step.program.clone(),
                    payload: payload.clone(),
                    rollback: false,
                };
                let interface = interface.clone();
                let step = (walk.tool.steps.len() > 1).then(|| label.clone());
                let then = move |ctx: &ExecCtx, output: &[u8]| {
                    if let Some(path) = keep {
                        let response = answered(output).map_err(|error| labelled(&label, error))?;
                        let body = Body::whole(ctx, &walk, response)?;
                        return kept(ctx, walk, index, label, path, body);
                    }
                    let step = &walk.tool.steps[index];
                    let answer = interface.returned(&step.program, &payload, output);
                    let value = answer.get("returned").cloned().unwrap_or(Value::Null);
                    bind(&mut walk.bound, step.bind.clone(), value);
                    self::walk(ctx, walk)
                };
                return Ok(Run::Step {
                    step,
                    writes: vec![write],
                    then: Box::new(then),
                });
            }
            Sends::Service {
                method,
                target,
                stream,
            } => {
                let target = pieces(target)
                    .and_then(|pieces| targeted(&pieces, &walk.bound))
                    .map_err(|why| invalid(format!("{label}: {why}")))?;
                let service = step.program.clone();
                let about = format!("{service} {target}");
                let head = headed(method.clone(), target, body.is_some());
                let parts = match &body {
                    Some(body) => {
                        let text = body.to_string().into_bytes();
                        let held = super::held_for(walk.thread, &walk.call);
                        vec![ctx.blob_put_on(HashKind::Sha256, PART, text, held)?]
                    }
                    None => Vec::new(),
                };
                let request = Requested {
                    service: service.clone(),
                    head,
                    body: parts,
                };
                if *stream {
                    let request = Streamed::Egress(request);
                    return Ok(Run::Streamed { request, about });
                }
                let writes = super::service::whole(ctx, request)?;
                let step = Some(label.clone());
                let then = move |ctx: &ExecCtx, output: &[u8]| {
                    if let Some(path) = keep {
                        let response = answered(output).map_err(|error| labelled(&label, error))?;
                        let body = Body::whole(ctx, &walk, response)?;
                        return kept(ctx, walk, index, label, path, body);
                    }
                    let answer = answered(output)
                        .and_then(|response| served(&service, response))
                        .map_err(|error| labelled(&label, error))?;
                    heard_back(ctx, walk, index, label, answer)
                };
                return Ok(Run::Step {
                    step,
                    writes,
                    then: Box::new(then),
                });
            }
            Sends::Workspace {
                labels,
                node,
                stream,
            } => {
                let labels = wanted(labels, &walk.bound)
                    .map_err(|why| invalid(format!("{label}: {why}")))?;
                let node = (node.as_ref())
                    .filter(|node| !dropped(&json!(node), &walk.absent))
                    .map(|node| named_node(node, &walk.bound))
                    .transpose()
                    .map_err(|why| invalid(format!("{label}: {why}")))?;
                let tool = step.program.clone();
                let input = body.unwrap_or_else(|| json!({})).to_string().into_bytes();
                let does = workspace_trait::does(ctx, tool.clone(), input.clone())
                    .map_err(|error| labelled(&label, error))?;
                let workspace_trait::Does { about, goes_on, .. } = does;
                let asked = ToolAsked {
                    tool,
                    input,
                    labels,
                    node,
                };
                let last = index + 1 == walk.tool.steps.len();
                if *stream | (goes_on & last) {
                    let request = Streamed::Tool(asked);
                    return Ok(Run::Streamed { request, about });
                }
                let call = workspace_trait::Op::Call(asked.delivered(Delivery::Whole));
                let writes = vec![Write {
                    target: filler::<workspace_trait::Op>(ctx)?,
                    payload: Sealed::of::<workspace_trait::Op>(&call).bytes(),
                    rollback: false,
                }];
                let step = Some(label.clone());
                let then = move |ctx: &ExecCtx, output: &[u8]| {
                    let response =
                        workspace_answered(output).map_err(|error| labelled(&label, error))?;
                    if let Some(path) = keep {
                        let body = match workspace_trait::is_picture(&response) {
                            true => Body::named(ctx, &walk, response),
                            false => Body::whole(ctx, &walk, response),
                        };
                        let body = body.map_err(|error| labelled(&label, error))?;
                        return kept(ctx, walk, index, label, path, body);
                    }
                    let answer = answered_by_a_machine(&about, response)
                        .map_err(|error| labelled(&label, error))?;
                    heard_back(ctx, walk, index, label, answer)
                };
                return Ok(Run::Step {
                    step,
                    writes,
                    then: Box::new(then),
                });
            }
            Sends::Compute { labels } => {
                let labels = wanted(labels, &walk.bound)
                    .map_err(|why| invalid(format!("{label}: {why}")))?;
                let mut body = body.unwrap_or_else(|| json!({}));
                let keep = (body["keep"].as_object_mut()).and_then(|keep| keep.remove("to"));
                let Some(Value::String(keep)) = keep else {
                    return Err(invalid(format!(
                        "{label}: a compute run keeps to a files folder its body names, keep = {{ to = \"...\" }}"
                    )));
                };
                let request = Streamed::Run {
                    job: body.to_string().into_bytes(),
                    labels,
                    keep,
                };
                return Ok(Run::Streamed {
                    request,
                    about: "compute run".to_owned(),
                });
            }
        }
    }
    Ok(Run::Done(finished(ctx, &walk)))
}

enum Served {
    Said(Value),
    Image(Vec<u8>, Format),
    Picture(workspace_trait::Picture),
}

fn answered(output: &[u8]) -> Result<http::Response, Error> {
    abi::decode(output).map_err(|fault| {
        let why = format!("the answer is no HTTP response: {}", fault.sentence);
        Error::new(code::UNEXPECTED_REPLY, why)
    })
}

fn workspace_answered(output: &[u8]) -> Result<http::Response, Error> {
    let workspace_trait::Answered { output, .. } = abi::decode(output).map_err(|fault| {
        let why = format!(
            "the answer is no node and its HTTP response: {}",
            fault.sentence
        );
        Error::new(code::UNEXPECTED_REPLY, why)
    })?;
    answered(&output)
}

fn media(response: &http::Response) -> String {
    crate::resume::header(response, "content-type")
        .map(|value| value.split(';').next().unwrap_or_default().trim())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn picture(response: &http::Response) -> Result<workspace_trait::Picture, Error> {
    serde_json::from_slice(&response.body).map_err(|fault| {
        let why = format!("the answer names no picture: {fault}");
        Error::new(code::UNEXPECTED_REPLY, why)
    })
}

// what a machine answered: a picture it put on the network and names, or, as any service answers, the
// body itself
fn answered_by_a_machine(about: &str, response: http::Response) -> Result<Served, Error> {
    if workspace_trait::is_picture(&response) {
        return picture(&response).map(Served::Picture);
    }
    served(about, response)
}

fn served(service: &str, response: http::Response) -> Result<Served, Error> {
    let media = media(&response);
    let json = serde_json::from_slice::<Value>(&response.body).ok();
    let status = response.status;
    if (200..300).contains(&status) {
        if !media.starts_with("image/") {
            let text = || json!(String::from_utf8_lossy(&response.body));
            return Ok(Served::Said(json.unwrap_or_else(text)));
        }
        return match pictures::format(&response.body) {
            Some(format) => Ok(Served::Image(response.body, format)),
            None => Err(invalid(format!(
                "{service} answered {media}, and its bytes are no png, jpeg, gif or webp image"
            ))),
        };
    }
    let why = match json {
        Some(body) => match body.get("error").and_then(Value::as_str) {
            Some(error) => format!(": {error}"),
            None => format!(": {body}"),
        },
        None if response.body.is_empty() => " with no body".to_owned(),
        None if media.is_empty() => " with a body of no media type, not JSON".to_owned(),
        None => format!(" with a {media} body, not JSON"),
    };
    Err(Error::new(
        super::service::refused_as(status),
        format!("{service} answered {status}{why}"),
    ))
}

fn heard_back(
    ctx: &ExecCtx,
    mut walk: Walk,
    index: usize,
    label: String,
    answer: Served,
) -> Result<Run, Error> {
    let name = walk.tool.steps[index].bind.clone();
    let held_for_the_call = super::held_for(walk.thread, &walk.call);
    let (content, format, side, plain) = match answer {
        Served::Said(value) => {
            bind(&mut walk.bound, name, value);
            return self::walk(ctx, walk);
        }
        Served::Picture(picture) => {
            let format = format_of(&picture.media)?;
            let side = picture.width.zip(picture.height);
            let content = chunks_of(ctx, &held_for_the_call, &picture)?;
            (content, format, side, picture.plain)
        }
        Served::Image(bytes, format) => {
            let side = pictures::dimensions(&bytes, format);
            let content = super::files::put_on(ctx, &held_for_the_call, &bytes)?;
            (content, format, side, pictures::plain_jpeg(&bytes))
        }
    };
    let home = home(ctx, walk.agent)?
        .ok_or_else(|| not_found(format!("account {} has no home folder", walk.agent)))?;
    let file = format!(
        "{}-{}-{}.{}",
        walk.thread,
        walk.call,
        index + 1,
        format.extension()
    );
    let Content { size, blobs } = content.clone();
    let seen = Seen {
        path: format!("{home}/seen/{file}"),
        file,
        format,
        size,
        side,
        plain,
        blobs,
    };
    let path = seen.path.clone();
    let program = walk.tool.steps[index].program.clone();
    let agent = walk.agent;
    let then = move |ctx: &ExecCtx, snapshot| shown(ctx, walk, name, seen, snapshot);
    stored(ctx, agent, label, &program, (path, content), then)
}

fn format_of(media: &str) -> Result<Format, Error> {
    let formats = [Format::Png, Format::Jpeg, Format::Gif, Format::Webp];
    let mut formats = formats.into_iter();
    formats
        .find(|format| format.media() == media)
        .ok_or_else(|| {
            let why = format!(
                "a computer named a picture of type {media}, which is no png, jpeg, gif or webp image"
            );
            Error::new(code::UNEXPECTED_REPLY, why)
        })
}

// a picture's blobs, held for the call once the machine that put them lets them go
fn chunks_of(
    ctx: &ExecCtx,
    held_for_the_call: &[u8],
    picture: &workspace_trait::Picture,
) -> Result<Content, Error> {
    let blobs: Option<Vec<BlobId>> = (picture.chunks.iter())
        .map(|chunk| super::image::chunk_id(chunk))
        .collect();
    let blobs = blobs.ok_or_else(|| {
        let why = "a computer named a chunk of its picture that is not 64 hex digits";
        Error::new(code::UNEXPECTED_REPLY, why)
    })?;
    super::files::hold_blobs(ctx, held_for_the_call, &blobs)?;
    let size = picture.size;
    Ok(Content { size, blobs })
}

struct Body {
    status: u16,
    headers: Vec<(String, String)>,
    content: Content,
}

impl Body {
    fn whole(ctx: &ExecCtx, walk: &Walk, response: http::Response) -> Result<Body, Error> {
        let held_for_the_call = super::held_for(walk.thread, &walk.call);
        Ok(Body {
            status: response.status,
            headers: response.headers,
            content: super::files::put_on(ctx, &held_for_the_call, &response.body)?,
        })
    }

    // the picture as a machine named it, under the type the picture itself has
    fn named(ctx: &ExecCtx, walk: &Walk, response: http::Response) -> Result<Body, Error> {
        let picture = picture(&response)?;
        let held_for_the_call = super::held_for(walk.thread, &walk.call);
        Ok(Body {
            status: response.status,
            headers: vec![("content-type".to_owned(), picture.media.clone())],
            content: chunks_of(ctx, &held_for_the_call, &picture)?,
        })
    }
}

fn kept_at(
    keep: &str,
    bound: &Map<String, Value>,
    absent: &BTreeSet<String>,
) -> Result<String, String> {
    match filled(&Value::String(keep.to_owned()), bound, absent)? {
        Value::String(path) if path.starts_with('/') => Ok(path),
        other => Err(format!("keep is an absolute files path, not {other}")),
    }
}

// an HTTP answer's body written whole at the step's keep path, whatever its status, and its
// status, headers, path and snapshot bound in place of the answer
fn kept(
    ctx: &ExecCtx,
    mut walk: Walk,
    index: usize,
    label: String,
    path: String,
    body: Body,
) -> Result<Run, Error> {
    let name = walk.tool.steps[index].bind.clone();
    let program = walk.tool.steps[index].program.clone();
    let mut said = json!({
        "path": path,
        "status": body.status,
        "headers": body.headers,
        "size": body.content.size,
    });
    let agent = walk.agent;
    let then = move |ctx: &ExecCtx, snapshot: BlobId| {
        said["snapshot"] = json!(super::blob(&snapshot));
        bind(&mut walk.bound, name, said);
        self::walk(ctx, walk)
    };
    stored(ctx, agent, label, &program, (path, body.content), then)
}

// a file at path as the agent, one that holds this already kept as it is
fn stored(
    ctx: &ExecCtx,
    agent: AccountNumber,
    label: String,
    program: &str,
    (path, content): (String, Content),
    then: impl FnOnce(&ExecCtx, BlobId) -> Result<Run, Error> + 'static,
) -> Result<Run, Error> {
    if let Some(at) = super::files::resolved(ctx, agent, None)? {
        let held = super::files::content_at(ctx, agent, &path, &at)?;
        if held.as_ref() == Some(&content) {
            return then(ctx, at);
        }
    }
    let message = format!("harness: what {program} answered, kept at {path}");
    let write = super::files::put(ctx, agent, path, content, message)?;
    let committed =
        move |ctx: &ExecCtx, output: &[u8]| then(ctx, files_trait::committed(output)?.id());
    Ok(Run::Step {
        step: Some(label),
        writes: vec![write],
        then: Box::new(committed),
    })
}

struct Seen {
    path: String,
    file: String,
    format: Format,
    size: u64,
    side: Option<(u32, u32)>,
    plain: bool,
    blobs: Vec<BlobId>,
}

fn shown(
    ctx: &ExecCtx,
    mut walk: Walk,
    name: Option<String>,
    seen: Seen,
    snapshot: BlobId,
) -> Result<Run, Error> {
    let mut said = json!({
        "path": seen.path,
        "snapshot": super::blob(&snapshot),
        "media_type": seen.format.media(),
        "size": seen.size,
    });
    if let Some((width, height)) = seen.side {
        said["width"] = json!(width);
        said["height"] = json!(height);
    }
    let path = seen.path;
    let source = match seen.side.filter(|_| seen.plain) {
        Some((width, height)) => pictures::PictureSource::PlainJpeg {
            path,
            snapshot,
            width,
            height,
            size: seen.size,
            chunks: seen.blobs,
        },
        None => pictures::PictureSource::File { path, snapshot },
    };
    let picture = Picture {
        name: seen.file,
        source,
    };
    pictures::added(ctx, walk.thread, &walk.call, picture)?;
    bind(&mut walk.bound, name, said);
    self::walk(ctx, walk)
}

/// What a stream said as it ended, and whether that was a refusal.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct End {
    pub said: Value,
    pub refused: bool,
}

pub(crate) fn heard(data: &[u8]) -> Option<End> {
    let (word, data) = stream::read(data);
    let said = serde_json::from_str(&data).unwrap_or_else(|_| json!(data));
    match word.as_str() {
        stream::ENDED => Some(End {
            said,
            refused: false,
        }),
        stream::REFUSED => Some(End {
            said: json!({ "refused": said }),
            refused: true,
        }),
        _ => None,
    }
}

pub(crate) fn noted(data: &[u8]) -> Option<Value> {
    let (word, data) = stream::read(data);
    (word == stream::NOTE).then(|| serde_json::from_str(&data).unwrap_or_else(|_| json!(data)))
}

fn bind(bound: &mut Map<String, Value>, name: Option<String>, value: Value) {
    if let Some(name) = name {
        bound.insert(name, value);
    }
}

fn finished(ctx: &QueryCtx, walk: &Walk) -> Value {
    let Some(returns) = &walk.tool.returns else {
        let steps = walk.tool.steps.iter().filter_map(|step| step.bind.as_ref());
        let bound: Map<String, Value> = steps
            .filter_map(|name| Some((name.clone(), walk.bound.get(name)?.clone())))
            .collect();
        let mut answer = Map::new();
        answer.insert("ok".into(), json!(true));
        answer.extend(bound);
        return Value::Object(answer);
    };
    let filled_in = |text: &str| pieces(text).and_then(|pieces| written(&pieces, &walk.bound));
    let answered = match returns {
        Returned::Text(text) => filled_in(text).map(|text| json!({ "ok": true, "text": text })),
        Returned::Json {
            json,
            elsewhere,
            unanswered_at,
        } => filled_in(json).and_then(|text| {
            let mut answer: Value = serde_json::from_str(&text)
                .map_err(|_| "json: what it names is no JSON text".to_owned())?;
            if (elsewhere.is_some() || unanswered_at.is_some()) && !answer.is_object() {
                return Err(
                    "elsewhere and unanswered_at add to an object, which json does not name"
                        .to_owned(),
                );
            }
            let elsewhere = elsewhere.as_deref().map(|named| said(named, &walk.bound));
            let found_nothing = elsewhere.transpose()? == Some(Value::Bool(true));
            if let Some(searched) = walk.tool.steps.last().filter(|_| found_nothing) {
                let texts = super::page::sought(&walk.bound);
                crate::network_list::say_elsewhere(&searched.program, &texts, &mut answer);
            }
            if let Some(place) = unanswered_at {
                let left = unanswered(ctx, place, filled_in)?;
                if !left.is_empty() {
                    answer["unanswered"] = Value::Array(left);
                }
            }
            Ok(answer)
        }),
    };
    match answered {
        Ok(value) => value,
        Err(why) => json!({ "ok": true, "unsaid": format!("returns: {why}") }),
    }
}

fn unanswered(
    ctx: &QueryCtx,
    place: &UnansweredAt,
    filled_in: impl Fn(&str) -> Result<String, String>,
) -> Result<Vec<Value>, String> {
    let resource =
        messaging_trait::Resource::new(&place.program, &place.kind, &filled_in(&place.id)?);
    let thread = place.thread.as_deref().map(|thread| {
        let root = filled_in(thread)?;
        root.parse().map_err(|_| {
            format!("unanswered_at: a thread is its first message's number, not {root}")
        })
    });
    crate::left_unanswered::at(ctx, resource, thread.transpose()?)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests;
