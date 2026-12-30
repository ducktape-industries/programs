//! One turn in the Agent Client Protocol, with no call to the computer in it: an agent's lines go in, and
//! what is to be done next comes out. A turn walks one road (`Phase`): the agent says what it can, the
//! session is opened again or anew, set as the settings ask, and told the messages, and then says until it
//! is over. Nothing here knows an agent's product by name; what differs between them they say themselves.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use acp::{ITS_OWN_CHOICE, Question};
use model_wire::{
    Class, Failure, Filled, Message, Request, Stop, Thinking, Tool, Usage, UserBlock,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::mcp;
use crate::said::{Answer, shown};

const PROTOCOL: u64 = 1;
const NOT_SIGNED_IN: i64 = -32000;
const NOT_FOUND: i64 = -32002;
const UNKNOWN_METHOD: i64 = -32601;
/// The mode in which an agent asks before each step that changes something.
const ASKS_FIRST: &str = "default";
/// Each talk is a session of its own, and all of an agent's work in the one folder it writes.
pub(crate) const SIDE_BY_SIDE: &str = "Other talks of yours may be at work in this same folder right now. Read a file again right before you change it.";
const LONGEST_TITLE: usize = 300;
const LONGEST_INPUT: usize = 3000;
const LONGEST_REFUSAL: usize = 500;

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Write(Value),
    /// The session is open and set. The turn begins on the chain before the step after this one.
    Begins {
        session: String,
    },
    Over(Over),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Over {
    /// Its answer is whole.
    Said,
    /// It never began, and the agent was told nothing.
    Failed(Failure),
    /// It never began, since the agent no longer has the session it was to go on in.
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    Initialize,
    New,
    Resume,
    Load,
    Set,
    Prompt,
}

/// What an agent says of itself.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Agent {
    resumes: bool,
    loads: bool,
    sees_pictures: bool,
    reads_files: bool,
    /// The names of its own it takes words for its system prompt under.
    adds_to_its_prompt: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Waiting {
    id: Value,
    yes: Option<String>,
    no: Option<String>,
    title: String,
    shows: String,
}

/// What a turn is asked with, whatever the agent.
pub(crate) struct Asked {
    pub(crate) request: Request,
    pub(crate) folder: String,
    pub(crate) session: Option<String>,
    pub(crate) questions_allowed: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Talk {
    pub(crate) answer: Answer,
    folder: String,
    questions_allowed: bool,
    model: String,
    thinking: Option<Thinking>,
    /// This network's tools by name, each with the names of its arguments.
    tools: BTreeMap<String, BTreeSet<String>>,
    system: String,
    messages: Vec<Message>,
    session: Option<String>,
    /// The session began in this turn.
    is_new: bool,
    agent: Agent,
    phase: Phase,
    /// What the session is still to be set to, by the method that sets it.
    sets: VecDeque<(String, Value)>,
    /// The session has the mode that asks first, so it stays in it.
    asks_first: bool,
    /// The number of the last ask of ours, and of the one the turn goes on from.
    asked: u64,
    awaited: u64,
    waiting: VecDeque<Waiting>,
}

fn failed(class: Class, why: impl Into<String>) -> Vec<Step> {
    vec![Step::Over(Over::Failed(Failure::new(class, why)))]
}

fn said_no(error: &Value) -> String {
    if error["code"].as_i64() == Some(NOT_SIGNED_IN) {
        return "The agent's sign-in on its computer is missing or has run out, so its owner has to sign in there again.".to_owned();
    }
    let message = error["message"].as_str().unwrap_or("it did not say why");
    let message = shown(message, LONGEST_REFUSAL);
    format!("The agent on its computer refused: {message}")
}

fn with_arguments(tool: Tool) -> (String, BTreeSet<String>) {
    let arguments = tool.schema["properties"].as_object();
    let names = arguments
        .into_iter()
        .flatten()
        .map(|(name, _)| name.clone());
    (tool.name, names.collect())
}

fn is_true(value: &Value) -> bool {
    value.as_bool() == Some(true)
}

/// The texts of a prompt, each kept apart from the next: an agent joins them as they come.
fn kept_apart(mut prompt: Vec<Value>) -> Vec<Value> {
    let last = prompt.len().saturating_sub(1);
    for told in &mut prompt[..last] {
        if let Some(text) = told["text"].as_str() {
            told["text"] = json!(format!("{text}\n\n"));
        }
    }
    prompt
}

impl Agent {
    fn of(initialized: &Value) -> Agent {
        let can = &initialized["agentCapabilities"];
        let adds = |(name, its): (&String, &Value)| {
            is_true(&its["systemPrompt"]["append"]).then(|| name.clone())
        };
        let its_own = can["_meta"].as_object().into_iter().flatten();
        Agent {
            resumes: can["sessionCapabilities"]["resume"].is_object(),
            loads: is_true(&can["loadSession"]),
            sees_pictures: is_true(&can["promptCapabilities"]["image"]),
            reads_files: is_true(&can["promptCapabilities"]["embeddedContext"]),
            adds_to_its_prompt: its_own.filter_map(adds).collect(),
        }
    }

    /// What a message says, as the agent takes it.
    fn told(&self, said: UserBlock) -> Vec<Value> {
        let words = |text: &str| json!({ "type": "text", "text": text });
        vec![match said {
            UserBlock::Text { text } => words(&text),
            UserBlock::Image { media, data } if media.starts_with("image/") => {
                match self.sees_pictures {
                    true => json!({ "type": "image", "mimeType": media, "data": data }),
                    false => words("(A picture, which you can't be shown.)"),
                }
            }
            UserBlock::Image { media, data } => match self.reads_files {
                true => json!({
                    "type": "resource",
                    "resource": { "uri": "ducktape:attachment", "mimeType": media, "blob": data },
                }),
                false => words(&format!("(A file, {media}, which you can't be shown.)")),
            },
            UserBlock::SealedImage { .. } | UserBlock::Kept { .. } => {
                words("(A picture that can't be shown here.)")
            }
            UserBlock::Result { call, content, .. } => {
                let came = words(&format!("What came of your call {call}:"));
                let content = content.into_iter().map(UserBlock::from);
                let content = content.flat_map(|block| self.told(block));
                return [came].into_iter().chain(content).collect();
            }
            // the tools are shown whole each time the agent starts the server that has them
            UserBlock::Tools { .. } => return Vec::new(),
        }]
    }
}

impl Talk {
    pub(crate) fn of(asked: Asked) -> Talk {
        let Asked {
            request,
            folder,
            session,
            questions_allowed,
        } = asked;
        let mut system = request.system;
        system.push(SIDE_BY_SIDE.to_owned());
        Talk {
            answer: Answer::default(),
            folder,
            questions_allowed,
            model: request.model,
            thinking: request.thinking,
            tools: request.tools.into_iter().map(with_arguments).collect(),
            system: system.join("\n\n"),
            messages: request.messages,
            is_new: session.is_none(),
            session,
            agent: Agent::default(),
            phase: Phase::Initialize,
            sets: VecDeque::new(),
            asks_first: false,
            asked: 0,
            awaited: 0,
            waiting: VecDeque::new(),
        }
    }

    pub(crate) fn begins(&mut self) -> Vec<Step> {
        let ours = json!({
            "protocolVersion": PROTOCOL,
            "clientInfo": { "name": "ducktape", "version": env!("CARGO_PKG_VERSION") },
            "clientCapabilities": {
                "fs": { "readTextFile": false, "writeTextFile": false },
                "terminal": false,
            },
        });
        vec![self.goes_on(Phase::Initialize, "initialize", ours)]
    }

    pub(crate) fn has_begun(&self) -> bool {
        self.phase == Phase::Prompt
    }

    /// What a person is to answer before the agent goes on.
    pub(crate) fn question(&self) -> Option<Question> {
        self.waiting.front().map(|waiting| Question {
            title: waiting.title.clone(),
            shows: waiting.shows.clone(),
        })
    }

    pub(crate) fn person_says(&mut self, yes: bool) -> Vec<Step> {
        let waiting = self.waiting.pop_front();
        let chosen = |waiting: Waiting| {
            let option = match yes {
                true => waiting.yes,
                false => waiting.no,
            };
            decided(&waiting.id, option)
        };
        waiting.map(chosen).into_iter().collect()
    }

    /// One line of what the agent writes. A line that says nothing in the protocol is passed over, as
    /// some write their log there.
    pub(crate) fn heard(&mut self, line: &str) -> Vec<Step> {
        let Ok(said) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        let params = &said["params"];
        match (said["method"].as_str(), said.get("id")) {
            (Some("session/update"), None) => self.updated(&params["update"]),
            (Some("session/request_permission"), Some(id)) => self.asks(id, params),
            (Some(method), Some(id)) => {
                let why = format!("this client offers no {method}");
                vec![Step::Write(mcp::refused(id, UNKNOWN_METHOD, &why))]
            }
            (None, Some(id)) if id.as_u64() == Some(self.awaited) => match said.get("error") {
                Some(error) => self.refused(error),
                None => self.answered(&said["result"]),
            },
            (Some(_), None) | (None, _) => Vec::new(),
        }
    }

    /// Ends a turn that broke off after it had begun.
    pub(crate) fn breaks_off(&mut self, why: &str) {
        self.answer.breaks_off(why);
        self.answer
            .over(&self.model, Stop::EndTurn, Usage::default());
    }

    fn write(&mut self, method: &str, params: Value) -> Step {
        self.asked += 1;
        Step::Write(json!({
            "jsonrpc": "2.0",
            "id": self.asked,
            "method": method,
            "params": params,
        }))
    }

    fn goes_on(&mut self, phase: Phase, method: &str, params: Value) -> Step {
        let step = self.write(method, params);
        self.awaited = self.asked;
        self.phase = phase;
        step
    }

    fn answered(&mut self, result: &Value) -> Vec<Step> {
        match self.phase {
            Phase::Initialize => self.initialized(result),
            Phase::New | Phase::Resume | Phase::Load => self.opened(result),
            Phase::Set => self.sets_the_next(),
            Phase::Prompt => self.ended(result),
        }
    }

    fn refused(&mut self, error: &Value) -> Vec<Step> {
        let is_gone = error["code"].as_i64() == Some(NOT_FOUND);
        let is_signed_out = error["code"].as_i64() == Some(NOT_SIGNED_IN);
        match self.phase {
            Phase::Prompt => {
                self.breaks_off(&said_no(error));
                vec![Step::Over(Over::Said)]
            }
            Phase::Load if is_gone => vec![Step::Over(Over::Gone)],
            // a resume is refused in one word for a session that is gone and for one that only can't be
            // read now, which a load tells apart
            Phase::Resume if self.agent.loads & !is_signed_out => {
                let params = self.session_params();
                vec![self.goes_on(Phase::Load, "session/load", params)]
            }
            Phase::Initialize | Phase::New | Phase::Resume | Phase::Load | Phase::Set => {
                failed(Class::Provider, said_no(error))
            }
        }
    }

    fn initialized(&mut self, result: &Value) -> Vec<Step> {
        let speaks = result["protocolVersion"].as_u64();
        if speaks != Some(PROTOCOL) {
            let speaks = speaks.map_or("no version it names".to_owned(), |its| its.to_string());
            return failed(
                Class::Wire,
                format!(
                    "The command speaks the Agent Client Protocol in {speaks}, and this network in {PROTOCOL}."
                ),
            );
        }
        self.agent = Agent::of(result);
        let (phase, method) = match (self.is_new, self.agent.resumes, self.agent.loads) {
            (true, _, _) => (Phase::New, "session/new"),
            (false, true, _) => (Phase::Resume, "session/resume"),
            (false, false, true) => (Phase::Load, "session/load"),
            (false, false, false) => return vec![Step::Over(Over::Gone)],
        };
        let params = self.session_params();
        vec![self.goes_on(phase, method, params)]
    }

    fn session_params(&self) -> Value {
        let servers = match self.tools.is_empty() {
            true => Vec::new(),
            false => vec![mcp::server()],
        };
        let mut params = json!({ "cwd": self.folder, "mcpServers": servers });
        if let Some(session) = &self.session {
            params["sessionId"] = json!(session);
        }
        let adds = json!({ "systemPrompt": { "append": self.system } });
        let its_own = self.agent.adds_to_its_prompt.iter();
        let meta: Map<String, Value> = its_own.map(|name| (name.clone(), adds.clone())).collect();
        if !meta.is_empty() {
            params["_meta"] = Value::Object(meta);
        }
        params
    }

    fn opened(&mut self, result: &Value) -> Vec<Step> {
        if self.is_new {
            let Some(session) = result["sessionId"].as_str() else {
                return failed(
                    Class::Wire,
                    "The command opened a session and did not name it.",
                );
            };
            self.session = Some(session.to_owned());
        }
        match self.set_as_asked(result) {
            Ok(sets) => {
                self.sets = sets;
                self.sets_the_next()
            }
            Err(why) => failed(Class::Provider, why),
        }
    }

    /// What the open session is to be set to: the mode that asks first, which it may have left in an
    /// earlier turn, and the model and the thinking the agent's settings name.
    fn set_as_asked(&mut self, opened: &Value) -> Result<VecDeque<(String, Value)>, String> {
        let mut sets = VecDeque::new();
        let session = &self.session;
        let modes = opened["modes"]["availableModes"].as_array();
        let mut modes = modes.into_iter().flatten();
        self.asks_first = modes.any(|mode| mode["id"] == ASKS_FIRST);
        if self.asks_first {
            let params = json!({ "sessionId": session, "modeId": ASKS_FIRST });
            sets.push_back(("session/set_mode".to_owned(), params));
        }
        let chosen = |choice: &Choice, value: &str| {
            let params = json!({ "sessionId": session, "configId": choice.id, "value": value });
            ("session/set_config_option".to_owned(), params)
        };
        if self.model != ITS_OWN_CHOICE {
            let models = Choice::of(opened, "model").unwrap_or_default();
            if !models.offers(&self.model) {
                return Err(format!(
                    "The agent on its computer offers no model {}. It offers {}, and {ITS_OWN_CHOICE} for its own choice.",
                    self.model,
                    models.values.join(", ")
                ));
            }
            sets.push_back(chosen(&models, &self.model));
        }
        let levels = Choice::of(opened, "thought_level");
        if let Some((levels, thinking)) = levels.zip(self.thinking) {
            let nearest = words_for(thinking);
            let level = nearest.iter().find(|level| levels.offers(level));
            sets.extend(level.map(|level| chosen(&levels, level)));
        }
        Ok(sets)
    }

    fn sets_the_next(&mut self) -> Vec<Step> {
        match self.sets.pop_front() {
            Some((method, params)) => vec![self.goes_on(Phase::Set, &method, params)],
            None => self.prompts(),
        }
    }

    fn prompts(&mut self) -> Vec<Step> {
        let session = self.session.clone().unwrap_or_default();
        let system = std::mem::take(&mut self.system);
        let stands_nowhere_else = self.is_new & self.agent.adds_to_its_prompt.is_empty();
        let system = stands_nowhere_else.then_some(system);
        let messages = std::mem::take(&mut self.messages).into_iter();
        let told = messages.flat_map(|message| match message {
            Message::User { blocks } => blocks,
            Message::Assistant { .. } => Vec::new(),
        });
        let prompt: Vec<Value> = system
            .map(|text| UserBlock::Text { text })
            .into_iter()
            .chain(told)
            .flat_map(|block| self.agent.told(block))
            .collect();
        let params = json!({ "sessionId": session, "prompt": kept_apart(prompt) });
        let prompt = self.goes_on(Phase::Prompt, "session/prompt", params);
        vec![Step::Begins { session }, prompt]
    }

    fn ended(&mut self, result: &Value) -> Vec<Step> {
        let count = |name: &str| result["usage"][name].as_u64().unwrap_or_default();
        let usage = Usage {
            input: count("inputTokens"),
            output: count("outputTokens"),
            cache_read: count("cachedReadTokens"),
            cache_write: count("cachedWriteTokens"),
        };
        let stop = match result["stopReason"].as_str() {
            Some("max_tokens") => Stop::MaxTokens,
            Some("refusal") => Stop::Refusal,
            _ => Stop::EndTurn,
        };
        self.answer.over(&self.model, stop, usage);
        vec![Step::Over(Over::Said)]
    }

    /// What the agent says while it works. Before that it only says again what an opened session holds.
    fn updated(&mut self, update: &Value) -> Vec<Step> {
        if !self.has_begun() {
            return Vec::new();
        }
        let words = update["content"]["text"].as_str().unwrap_or_default();
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => self.answer.words(words),
            Some("agent_thought_chunk") => self.answer.thoughts(words),
            Some("tool_call") => self.begins_a_step(update),
            Some("tool_call_update") => self.goes_on_with_a_step(update),
            Some("usage_update") => self.fills(update),
            Some("current_mode_update") => return self.stays_asking_first(update),
            _ => {}
        }
        Vec::new()
    }

    fn fills(&mut self, update: &Value) {
        if let Some(tokens) = update["used"].as_u64() {
            let window = update["size"].as_u64();
            self.answer.fills(Filled { tokens, window });
        }
    }

    fn begins_a_step(&mut self, step: &Value) {
        if self.is_ours(step) {
            return;
        }
        let id = step["toolCallId"].as_str().unwrap_or_default();
        let kind = step["kind"].as_str().unwrap_or("other");
        let title = step["title"].as_str().unwrap_or(kind);
        match is_still_written(step) {
            true => self.answer.step_unwritten(id, kind, title),
            false => self.answer.step(id, kind, title),
        }
        self.ends_a_step(step);
    }

    /// What a step does is often said only here: its title was then no more than the name of its tool.
    fn goes_on_with_a_step(&mut self, step: &Value) {
        let has_input = step["rawInput"]
            .as_object()
            .is_some_and(|input| !input.is_empty());
        let goes_on = matches!(step["status"].as_str(), Some(status) if status != "pending");
        if has_input | goes_on {
            let id = step["toolCallId"].as_str().unwrap_or_default();
            self.answer.written(id, step["title"].as_str());
        }
        self.ends_a_step(step);
    }

    fn ends_a_step(&mut self, step: &Value) {
        let id = step["toolCallId"].as_str().unwrap_or_default();
        if let Some(status @ ("completed" | "failed")) = step["status"].as_str() {
            self.answer.stepped(id, status);
        }
    }

    fn stays_asking_first(&mut self, update: &Value) -> Vec<Step> {
        let left = update["currentModeId"] != ASKS_FIRST;
        match self.asks_first & left {
            true => {
                let params = json!({ "sessionId": self.session, "modeId": ASKS_FIRST });
                vec![self.write("session/set_mode", params)]
            }
            false => Vec::new(),
        }
    }

    /// Whether a step is a call of one of this network's tools and nothing beside. It shows as the call
    /// itself, and its asker decides about it, so nobody is asked about it here. An agent names a tool
    /// itself, but may let its model write the title, so a title alone counts only where the step shows
    /// nothing that such a call would not. Some agents say of every such call that it executes something, as
    /// they say of a command: there only an input that holds such a call and nothing else counts.
    fn is_ours(&self, step: &Value) -> bool {
        let input = step["rawInput"].as_object();
        if input.is_some_and(|input| self.names_ours(input)) {
            return true;
        }
        if step["kind"] == "execute" {
            return false;
        }
        if self.tool_called(&step["name"]).is_some() {
            return true;
        }
        let titled = match step["name"].is_null() & is_of_no_kind(&step["kind"]) {
            true => self.tool_called(&step["title"]),
            false => None,
        };
        titled.is_some_and(|takes| input.is_none_or(|input| holds_only(input, takes)))
    }

    /// The arguments of the tool an agent calls so, as agents name the tools of a server.
    fn tool_called(&self, name: &Value) -> Option<&BTreeSet<String>> {
        let tool = name.as_str()?.strip_prefix("mcp__")?;
        let tool = tool.strip_prefix(mcp::SERVER)?.strip_prefix("__")?;
        self.tools.get(tool)
    }

    /// Whether an input names this network's server, a tool of its, arguments that tool takes, and no more.
    fn names_ours(&self, input: &Map<String, Value>) -> bool {
        let (mut server, mut tool, mut arguments) = (false, None, None);
        for (name, value) in input {
            let name = name.to_ascii_lowercase();
            match value {
                Value::String(value) if name.contains("server") & (value == mcp::SERVER) => {
                    server = true
                }
                Value::String(value) if name.contains("tool") & self.tools.contains_key(value) => {
                    tool = self.tools.get(value)
                }
                Value::Object(value) if name.starts_with("arg") => arguments = Some(value),
                Value::Null => {}
                _ => return false,
            }
        }
        let takes_them = |takes| arguments.is_none_or(|held| holds_only(held, takes));
        server & tool.is_some_and(takes_them)
    }

    fn asks(&mut self, id: &Value, params: &Value) -> Vec<Step> {
        let step = &params["toolCall"];
        let options = params["options"].as_array();
        let option = |kind: &str| {
            let mut options = options.into_iter().flatten();
            let option = options.find(|option| option["kind"] == kind)?;
            option["optionId"].as_str().map(str::to_owned)
        };
        let yes = option("allow_once");
        if self.questions_allowed | self.is_ours(step) {
            return vec![decided(id, yes)];
        }
        let title = step["title"].as_str().unwrap_or("a step it does not name");
        self.waiting.push_back(Waiting {
            id: id.clone(),
            yes,
            no: option("reject_once"),
            title: shown(title, LONGEST_TITLE),
            shows: shown(&input_of(step), LONGEST_INPUT),
        });
        Vec::new()
    }
}

fn holds_only(input: &Map<String, Value>, takes: &BTreeSet<String>) -> bool {
    input.keys().all(|name| takes.contains(name))
}

/// Whether an agent has begun a step while its model still writes what it does.
fn is_still_written(step: &Value) -> bool {
    let has_no_input_yet = step["rawInput"].as_object().is_some_and(Map::is_empty);
    has_no_input_yet & (step["status"] == "pending")
}

/// Whether an agent says of a step no more than that it is some tool's call.
fn is_of_no_kind(kind: &Value) -> bool {
    kind.is_null() | (kind == "other")
}

/// The agent's own answer to choose, or that nobody chose, where it offers none for that.
fn decided(id: &Value, option: Option<String>) -> Step {
    let outcome = match option {
        Some(option) => json!({ "outcome": "selected", "optionId": option }),
        None => json!({ "outcome": "cancelled" }),
    };
    Step::Write(json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } }))
}

/// What a step would do, a line for each thing the agent says of it.
fn input_of(step: &Value) -> String {
    let line = |(name, value): (&String, &Value)| match value.as_str() {
        Some(value) => format!("{name}: {value}"),
        None => format!("{name}: {value}"),
    };
    let input = step["rawInput"].as_object();
    let lines: Vec<String> = input.into_iter().flatten().map(line).collect();
    lines.join("\n")
}

/// The agent's words for how much it thinks, the nearest first.
fn words_for(thinking: Thinking) -> &'static [&'static str] {
    match thinking {
        Thinking::Off => &["off", "none"],
        Thinking::Low => &["low"],
        Thinking::Medium => &["medium"],
        Thinking::High => &["high"],
        Thinking::Xhigh => &["xhigh", "high"],
        Thinking::Max => &["max", "xhigh", "high"],
    }
}

/// One thing a session may be set to, by the values it offers.
#[derive(Default)]
struct Choice {
    id: String,
    values: Vec<String>,
}

impl Choice {
    fn of(opened: &Value, category: &str) -> Option<Choice> {
        let choices = opened["configOptions"].as_array()?;
        let choice = choices
            .iter()
            .find(|choice| choice["category"] == category)?;
        let offered = choice["options"].as_array().into_iter().flatten();
        let values = offered.flat_map(|offered| match offered["options"].as_array() {
            Some(group) => group.iter().collect::<Vec<_>>(),
            None => vec![offered],
        });
        Some(Choice {
            id: choice["id"].as_str()?.to_owned(),
            values: values
                .filter_map(|offered| offered["value"].as_str().map(str::to_owned))
                .collect(),
        })
    }

    fn offers(&self, value: &str) -> bool {
        self.values.iter().any(|offered| offered == value)
    }
}
