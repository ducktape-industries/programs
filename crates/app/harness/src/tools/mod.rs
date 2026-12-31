//! The tools a thread's model may call, each over one program of the network: its schema, the
//! check a call's input passes, the run once its input is whole, how what it did is taken back, and
//! what its stream says, for one that streams.
mod blob;
pub(crate) mod deeds;
mod entrusted;
pub(crate) mod file;
pub(crate) mod files;
pub(crate) mod gather;
pub(crate) mod image;
pub(crate) mod inner_op;
pub(crate) mod interface;
pub(crate) mod left;
mod name_talk;
mod network;
mod page;
pub(crate) mod post;
mod schedule;
pub(crate) mod search;
mod service;
pub(crate) mod set_for;
pub(crate) mod sign;
mod thread;
pub(crate) mod turn_end;

pub(crate) const SETS_TOPIC: &str = <thread::Topic as Tool>::NAME;
pub(crate) const OPENS_WORK: &str = <thread::Work as Tool>::NAME;
pub(crate) const SENDS_AN_OP: &str = <interface::Call as Tool>::NAME;
pub(crate) const NAMES_ITS_TALK: &str = <name_talk::NameTalk as Tool>::NAME;
pub(crate) use thread::work_opened;

use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, invalid, unexpected_reply};

use crate::schema::Keeps;
use abi::open::Open;
use harness_contract::rooms::ROWS;
use identity_role::AccountNumber;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::codec::unquoted;
use crate::public_activity::Does;
use crate::{ToolInfo, ToolKind, ToolOf};

pub(crate) struct Seat<'a> {
    pub thread: u64,
    pub agent: AccountNumber,
    pub call: &'a str,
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

pub(crate) type Reading = Box<dyn FnOnce(&QueryCtx, &[u8]) -> Result<Value, Error>>;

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
        request: harness_provider_trait::Request,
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
    const ANSWER: Answer = Answer::Result;
    /// Whether a talk's call of it stays encrypted though it does something: its args are then the input
    /// as it came, which harness reads nothing of.
    const STAYS_SEALED: bool = false;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn run(ctx: &ExecCtx, seat: &Seat, args: Self::Args) -> Result<Run, Error>;
    /// The call's result from its last write's output; an error fails the call, as a refused
    /// write does.
    fn render(_ctx: &QueryCtx, output: &[u8]) -> Result<Value, Error> {
        acknowledged(output)
    }
    fn void(_ctx: &ExecCtx, _seat: &Seat) -> Result<Undo, Error> {
        Ok(Undo::Stays)
    }
}

/// A tool that only reads, in the block its call runs in, where a `ReadTool` reads off its path.
pub(crate) trait Look {
    const NAME: &'static str;
    const DOING: &'static str;
    const ICON: &'static str;
    const DESCRIPTION: &'static str;
    const OWN_AFFAIR: bool = false;
    type Args: DeserializeOwned;
    fn schema() -> Value;
    fn look(ctx: &dyn Keeps, seat: &Seat, args: Self::Args) -> Result<Value, Error>;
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

pub(crate) type Looks = fn(&dyn Keeps, &Seat, Value) -> Result<Value, Error>;

pub(crate) type Answers = fn(&QueryCtx, &Seat, Value) -> Result<Value, Error>;

/// How far a look-up has come that takes more than one read has the fuel for: what to read, each by
/// itself, and what goes on from their answers.
pub(crate) enum Step {
    Done(Value),
    Reads {
        reads: Vec<Vec<u8>>,
        so_far: Vec<u8>,
    },
}

pub(crate) type Begins = fn(&QueryCtx, &Seat, Value) -> Result<Step, Error>;

pub(crate) type ReadsOne = fn(&QueryCtx, &Seat, Value, &[u8]) -> Result<Vec<u8>, Error>;

pub(crate) type GoesOn = fn(&[u8], Vec<Result<Vec<u8>, Error>>) -> Result<Step, Error>;

/// A look-up in steps, for the computer that looks up for a talk: it asks each as its own query.
#[derive(Clone, Copy)]
pub(crate) struct Steps {
    pub begins: Begins,
    pub reads: ReadsOne,
    pub goes_on: GoesOn,
}

#[derive(Clone, Copy)]
pub(crate) enum Act {
    Run(Runs),
    /// As `Run`, and a talk's in these steps.
    Steps(Runs, Steps),
    Look(Looks),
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
    pub answer: Answer,
    pub stays_sealed: bool,
    pub schema: fn() -> Value,
    pub check: fn(&Value) -> Result<(), String>,
    pub act: Act,
    pub render: Renders,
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

    pub fn looks(&self) -> bool {
        !matches!(self.act, Act::Run(_))
    }

    /// Whether what a talk calls it with stays encrypted.
    pub fn stays_sealed(&self) -> bool {
        self.stays_sealed || self.looks()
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

fn look_check<T: Look>(input: &Value) -> Result<(), String> {
    fits::<T::Args>(T::NAME, input)
}

fn read_check<T: ReadTool>(input: &Value) -> Result<(), String> {
    fits::<T::Args>(T::NAME, input)
}

fn run<T: Tool>(ctx: &ExecCtx, seat: &Seat, input: Value) -> Result<Run, Error> {
    let args = serde_json::from_value(input).map_err(|error| invalid(error.to_string()))?;
    T::run(ctx, seat, args)
}

fn look_as<T: Look>(ctx: &dyn Keeps, seat: &Seat, input: Value) -> Result<Value, Error> {
    let args = serde_json::from_value(input).map_err(|error| invalid(error.to_string()))?;
    T::look(ctx, seat, args)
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
        answer: T::ANSWER,
        stays_sealed: T::STAYS_SEALED,
        schema: T::schema,
        check: check::<T>,
        act: Act::Run(run::<T>),
        render: T::render,
        void: T::void,
    }
}

const fn look_entry<T: Look>() -> Entry {
    Entry {
        name: T::NAME,
        doing: T::DOING,
        icon: T::ICON,
        description: T::DESCRIPTION,
        writes: false,
        kind: Some(ToolKind::Looks),
        own_affair: T::OWN_AFFAIR,
        answer: Answer::Result,
        stays_sealed: false,
        schema: T::schema,
        check: look_check::<T>,
        act: Act::Look(look_as::<T>),
        render: |_, output| acknowledged(output),
        void: stays,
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
        answer: Answer::Result,
        stays_sealed: false,
        schema: T::schema,
        check: read_check::<T>,
        act: Act::Read(read_as::<T>),
        render: |_, output| acknowledged(output),
        void: stays,
    }
}

fn stays(_: &ExecCtx, _: &Seat) -> Result<Undo, Error> {
    Ok(Undo::Stays)
}

pub(crate) const CATALOG: &[Entry] = &[
    search::ENTRY,
    entry::<image::View>(),
    entry::<image::Generate>(),
    entry::<post::Post>(),
    entry::<gather::Gather>(),
    look_entry::<network::Accounts>(),
    look_entry::<network::Account>(),
    look_entry::<interface::Schema>(),
    read_entry::<interface::Query>(),
    entry::<interface::Call>(),
    read_entry::<interface::Encode>(),
    entry::<blob::Put>(),
    read_entry::<thread::Search>(),
    read_entry::<thread::Read>(),
    entry::<thread::Topic>(),
    entry::<thread::Work>(),
    entry::<schedule::Book>(),
    look_entry::<schedule::List>(),
    entry::<schedule::Cancel>(),
];

/// What an encrypted talk offers beside the catalog.
pub(crate) const IN_A_TALK: &[Entry] = &[entry::<schedule::Wake>(), entry::<name_talk::NameTalk>()];

pub(crate) fn find(name: &str) -> Option<&'static Entry> {
    let mut entries = CATALOG.iter().chain(IN_A_TALK);
    entries.find(|entry| entry.name == name)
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

pub(crate) const POSTED_AND_GOES_ON: &str = "Sent, and your turn goes on. They see nothing you write after this but another post, so post what comes of it. Nothing more comes back of this one unless it is refused.";

const DETACH: &str = "true to go on once the other calls answer, without waiting for this one: its result arrives later as a message of its own";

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

/// `schema` without the `detach` harness gives a tool's calls.
pub(crate) fn unoffered(mut schema: Value) -> Value {
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        properties.remove("detach");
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

type Named = (Vec<&'static Entry>, file::Loaded);

fn loaded_for(ctx: &QueryCtx, agent: AccountNumber) -> Result<Named, Error> {
    if crate::agents::profile(ctx, agent)?.is_none() {
        return Err(::program::not_found(format!("no account {agent}")));
    }
    let run = crate::agents::harnessed_agent(ctx, agent)?;
    let named = match &run {
        Some(agent) => crate::agents::named_tools(ctx, agent)?,
        None => None,
    };
    let roster = crate::schema::roster(ctx).unwrap_or_default();
    let written = file::load(ctx, agent, &roster);
    let native = CATALOG.iter();
    let native = native.filter(|entry| crate::light::has(named.as_deref(), entry.name));
    let native = native.collect();
    Ok(match named {
        Some(named) => (native, written.only(&named)),
        None => (native, written),
    })
}

pub(crate) fn kinds_of(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<Open<ToolOf>>, Error> {
    let (native, loaded) = loaded_for(ctx, agent)?;
    let native = native.into_iter().map(|entry| ToolOf {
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
    let (native, loaded) = loaded_for(ctx, agent)?;
    let native = native.into_iter().map(|entry| crate::AgentTool {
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

    /// Whether a call of it reads what the network keeps and does nothing else.
    pub fn looks(&self) -> bool {
        match self {
            Resolved::Native(entry) => entry.looks(),
            Resolved::File(file) => file.reads(),
        }
    }

    /// Whether what a talk calls it with stays encrypted.
    pub fn stays_sealed(&self) -> bool {
        match self {
            Resolved::Native(entry) => entry.stays_sealed(),
            Resolved::File(file) => file.reads(),
        }
    }

    /// Whether it is read off the path of a block wherever it is called.
    pub fn reads(&self) -> bool {
        match self {
            Resolved::Native(entry) => matches!(entry.act, Act::Read(_)),
            Resolved::File(file) => file.reads(),
        }
    }

    pub fn steps(&self) -> Option<Steps> {
        match self {
            Resolved::Native(entry) => match entry.act {
                Act::Steps(_, steps) => Some(steps),
                _ => None,
            },
            Resolved::File(_) => None,
        }
    }

    /// What a call of a tool that only reads answers.
    pub fn looked_up(self, ctx: &QueryCtx, seat: &Seat, input: Value) -> Result<Value, Error> {
        match self {
            Resolved::Native(entry) => match entry.act {
                Act::Look(look) => look(ctx, seat, input),
                Act::Read(read) => read(ctx, seat, input),
                Act::Steps(..) => Err(invalid(format!(
                    "{} is not looked up in one read",
                    entry.name
                ))),
                Act::Run(_) => Err(invalid(format!("{} does more than read", entry.name))),
            },
            Resolved::File(file) => file::answer(ctx, seat, *file, input),
        }
    }

    pub fn check(&self, input: &Value) -> Result<(), String> {
        match self {
            Resolved::Native(entry) => (entry.check)(input),
            Resolved::File(file) => file.check(input),
        }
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

// harness's own tools teach a room's address under the name its rows have for whoever keeps the rooms
pub(crate) fn taught(words: &str, rooms: &str) -> String {
    words.replace(ROWS, rooms)
}

/// The tools a model is offered, `rooms` being the program that keeps the rooms.
pub(crate) fn offers(rooms: &str, files: &[file::Offered]) -> Vec<crate::ToolOffer> {
    let native = CATALOG.iter().map(|entry| crate::ToolOffer {
        name: entry.name.into(),
        description: taught(entry.description, rooms),
        schema: taught(&offered((entry.schema)(), entry.answer).to_string(), rooms),
    });
    let written = files.iter().map(|tool| crate::ToolOffer {
        name: tool.name.clone(),
        description: format!("{} ({})", tool.description, tool.source.words()),
        schema: tool.schema.to_string(),
    });
    native.chain(written).collect()
}

pub(crate) fn infos(rooms: &str) -> Vec<ToolInfo> {
    CATALOG
        .iter()
        .map(|entry| ToolInfo {
            name: entry.name.into(),
            description: taught(entry.description, rooms),
            schema: taught(&offered((entry.schema)(), entry.answer).to_string(), rooms),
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

pub(crate) use tool_answers::{LISTED, blob, next, page};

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

pub(crate) fn unexpected(program: &str, asked: &str, reply: &impl std::fmt::Debug) -> Error {
    unexpected_reply(program, asked, reply)
}

#[cfg(test)]
mod tests;
