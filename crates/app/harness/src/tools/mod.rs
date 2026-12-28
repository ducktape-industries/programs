//! The tools a thread's model may call, each over one program of the network: its schema, the
//! check a call's input passes, the run once its input is whole, what it shows while its input
//! arrives, how what it showed or did is taken back, and what its stream says, for one that streams.
mod blob;
mod chat;
pub(crate) mod file;
pub(crate) mod files;
pub(crate) mod gather;
mod image;
mod inner_op;
pub(crate) mod interface;
mod network;
mod page;
pub(crate) mod prefix;
mod schedule;
mod service;
pub(crate) mod sign;
mod thread;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

// where a post call posts and its text so far, once its input says where, for the agent's draft
pub(crate) fn posting(tool: &str, input: &str) -> Option<(crate::Place, String)> {
    posts(tool).then(|| chat::posting_at(input)).flatten()
}

pub(crate) fn posts(tool: &str) -> bool {
    tool == <chat::Post as Tool>::NAME
}
pub(crate) use chat::{Destination, destination, message_id};

pub(crate) const SETS_TOPIC: &str = <thread::Topic as Tool>::NAME;
pub(crate) const OPENS_WORK: &str = <thread::Work as Tool>::NAME;
pub(crate) use thread::work_opened;

use ::program::{
    BlobId, Error, ExecCtx, Principal, ProgramId, QueryCtx, invalid, unexpected_reply,
};

use crate::schema::Keeps;
use abi::open::Open;
use identity_contract::AccountNumber;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::codec::unquoted;
use crate::public_activity::Does;
use crate::{ToolInfo, ToolKind, ToolOf};
use store::PageRequest;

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

/// What follows the files a run asked for, in their order: the snapshot each was read at and its
/// bytes.
pub(crate) type Reads = Box<dyn FnOnce(&ExecCtx, Vec<(BlobId, Vec<u8>)>) -> Result<Run, Error>>;

pub(crate) type AfterAnswer =
    Box<dyn FnOnce(&ExecCtx, Result<Vec<u8>, Error>) -> Result<Run, Error>>;

/// What follows the queries a run asked outside the block, side by side: each one's answer, in order.
pub(crate) type AfterAnswers =
    Box<dyn FnOnce(&ExecCtx, Vec<Result<Vec<u8>, Error>>) -> Result<Run, Error>>;

pub(crate) enum Run {
    Gather(Vec<gather::Call>),
    Done(Value),
    Files {
        files: Vec<(String, Option<BlobId>)>,
        then: Reads,
    },
    Outside {
        asks: Vec<(ProgramId, Vec<u8>)>,
        then: AfterAnswers,
    },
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
        step: Option<String>,
        writes: Vec<Write>,
        then: Following,
    },
    Streamed {
        request: crate::state::Streamed,
        about: String,
    },
    Model {
        request: model_contract::Op,
        then: AfterAnswer,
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
    const DOING: &'static str;
    const ICON: &'static str;
    const DESCRIPTION: &'static str;
    const WRITES: bool = false;
    const KIND: Option<ToolKind> = match Self::WRITES {
        true => Some(ToolKind::Writes),
        false => Some(ToolKind::Looks),
    };
    const OWN_AFFAIR: bool = false;
    const READS_FORMING_INPUT: bool = false;
    const ANSWER: Answer = Answer::Result;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn run(ctx: &ExecCtx, seat: &Seat, args: Self::Args) -> Result<Run, Error>;
    /// The call's result from its last write's output; an error fails the call, as a refused
    /// write does.
    fn render(_ctx: &QueryCtx, output: &[u8]) -> Result<Value, Error> {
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
    const DOING: &'static str;
    const ICON: &'static str;
    const DESCRIPTION: &'static str;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn read(ctx: &QueryCtx, seat: &Seat, args: Self::Args) -> Result<Value, Error>;
}

pub(crate) type Runs = fn(&ExecCtx, &Seat, Value) -> Result<Run, Error>;

pub(crate) type Renders = fn(&QueryCtx, &[u8]) -> Result<Value, Error>;

pub(crate) type Answers = fn(&QueryCtx, &Seat, Value) -> Result<Value, Error>;

#[derive(Clone, Copy)]
pub(crate) enum Act {
    Run(Runs),
    Read(Answers),
}

pub(crate) struct Entry {
    pub name: &'static str,
    pub doing: &'static str,
    pub icon: &'static str,
    pub description: &'static str,
    pub writes: bool,
    pub kind: Option<ToolKind>,
    pub own_affair: bool,
    pub reads_forming_input: bool,
    pub answer: Answer,
    pub schema: fn() -> Value,
    pub check: fn(&Value) -> Result<(), String>,
    pub act: Act,
    pub render: Renders,
    pub show: fn(&ExecCtx, &Seat, &str) -> Result<Show, Error>,
    pub void: fn(&ExecCtx, &Seat) -> Result<Undo, Error>,
}

impl Entry {
    pub fn does(&self) -> Does {
        Does {
            words: self.doing.to_owned(),
            kind: self.kind,
            icon: Some(self.icon.to_owned()),
        }
    }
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
        doing: T::DOING,
        icon: T::ICON,
        description: T::DESCRIPTION,
        writes: T::WRITES,
        kind: T::KIND,
        own_affair: T::OWN_AFFAIR,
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
        doing: T::DOING,
        icon: T::ICON,
        description: T::DESCRIPTION,
        writes: false,
        kind: Some(ToolKind::Looks),
        own_affair: false,
        reads_forming_input: false,
        answer: Answer::Result,
        schema: T::schema,
        check: read_check::<T>,
        act: Act::Read(read_as::<T>),
        render: |_, output| acknowledged(output),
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
    read_entry::<files::Diff>(),
    entry::<image::View>(),
    entry::<image::Generate>(),
    entry::<chat::Channels>(),
    entry::<chat::Members>(),
    entry::<chat::Messages>(),
    entry::<chat::Thread>(),
    read_entry::<chat::Search>(),
    entry::<chat::Post>(),
    entry::<gather::Gather>(),
    entry::<chat::React>(),
    entry::<network::Accounts>(),
    entry::<network::Account>(),
    entry::<network::Activity>(),
    entry::<interface::Schema>(),
    read_entry::<interface::Query>(),
    entry::<interface::Call>(),
    read_entry::<interface::Encode>(),
    entry::<blob::Put>(),
    read_entry::<thread::Search>(),
    read_entry::<thread::Read>(),
    entry::<thread::Topic>(),
    entry::<thread::Work>(),
    entry::<schedule::Book>(),
    entry::<schedule::List>(),
    entry::<schedule::Cancel>(),
];

pub(crate) fn find(name: &str) -> Option<&'static Entry> {
    CATALOG.iter().find(|entry| entry.name == name)
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    serde::Deserialize,
    borsh::BorshSerialize,
    borsh::BorshDeserialize,
    borsh::BorshSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    #[default]
    Result,
    Nil,
    #[serde(skip_deserializing)]
    Started,
}

pub(crate) const NIL_ANSWER: &str = "Sent; nothing more comes back unless it is refused.";

pub(crate) const POSTED: &str = "Sent. This turn ends here unless another of its calls brings a result back; nothing more comes back unless it is refused.";

const DETACH: &str = "true to go on once the other calls answer, without waiting for this one: its result arrives later as a message of its own";

// what a call of each of these tools answers the turn that makes it
pub(crate) fn answers<'a>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    names: impl Iterator<Item = &'a str>,
) -> Vec<Answer> {
    let kept = OnceCell::new();
    let answers = names.map(|name| {
        let kept = || kept.get_or_init(|| file::Kept::of(ctx, agent));
        let known = known(ctx, agent, kept, name);
        known.map_or(Answer::Result, |tool| tool.answer())
    });
    answers.collect()
}

/// Whether the model is asked again at once after calls that answer these: they answer nothing, and
/// no post is among them, which would have ended the turn.
pub(crate) fn asks_at_once(posted: bool, mut answers: impl Iterator<Item = Answer>) -> bool {
    !posted && answers.all(|answer| answer == Answer::Nil)
}

pub(crate) const DETACH_STARTED: &str = "true to be asked again at once, to go on with other work meanwhile; left out, its start does not ask you again, and what comes of it wakes this conversation by itself";

pub(crate) fn offered(mut schema: Value, answer: Answer) -> Value {
    let detach = match answer {
        Answer::Result => DETACH,
        Answer::Started => DETACH_STARTED,
        Answer::Nil => return schema,
    };
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.insert(
            "detach".into(),
            json!({ "type": "boolean", "description": detach }),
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

fn loaded_for(ctx: &QueryCtx, agent: AccountNumber) -> Result<file::Loaded, Error> {
    if crate::agents::profile(ctx, agent)?.is_none() {
        return Err(::program::not_found(format!("no account {agent}")));
    }
    let roster = crate::schema::roster(ctx).unwrap_or_default();
    Ok(file::load(ctx, agent, &roster))
}

pub(crate) fn kinds_of(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<Open<ToolOf>>, Error> {
    let loaded = loaded_for(ctx, agent)?;
    let native = CATALOG.iter().map(|entry| ToolOf {
        name: entry.name.into(),
        kind: entry.kind,
    });
    let written = loaded.tools.into_iter().map(|tool| ToolOf {
        name: tool.name,
        kind: tool.kind,
    });
    Ok(native.chain(written).map(Open::from).collect())
}

pub(crate) fn of_agent(ctx: &QueryCtx, agent: AccountNumber) -> Result<crate::AgentTools, Error> {
    let loaded = loaded_for(ctx, agent)?;
    let native = CATALOG.iter().map(|entry| crate::AgentTool {
        name: entry.name.into(),
        source: crate::ToolSource::Native,
    });
    let written = loaded.tools.iter().map(|tool| crate::AgentTool {
        name: tool.name.clone(),
        source: tool.source.clone(),
    });
    Ok(crate::AgentTools {
        tools: native.chain(written).collect(),
        shadowed: loaded.shadowed,
        problems: loaded.problems,
    })
}

pub(crate) fn spelled(name: &str) -> String {
    name.replace('_', " ")
}

pub(crate) fn unresolved(name: &str) -> Does {
    Does {
        words: spelled(name),
        kind: None,
        icon: None,
    }
}

pub(crate) enum Resolved {
    Native(&'static Entry),
    File(Box<file::FileTool>),
}

impl Resolved {
    pub fn known(&self) -> Known {
        match self {
            Resolved::Native(entry) => Known::Native(entry),
            Resolved::File(file) => Known::File(file.shown.clone()),
        }
    }

    pub fn does(&self, input: &Value) -> Does {
        self.known().does(input)
    }
}

/// A tool as those who follow its agent are told of a call of it, without what running it takes.
pub(crate) enum Known {
    Native(&'static Entry),
    File(file::Shown),
}

impl Known {
    pub fn does(&self, input: &Value) -> Does {
        match self {
            Known::Native(entry) => Does {
                words: interface::doing_in(entry.name, input)
                    .unwrap_or_else(|| entry.doing.to_owned()),
                ..entry.does()
            },
            Known::File(shown) => Does {
                words: shown.doing.clone(),
                kind: shown.kind,
                icon: shown.icon.clone(),
            },
        }
    }

    pub fn kind(&self) -> Option<ToolKind> {
        match self {
            Known::Native(entry) => entry.kind,
            Known::File(shown) => shown.kind,
        }
    }

    pub fn answer(&self) -> Answer {
        match self {
            Known::Native(entry) => entry.answer,
            Known::File(shown) => shown.answer,
        }
    }

    pub fn is_own_affair(&self) -> bool {
        matches!(self, Known::Native(entry) if entry.own_affair)
    }
}

// the tool `name` is to who follows `agent`: as harness keeps it, else as `resolve` finds it
pub(crate) fn known<'k>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    kept: impl FnOnce() -> &'k file::Kept,
    name: &str,
) -> Option<Known> {
    if let Some(entry) = find(name) {
        return Some(Known::Native(entry));
    }
    match kept().find(ctx, name) {
        file::Found::Shown(shown) => Some(Known::File(shown)),
        file::Found::NoTool => None,
        file::Found::NotKept => {
            let resolved = resolve(ctx, agent, name).ok().flatten();
            resolved.map(|tool| tool.known())
        }
    }
}

// the files the tools of these names may be written in for `agent`, which a frame about to `resolve`
// one takes first
pub(crate) fn written_in<'a>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>, Error> {
    let written = names.into_iter().filter(|name| find(name).is_none());
    file::paths(ctx, agent, written)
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
    if profile.is_none() {
        return Ok(None);
    }
    let tool = file::resolve(ctx, agent, name)?;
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

pub(crate) fn offers(files: &[file::Offered]) -> Vec<crate::ToolOffer> {
    let native = CATALOG.iter().map(|entry| crate::ToolOffer {
        name: entry.name.into(),
        description: entry.description.into(),
        schema: offered((entry.schema)(), entry.answer).to_string(),
    });
    let written = files.iter().map(|tool| crate::ToolOffer {
        name: tool.name.clone(),
        description: format!("{} ({})", tool.description, tool.source.words()),
        schema: tool.schema.to_string(),
    });
    native.chain(written).collect()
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
pub(crate) use text_reads::{WHOLE_UP_TO, lines};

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
    match cursor.as_deref().filter(|cursor| !cursor.is_empty()) {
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

// The names a page of rows says its accounts by, read of identity at once.
pub(crate) struct Names(BTreeMap<AccountNumber, String>);

impl Names {
    pub(crate) fn of<'p>(
        ctx: &QueryCtx,
        principals: impl IntoIterator<Item = &'p Principal>,
    ) -> Names {
        let here: BTreeSet<AccountNumber> = principals
            .into_iter()
            .filter_map(|principal| match principal {
                Principal::Account(number) => Some(*number),
                Principal::Root => None,
            })
            .filter(|number| !conversations_contract::is_foreign(*number))
            .collect();
        Names(crate::agents::names_of(ctx, here).unwrap_or_default())
    }

    pub(crate) fn said(&self, ctx: &QueryCtx, principal: &Principal) -> Value {
        json!(self.words(ctx, principal))
    }

    pub(crate) fn words(&self, ctx: &QueryCtx, principal: &Principal) -> String {
        let named = match principal {
            Principal::Account(number) => self.0.get(number).map(|name| (name, number)),
            Principal::Root => None,
        };
        match named {
            Some((name, number)) => format!("{name} (account {number})"),
            None => principal_words(ctx, principal),
        }
    }
}

pub(crate) fn principal(ctx: &QueryCtx, principal: &Principal) -> Value {
    Names::of(ctx, [principal]).said(ctx, principal)
}

// An empty page that is not the last is read as nothing found, and its cursor as what was.
pub(crate) fn listed_page(key: &str, rows: Vec<Value>, more: &Option<Vec<u8>>) -> Value {
    let is_empty = rows.is_empty();
    let mut answer = json!({ "next": next(more) });
    answer[key] = Value::Array(rows);
    if is_empty && more.is_some() {
        answer["note"] = json!(NONE_ON_THIS_PAGE);
    }
    answer
}

pub(crate) const NONE_ON_THIS_PAGE: &str = "nothing found in what this page read, and more to read: go on with next as cursor until next is null";

pub(crate) fn principal_words(ctx: &QueryCtx, principal: &Principal) -> String {
    match principal {
        Principal::Account(number) => crate::agents::account_words(ctx, *number),
        Principal::Root => "the network".into(),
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
