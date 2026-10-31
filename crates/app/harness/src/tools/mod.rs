//! The tools a thread's model may call, each over one program of the network: its schema, the
//! check a call's input passes, the run once its input is whole, what it shows while its input
//! arrives, how what it showed or did is taken back, and what its stream says, for one that streams.
mod blob;
mod chat;
mod edits;
pub(crate) mod file;
pub(crate) mod files;
mod forge;
pub(crate) mod gather;
mod image;
pub(crate) mod interface;
mod lines;
mod network;
pub(crate) mod prefix;
mod schedule;
mod service;
mod symbols;
mod thread;
mod wait;

// where a chat_post call posts and its text so far, once its input says where, for the agent's draft
pub(crate) fn posting(tool: &str, input: &str) -> Option<(String, Option<u64>, String)> {
    let posts = tool == <chat::Post as Tool>::NAME;
    posts.then(|| chat::posting_at(input)).flatten()
}

pub(crate) fn noted(ctx: &QueryCtx, tool: &str, input: &Value) -> Option<String> {
    let posts = tool == <chat::Post as Tool>::NAME;
    posts.then(|| chat::noted(ctx, input)).flatten()
}

use ::program::{
    BlobId, Error, ExecCtx, Principal, ProgramId, QueryCtx, invalid, unexpected_reply,
};
use abi::role::egress;
use abi::role::identity::AccountNumber;
use serde::de::DeserializeOwned;

use crate::schema::Keeps;
use serde_json::{Value, json};
use store::PageRequest;

use crate::ToolInfo;
use crate::codec::unquoted;

pub(crate) struct Seat<'a> {
    pub thread: u64,
    pub agent: AccountNumber,
    pub call: &'a str,
    pub shown: Option<&'a Value>,
}

pub(crate) fn held_for(thread: u64, call: &str) -> Vec<u8> {
    let line = [b"tool/".as_slice(), call.as_bytes(), b"/"].concat();
    crate::turns::held_on(thread, &line)
}

pub(crate) struct Write {
    pub target: ProgramId,
    pub payload: Vec<u8>,
    pub rollback: bool,
}

pub(crate) type Reading = Box<dyn FnOnce(&[u8]) -> Result<Value, Error>>;

pub(crate) type Following = Box<dyn FnOnce(&ExecCtx, &[u8]) -> Result<Run, Error>>;

pub(crate) enum Run {
    Gather(Vec<gather::Call>),
    Done(Value),
    Write(Vec<Write>),
    Read {
        writes: Vec<Write>,
        read: Reading,
    },
    Then {
        writes: Vec<Write>,
        then: Following,
    },
    Step {
        step: String,
        writes: Vec<Write>,
        then: Following,
    },
    Paced {
        request: egress::Request,
        body: Option<String>,
        about: String,
    },
}

pub(crate) fn write(target: impl Into<ProgramId>, payload: Vec<u8>) -> Run {
    Run::Write(vec![Write {
        target: target.into(),
        payload,
        rollback: false,
    }])
}

pub(crate) enum Show {
    Wait,
    Write { writes: Vec<Write>, shown: Value },
}

pub(crate) enum Undo {
    Stays,
    Writes(Vec<Write>),
}

pub(crate) trait Tool {
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    const WRITES: bool = false;
    const READS_FORMING_INPUT: bool = false;
    const ANSWER: Answer = Answer::Result;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn run(ctx: &ExecCtx, seat: &Seat, args: Self::Args) -> Result<Run, Error>;
    /// The call's result from its last write's output; an error fails the call, as a refused
    /// write does.
    fn render(output: &[u8]) -> Result<Value, Error> {
        acknowledged(output)
    }
    fn show(_ctx: &ExecCtx, _seat: &Seat, _input: &str) -> Result<Show, Error> {
        Ok(Show::Wait)
    }
    fn void(_ctx: &ExecCtx, _seat: &Seat) -> Result<Undo, Error> {
        Ok(Undo::Stays)
    }
}

pub(crate) trait ReadTool {
    const NAME: &'static str;
    const DESCRIPTION: &'static str;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn read(ctx: &QueryCtx, seat: &Seat, args: Self::Args) -> Result<Value, Error>;
}

pub(crate) type Runs = fn(&ExecCtx, &Seat, Value) -> Result<Run, Error>;

pub(crate) type Reads = fn(&QueryCtx, &Seat, Value) -> Result<Value, Error>;

#[derive(Clone, Copy)]
pub(crate) enum Act {
    Run(Runs),
    Read(Reads),
}

pub(crate) struct Entry {
    pub name: &'static str,
    pub description: &'static str,
    pub writes: bool,
    pub reads_forming_input: bool,
    pub answer: Answer,
    pub schema: fn() -> Value,
    pub check: fn(&Value) -> Result<(), String>,
    pub act: Act,
    pub render: fn(&[u8]) -> Result<Value, Error>,
    pub show: fn(&ExecCtx, &Seat, &str) -> Result<Show, Error>,
    pub void: fn(&ExecCtx, &Seat) -> Result<Undo, Error>,
}

fn fits<A: DeserializeOwned>(name: &str, input: &Value) -> Result<(), String> {
    serde_json::from_value::<A>(input.clone())
        .map(drop)
        .map_err(|error| format!("{name} input: {error}"))
}

fn check<T: Tool>(input: &Value) -> Result<(), String> {
    fits::<T::Args>(T::NAME, input)
}

fn read_check<T: ReadTool>(input: &Value) -> Result<(), String> {
    fits::<T::Args>(T::NAME, input)
}

fn run<T: Tool>(ctx: &ExecCtx, seat: &Seat, input: Value) -> Result<Run, Error> {
    let args = serde_json::from_value(input).map_err(|error| invalid(error.to_string()))?;
    T::run(ctx, seat, args)
}

fn read_as<T: ReadTool>(ctx: &QueryCtx, seat: &Seat, input: Value) -> Result<Value, Error> {
    let args = serde_json::from_value(input).map_err(|error| invalid(error.to_string()))?;
    T::read(ctx, seat, args)
}

const fn entry<T: Tool>() -> Entry {
    Entry {
        name: T::NAME,
        description: T::DESCRIPTION,
        writes: T::WRITES,
        reads_forming_input: T::READS_FORMING_INPUT,
        answer: T::ANSWER,
        schema: T::schema,
        check: check::<T>,
        act: Act::Run(run::<T>),
        render: T::render,
        show: T::show,
        void: T::void,
    }
}

const fn read_entry<T: ReadTool>() -> Entry {
    Entry {
        name: T::NAME,
        description: T::DESCRIPTION,
        writes: false,
        reads_forming_input: false,
        answer: Answer::Result,
        schema: T::schema,
        check: read_check::<T>,
        act: Act::Read(read_as::<T>),
        render: acknowledged,
        show: waits,
        void: stays,
    }
}

fn waits(_: &ExecCtx, _: &Seat, _: &str) -> Result<Show, Error> {
    Ok(Show::Wait)
}

fn stays(_: &ExecCtx, _: &Seat) -> Result<Undo, Error> {
    Ok(Undo::Stays)
}

pub(crate) const CATALOG: &[Entry] = &[
    entry::<files::List>(),
    read_entry::<files::Read>(),
    read_entry::<files::Find>(),
    read_entry::<files::Grep>(),
    entry::<files::History>(),
    entry::<files::Write>(),
    entry::<files::Edit>(),
    entry::<files::SetList>(),
    entry::<files::Remove>(),
    entry::<files::Move>(),
    entry::<files::Diff>(),
    entry::<image::View>(),
    entry::<chat::Channels>(),
    entry::<chat::Members>(),
    entry::<chat::Messages>(),
    entry::<chat::Thread>(),
    read_entry::<chat::Search>(),
    entry::<chat::Post>(),
    entry::<gather::Gather>(),
    entry::<chat::React>(),
    entry::<forge::Repos>(),
    entry::<forge::Log>(),
    entry::<forge::Tree>(),
    read_entry::<forge::Read>(),
    read_entry::<forge::Find>(),
    read_entry::<forge::Grep>(),
    entry::<forge::Changes>(),
    entry::<forge::Change>(),
    entry::<forge::Commit>(),
    entry::<forge::ChangeOpen>(),
    entry::<forge::ChangeComment>(),
    entry::<forge::ChangeClose>(),
    entry::<network::Accounts>(),
    entry::<network::Account>(),
    entry::<network::Activity>(),
    entry::<interface::Schema>(),
    read_entry::<interface::Query>(),
    entry::<interface::Call>(),
    entry::<blob::Put>(),
    read_entry::<thread::Search>(),
    read_entry::<thread::Read>(),
    entry::<thread::Topic>(),
    entry::<schedule::Book>(),
    entry::<schedule::List>(),
    entry::<schedule::Cancel>(),
    entry::<wait::For>(),
    entry::<wait::List>(),
    entry::<wait::Cancel>(),
];

pub(crate) fn find(name: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|entry| entry.name == name)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Answer {
    #[default]
    Result,
    Nil,
}

pub(crate) const NIL_ANSWER: &str = "Sent. Nothing more comes back unless it is refused.";

const DETACH: &str = "true to go on at once without waiting for this call: its result arrives later as a message of its own";

pub(crate) fn answer(ctx: &dyn Keeps, agent: AccountNumber, name: &str) -> Answer {
    match resolve(ctx, agent, name) {
        Ok(Some(Resolved::Native(entry))) => entry.answer,
        Ok(Some(Resolved::File(tool))) => tool.answer,
        Ok(None) | Err(_) => Answer::Result,
    }
}

pub(crate) fn offered(mut schema: Value, answer: Answer) -> Value {
    let properties = schema.get_mut("properties").and_then(Value::as_object_mut);
    if let (Answer::Result, Some(properties)) = (answer, properties) {
        properties.insert(
            "detach".into(),
            json!({ "type": "boolean", "description": DETACH }),
        );
    }
    schema
}

pub(crate) fn detached(input: &Value) -> bool {
    input.get("detach").and_then(Value::as_bool) == Some(true)
}

pub(crate) fn undetached(input: &str) -> String {
    let Ok(Value::Object(mut fields)) = serde_json::from_str::<Value>(input) else {
        return input.to_owned();
    };
    match fields.remove("detach") {
        Some(_) => Value::Object(fields).to_string(),
        None => input.to_owned(),
    }
}

// every tool `agent` gets and where it is read from, the shared tool files its own take the place
// of, and why each tool file left out does not load
pub(crate) fn of_agent(ctx: &QueryCtx, agent: AccountNumber) -> Result<crate::AgentTools, Error> {
    let profile = crate::agents::profile(ctx, agent)?
        .ok_or_else(|| ::program::not_found(format!("no account {agent}")))?;
    let loaded = file::load(ctx, &profile.name);
    let native = CATALOG.iter().map(|entry| crate::AgentTool {
        name: entry.name.into(),
        source: crate::ToolSource::Native,
    });
    let written = loaded.tools.iter().map(|tool| crate::AgentTool {
        name: tool.name.clone(),
        source: crate::ToolSource::File {
            path: tool.path.clone(),
            snapshot: tool.snapshot,
        },
    });
    Ok(crate::AgentTools {
        tools: native.chain(written).collect(),
        shadowed: loaded.shadowed,
        problems: loaded.problems,
    })
}

pub(crate) enum Resolved {
    Native(&'static Entry),
    File(Box<file::FileTool>),
}

// the tool `name` is for `agent`: harness's own, else the agent's tool file, else the shared one;
// a tool file that does not load says why
pub(crate) fn resolve(
    ctx: &dyn Keeps,
    agent: AccountNumber,
    name: &str,
) -> Result<Option<Resolved>, String> {
    if let Some(entry) = find(name) {
        return Ok(Some(Resolved::Native(entry)));
    }
    let profile = crate::agents::profile(ctx.query_ctx(), agent)
        .map_err(|error| crate::calls::refusal(&error))?;
    let Some(profile) = profile else {
        return Ok(None);
    };
    let tool = file::resolve(ctx, &profile.name, name)?;
    Ok(tool.map(|tool| Resolved::File(Box::new(tool))))
}

// a call's input with each field its tool's schema gives no type read as the JSON it holds
pub(crate) fn untyped_read(tool: &str, input: &mut Value) {
    let Some(entry) = find(tool) else {
        return;
    };
    let schema = (entry.schema)();
    let (Some(properties), Some(fields)) =
        (schema["properties"].as_object(), input.as_object_mut())
    else {
        return;
    };
    let typed = ["type", "enum", "const", "anyOf", "oneOf", "allOf", "$ref"];
    for (name, field) in properties {
        if typed.iter().any(|key| field.get(key).is_some()) {
            continue;
        }
        if let Some(held) = fields.get(name).and_then(unquoted) {
            fields.insert(name.clone(), held);
        }
    }
}

pub(crate) fn infos() -> Vec<ToolInfo> {
    CATALOG
        .iter()
        .map(|entry| ToolInfo {
            name: entry.name.into(),
            description: entry.description.into(),
            schema: offered((entry.schema)(), entry.answer).to_string(),
            writes: entry.writes,
        })
        .collect()
}

// a write's output that says nothing more than that it applied
pub(crate) fn acknowledged(_output: &[u8]) -> Result<Value, Error> {
    Ok(json!({ "ok": true }))
}

pub(crate) fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

pub(crate) use store::LISTED;

pub(crate) const WHOLE_UP_TO: u64 = 4096;

pub(crate) fn ahead(ctx: &ExecCtx, blocks: u64) -> Result<u64, Error> {
    let now = ctx.env().height;
    now.checked_add(blocks).ok_or_else(|| {
        invalid(format!(
            "{blocks} blocks after block {now} is past the last height a block can have"
        ))
    })
}

pub(crate) fn cursor_schema() -> Value {
    json!({ "type": "string", "description": "the `next` of the previous page, to read the page after it" })
}

pub(crate) fn page(cursor: &Option<String>) -> Result<PageRequest, Error> {
    match cursor {
        None => Ok(PageRequest::default()),
        Some(cursor) => {
            let after = design::unhex(cursor)
                .ok_or_else(|| invalid("a cursor is the hex `next` of a page"))?;
            Ok(PageRequest {
                after: Some(after),
                ..PageRequest::default()
            })
        }
    }
}

pub(crate) fn next(next: &Option<Vec<u8>>) -> Value {
    next.as_deref().map(abi::hex).into()
}

pub(crate) fn principal(ctx: &QueryCtx, principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => json!(format!("account {number}")),
        Principal::Root => json!("the network"),
        Principal::Foreign(foreign) => json!(crate::agents::foreign_handle(ctx, *foreign)),
    }
}

pub(crate) fn blob(id: &BlobId) -> Value {
    json!(abi::hex(id.digest()))
}

pub(crate) fn unexpected(program: &str, asked: &str, reply: &impl std::fmt::Debug) -> Error {
    unexpected_reply(program, asked, reply)
}

#[cfg(test)]
mod tests;

pub(crate) fn ends_turn(tool: &str, input: &Value) -> bool {
    if tool == <wait::For as Tool>::NAME {
        return true;
    }
    if tool == <gather::Gather as Tool>::NAME {
        return serde_json::from_value::<gather::Args>(input.clone())
            .ok()
            .is_some_and(|args| {
                args.calls
                    .iter()
                    .any(|call| ends_turn(&call.tool, &call.input))
            });
    }
    false
}

pub(crate) fn ended_turn(tool: &str, text: &str, failed: bool) -> bool {
    if tool == <wait::For as Tool>::NAME {
        return !failed;
    }
    if tool == <gather::Gather as Tool>::NAME {
        return serde_json::from_str::<Value>(text)
            .ok()
            .is_some_and(|value| value["ends_turn"] == true);
    }
    false
}
