//! One turn in the Agent Client Protocol, with no call to the computer in it: an agent's lines go in, and
//! what is to be done next comes out. A turn walks one road (`Phase`): the agent says what it can, the
//! session is opened again or anew, set as the settings ask, and told the messages, and then says until it
//! is over. Nothing here knows an agent's product: what one does its own way its adapter says, which is
//! asked before a line is heard (`Talk::asks`).
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use acp::{ITS_OWN_CHOICE, Question, SERVER};
use acp_adapter_trait::{Called, Hello, Opening, Step as Shown};
use model_wire::{
    Class, Failure, Filled, Message, Request, Stop, Thinking, Tool, Usage, UserBlock, on_a_line,
    result_of,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::plan::Tells;
use crate::said::{Answer, SignIns};
use crate::{kinds, mcp};

const PROTOCOL: u64 = 1;
pub(crate) const NOT_SIGNED_IN: i64 = -32000;
const NOT_FOUND: i64 = -32002;
pub(crate) const UNKNOWN_METHOD: i64 = -32601;
/// Each talk is a session of its own, and all of an agent's work in the one folder it writes.
pub(crate) const SIDE_BY_SIDE: &str = "Other talks of yours may be at work in this same folder right now. Read a file again right before you change it.";
/// What a product would show as a form reaches nobody here, and an answer in words does.
pub(crate) const ASKS_IN_WORDS: &str = "Nobody sees a form, a menu or a terminal of yours. To ask a person something, write the question with its options as your answer and end your turn there: their reply comes as the next message.";
/// Nobody can tell which of it still matters but the agent.
pub(crate) const NOBODY_HEARD: &str = "(Nobody here read what you wrote after your last answer: between that answer and this message no word of yours reaches anybody. Say again what of it still matters.)";
/// The update that holds words of the agent's.
const WORDS: &str = "agent_message_chunk";
const THOUGHTS: &str = "agent_thought_chunk";
const ASKS_FIRST: &str = "session/request_permission";
/// What the person asked about a step is shown in place of what it would do.
pub(crate) const STAYS_THERE: &str = "Its steps are hidden, so what exactly it would do stays on the computer it runs on. If what you asked of it doesn't tell you, say no: it goes on without this step, and you can ask it what it wanted to do.";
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
    /// Its answer is whole, or says what the agent refused it for. Its command can be asked again.
    Said,
    /// It had begun and could not go on, which its answer says, and neither can its command.
    BrokeOff,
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
pub(crate) struct Agent {
    resumes: bool,
    loads: bool,
    sees_pictures: bool,
    reads_files: bool,
    /// It takes words for its system prompt where the protocol has them.
    #[serde(default)]
    takes_system_words: bool,
    /// It hears more in the turn that goes on, by `_session/steering`.
    #[serde(default)]
    steers: bool,
    /// It tells how much of a plan is used, by the protocol's `quota`.
    #[serde(default)]
    tells_quota: bool,
}

/// What an adapter is asked before a line is heard.
#[derive(Debug, PartialEq)]
pub(crate) enum Asks {
    /// Whether it knows the agent, and how its session begins.
    Opens(Hello),
    /// Whether a step is a call of this network's tools.
    Calls(Shown),
}

/// What came of it. A line nobody was asked about is heard with `Nothing`.
#[derive(Debug, Default, PartialEq)]
pub(crate) enum Told {
    #[default]
    Nothing,
    /// The program that knows the agent.
    Opens(String, Opening),
    Calls(Called),
    /// A step of the agent's own.
    Own,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Waiting {
    id: Value,
    yes: Option<String>,
    no: Option<String>,
    #[serde(default)]
    kind: String,
    title: String,
    shows: String,
}

impl Waiting {
    fn hides(&mut self) {
        self.title = kinds::of(&self.kind).1.to_owned();
        self.shows = STAYS_THERE.to_owned();
    }
}

/// A call the agent goes on without, and what tells it from another once its result is there.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct UnderWay {
    pub(crate) call: String,
    tool: String,
    asked: String,
}

/// A result written to the agent, by an ask that has no answer yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Written {
    of: UnderWay,
    is_steered: bool,
}

/// What a turn is asked with, whatever the agent.
pub(crate) struct Asked {
    pub(crate) request: Request,
    pub(crate) folder: String,
    pub(crate) session: Option<String>,
    pub(crate) questions_allowed: bool,
    pub(crate) sign_ins: SignIns,
    /// Its asks are numbered on from here. A command hears more than one turn, and may answer what one
    /// asked that was taken back only in the next.
    pub(crate) asks_past: u64,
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
    /// The program that knows this agent. None: it runs as one nobody here knows.
    #[serde(default)]
    pub(crate) adapter: Option<String>,
    /// How the session begins, by its adapter.
    #[serde(default)]
    begins_with: Option<Value>,
    /// The mode in which the agent asks before a step, by its adapter, and once the session is open only
    /// where it offers that mode.
    #[serde(default)]
    asking_mode: Option<String>,
    /// The steps that are calls of this network's tools. What the agent asks about one may show less.
    #[serde(default)]
    ours: BTreeSet<String>,
    /// The number of the last ask of ours, and of the one the turn goes on from.
    asked: u64,
    awaited: u64,
    /// The prompts of this turn before the awaited one that have no answer yet.
    #[serde(default)]
    earlier: Vec<u64>,
    /// What was used by the answers to its earlier prompts, and how much of that by the turns before.
    #[serde(default)]
    used: Usage,
    #[serde(default)]
    used_before: Usage,
    /// Each of those answers holds what the ones before it told, by its adapter.
    #[serde(default)]
    sums_usage: bool,
    waiting: VecDeque<Waiting>,
    /// It hears a further prompt in the turn that goes on, by its adapter.
    #[serde(default)]
    takes_prompts_meanwhile: bool,
    /// The calls whose results are to be written to the agent once they are there.
    #[serde(default)]
    pub(crate) under_way: Vec<UnderWay>,
    /// The results written to it, by the ask that told each.
    #[serde(default)]
    written: BTreeMap<u64, Written>,
    /// The calls whose results it took in so. It has read them for sure only once its turn ends by itself.
    #[serde(default)]
    took_in: Vec<String>,
    /// Its prompts are answered, and only what its calls bring keeps the turn open.
    #[serde(default)]
    rests: bool,
    #[serde(default)]
    pub(crate) tells: Tells,
    /// The agent answered a prompt of this turn.
    #[serde(default)]
    pub(crate) is_answered: bool,
    /// The steps under way that are calls of this network's tools.
    #[serde(default)]
    calls: BTreeSet<String>,
    /// The kind of each step of its own under way. What it asks about one may not say it.
    #[serde(default)]
    kinds: BTreeMap<String, String>,
    /// What the agent said since it was asked to stop. None: it was not.
    #[serde(default)]
    since_the_stop: Option<Vec<Value>>,
    /// The turn goes on in a command that stayed open after the one before.
    #[serde(default)]
    stayed_open: bool,
    /// What the agent said before the turn began, in such a command.
    #[serde(skip)]
    meanwhile: Vec<Value>,
    /// Where the line that is heard now begins in what the command writes, and where the two did that a
    /// later turn goes on from (`stands_by`).
    #[serde(default)]
    line: u64,
    #[serde(default)]
    said_hello: Option<u64>,
    #[serde(default)]
    said_opened: Option<u64>,
}

/// What every agent is told of its client before anything else.
pub(crate) fn of_ourselves() -> Value {
    json!({
        "protocolVersion": PROTOCOL,
        "clientInfo": { "name": "ducktape", "version": env!("CARGO_PKG_VERSION") },
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false,
        },
    })
}

pub(crate) fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn failed(class: Class, why: impl Into<String>) -> Vec<Step> {
    vec![Step::Over(Over::Failed(Failure::new(class, why)))]
}

fn said_no(error: &Value, answer: &Answer) -> String {
    if error["code"].as_i64() == Some(NOT_SIGNED_IN) {
        return "The agent's sign-in on its computer is missing or has run out, so its owner has to sign in there again.".to_owned();
    }
    let message = error["message"].as_str().unwrap_or("it did not say why");
    match answer.quoted(message, LONGEST_REFUSAL) {
        Some(message) => format!("The agent on its computer refused: {message}"),
        None => format!(
            "The agent on its computer refused, with error {}. What it said of that stays there, since its steps are hidden.",
            error["code"].as_i64().unwrap_or_default()
        ),
    }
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
    pub(crate) fn of(initialized: &Value) -> Agent {
        let can = &initialized["agentCapabilities"];
        Agent {
            resumes: can["sessionCapabilities"]["resume"].is_object(),
            loads: is_true(&can["loadSession"]),
            sees_pictures: is_true(&can["promptCapabilities"]["image"]),
            reads_files: is_true(&can["promptCapabilities"]["embeddedContext"]),
            takes_system_words: can["sessionCapabilities"]["systemPrompt"].is_object(),
            steers: is_true(&initialized["_meta"]["steering"]["supported"]),
            tells_quota: can["quota"].is_object(),
        }
    }

    /// The method by which it opens a session again. None: it can't.
    pub(crate) fn reopens(&self) -> Option<&'static str> {
        match (self.resumes, self.loads) {
            (true, _) => Some("session/resume"),
            (false, true) => Some("session/load"),
            (false, false) => None,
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
            UserBlock::Kept { .. } => words("(A picture that can't be shown here.)"),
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
            sign_ins,
            asks_past,
        } = asked;
        let mut system = request.system;
        system.extend([SIDE_BY_SIDE, ASKS_IN_WORDS].map(str::to_owned));
        Talk {
            answer: Answer::without(sign_ins),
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
            adapter: None,
            begins_with: None,
            asking_mode: None,
            ours: BTreeSet::new(),
            asked: asks_past,
            awaited: 0,
            earlier: Vec::new(),
            used: Usage::default(),
            used_before: Usage::default(),
            sums_usage: false,
            waiting: VecDeque::new(),
            takes_prompts_meanwhile: false,
            under_way: Vec::new(),
            written: BTreeMap::new(),
            took_in: Vec::new(),
            rests: false,
            tells: Tells::default(),
            is_answered: false,
            calls: BTreeSet::new(),
            kinds: BTreeMap::new(),
            since_the_stop: None,
            stayed_open: false,
            meanwhile: Vec::new(),
            line: 0,
            said_hello: None,
            said_opened: None,
        }
    }

    pub(crate) fn begins(&mut self) -> Vec<Step> {
        vec![self.goes_on(Phase::Initialize, "initialize", of_ourselves())]
    }

    /// Has the turn go on in a command that stayed open. What it says from here on until the turn begins was
    /// said while nobody heard it.
    pub(crate) fn goes_on_in_an_open_one(&mut self, summed: Usage) {
        self.stayed_open = true;
        self.used = summed;
        self.used_before = summed;
    }

    /// What the next turn begins to count at.
    pub(crate) fn summed(&self) -> Usage {
        match self.sums_usage {
            true => self.used,
            false => Usage::default(),
        }
    }

    pub(crate) fn has_stayed_open(&self) -> bool {
        self.stayed_open
    }

    pub(crate) fn hears_at(&mut self, line: u64) {
        self.line = line;
    }

    /// Where the command said what it can and how the session stood as it was opened: the two lines another
    /// turn hears again (`awaits`) to go on in it. None: this turn did not hear them.
    pub(crate) fn stands_by(&self) -> Option<(u64, u64)> {
        self.said_hello.zip(self.said_opened)
    }

    /// Has a line that was the answer to an ask of an earlier turn be one to this.
    pub(crate) fn awaits(&mut self, said: &Value) {
        self.awaited = said["id"].as_u64().unwrap_or_default();
    }

    /// What its steps hold stays on this computer from here on, until the turn is over.
    pub(crate) fn hides(&mut self) {
        self.answer.hides();
        self.waiting.iter_mut().for_each(Waiting::hides);
    }

    pub(crate) fn has_begun(&self) -> bool {
        self.phase == Phase::Prompt
    }

    /// Whether the agent may be asked to stop. It is at work and between two steps, nobody can have read a
    /// word of the answer it writes, and it did something already or is about to begin that answer.
    pub(crate) fn may_stop(&self) -> bool {
        let is_at_work = self.has_begun() & !self.rests & !self.is_stopping();
        let is_between_steps = self.calls.is_empty() & self.answer.is_between_steps();
        let is_past_its_beginning = self.answer.has_worked() | self.answer.is_about_to_write();
        is_at_work & is_between_steps & self.waiting.is_empty() & is_past_its_beginning
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.since_the_stop.is_some()
    }

    /// Asks the agent to stop. It answers its prompts all the same, with what they used until then.
    pub(crate) fn stops(&mut self) -> Vec<Step> {
        self.since_the_stop = Some(Vec::new());
        let params = json!({ "sessionId": self.session });
        let stop = json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": params });
        vec![Step::Write(stop)]
    }

    /// What a person is to answer before the agent goes on.
    pub(crate) fn question(&self) -> Option<Question> {
        self.waiting.front().map(|waiting| Question {
            title: waiting.title.clone(),
            shows: waiting.shows.clone(),
        })
    }

    /// Where a run goes on from what was kept. That holds nothing of a plan, so the agent says it anew.
    pub(crate) fn person_says(&mut self, yes: bool) -> Vec<Step> {
        let waiting = self.waiting.pop_front();
        let chosen = |waiting: Waiting| {
            let option = match yes {
                true => waiting.yes,
                false => waiting.no,
            };
            Step::Write(decided(&waiting.id, option))
        };
        let decided = waiting.map(chosen);
        decided.into_iter().chain(self.asks_quota()).collect()
    }

    fn asks_quota(&mut self) -> Option<Step> {
        self.agent.tells_quota.then(|| {
            let step = self.write("quota/status", json!({}));
            let asked = self.asked;
            self.tells = Tells::Quota { asked, said: None };
            step
        })
    }

    /// What an adapter is to be asked before a line is heard: how the session begins, once the agent said
    /// what it is, and then of each step that begins or is asked about whether it is a call of a tool of ours.
    pub(crate) fn asks(&self, said: &Value) -> Option<Asks> {
        let json = |value: &Value| serde_json::to_vec(value).expect("a JSON value is written");
        let answers = said.get("method").is_none() & (said["id"].as_u64() == Some(self.awaited));
        if (self.phase == Phase::Initialize) & answers {
            let initialized = said.get("result")?;
            return Some(Asks::Opens(Hello {
                initialized: json(initialized),
                system: self.system.clone(),
            }));
        }
        if self.adapter.is_none() | !self.has_begun() {
            return None;
        }
        let params = &said["params"];
        let step = match said["method"].as_str()? {
            "session/update" if params["update"]["sessionUpdate"] == "tool_call" => {
                &params["update"]
            }
            ASKS_FIRST if !self.questions_allowed => &params["toolCall"],
            _ => return None,
        };
        // what shows an input is read by it, whatever its beginning was
        let is_known = self.ours.contains(id_of(step)) & step["rawInput"].is_null();
        (!is_known).then(|| {
            Asks::Calls(Shown {
                server: SERVER.to_owned(),
                step: json(step),
            })
        })
    }

    /// One line of what the agent writes, and what its adapter said of it where it was asked.
    pub(crate) fn heard(&mut self, said: &Value, told: Told) -> Vec<Step> {
        if self.tells.hears(said) {
            return Vec::new();
        }
        let params = &said["params"];
        let step = params.get("toolCall").unwrap_or(&params["update"]);
        match told {
            Told::Nothing => {}
            Told::Opens(program, opening) => {
                let Opening {
                    asks_first,
                    meta,
                    takes_prompts_meanwhile,
                    asks_left,
                    sums_usage,
                } = opening;
                self.adapter = Some(program);
                self.asking_mode = asks_first;
                self.begins_with = meta.and_then(|meta| serde_json::from_slice(&meta).ok());
                self.takes_prompts_meanwhile = takes_prompts_meanwhile.0;
                self.sums_usage = sums_usage.0;
                self.tells = asks_left.0.map_or(Tells::Nothing, Tells::Asked);
            }
            Told::Calls(called) if self.has(&called) & !id_of(step).is_empty() => {
                self.ours.insert(id_of(step).to_owned());
            }
            Told::Calls(_) | Told::Own => {
                self.ours.remove(id_of(step));
            }
        }
        match (said["method"].as_str(), said.get("id")) {
            (Some("session/update"), None) => self.updated(&params["update"]),
            (Some(ASKS_FIRST), Some(id)) if self.has_begun() => self.is_asked(id, params),
            (Some(_), Some(_)) => {
                let answer = between_turns(said, self.questions_allowed);
                answer.map(Step::Write).into_iter().collect()
            }
            (None, Some(id)) => match id.as_u64() {
                Some(id) => self.came_back(id, said),
                None => Vec::new(),
            },
            (_, None) => Vec::new(),
        }
    }

    /// The answer to an ask of ours. A turn goes on until each of its prompts has one.
    fn came_back(&mut self, id: u64, said: &Value) -> Vec<Step> {
        let error = said.get("error");
        let result = &said["result"];
        if let Some(written) = self.written.remove(&id) {
            self.answered_for(written, result, error.is_none());
        }
        if let Some(at) = self.earlier.iter().position(|earlier| *earlier == id) {
            self.earlier.remove(at);
            self.uses(result);
            return Vec::new();
        }
        if id != self.awaited {
            return Vec::new();
        }
        if let Some(earlier) = self.earlier.pop() {
            self.awaited = earlier;
            self.uses(result);
            return Vec::new();
        }
        match error {
            Some(error) => self.refused(error),
            None => self.answered(result),
        }
    }

    /// What the agent said to a result written to it. One it did not take is written again once it rests,
    /// and it is told no other before that.
    fn answered_for(&mut self, written: Written, result: &Value, is_no_error: bool) {
        let Written { of, is_steered } = written;
        let took_it_in = match is_steered {
            true => result["outcome"] == "injected",
            false => is_no_error,
        };
        if took_it_in {
            self.took_in.push(of.call);
            return;
        }
        self.under_way.push(of);
        match is_steered {
            true => self.agent.steers = false,
            false => self.takes_prompts_meanwhile = false,
        }
    }

    /// The agent was told that a call goes on.
    pub(crate) fn goes_on_without(&mut self, call: String, tool: String, input: &str) {
        let asked = on_a_line(&self.answer.sign_ins.masked(input));
        self.under_way.push(UnderWay {
            call: call.clone(),
            tool,
            asked,
        });
        self.answer.goes_on_without(call);
    }

    /// The calls the agent goes on without and that it has not surely had the result of.
    pub(crate) fn goes_on_without_these(&self) -> impl Iterator<Item = &String> {
        let written = self.written.values().map(|written| &written.of);
        let under_way = self.under_way.iter().chain(written);
        under_way.map(|under_way| &under_way.call)
    }

    /// Whether what came of a call may be written to the agent now. One that rests hears it as any message.
    /// One that works does where it hears more meanwhile, and not while it writes words, which it may break
    /// off for it, or while a person is asked.
    pub(crate) fn may_hear(&self, call: &str) -> bool {
        let is_out = self.under_way.iter().any(|one| one.call == call);
        let hears_meanwhile = self.agent.steers | self.takes_prompts_meanwhile;
        let is_free = !self.answer.is_writing() & self.waiting.is_empty() & !self.is_stopping();
        is_out & (self.rests | (hears_meanwhile & is_free))
    }

    /// Whether the agent has nothing left to say, and only what its calls bring keeps the turn open.
    pub(crate) fn rests(&self) -> bool {
        self.rests
    }

    pub(crate) fn ends(&mut self) -> Vec<Step> {
        self.is_over(Stop::EndTurn)
    }

    /// Writes to the agent what came of a call it goes on without. None: that can't be read here, and is
    /// told with the next message.
    pub(crate) fn tells(&mut self, call: &str, result: Option<UserBlock>) -> Vec<Step> {
        let at = self.under_way.iter().position(|one| one.call == call);
        let under_way = at.map(|at| self.under_way.remove(at));
        let Some((under_way, result)) = under_way.zip(result) else {
            return Vec::new();
        };
        let UserBlock::Result {
            failed, content, ..
        } = result
        else {
            return Vec::new();
        };
        let UnderWay { call, tool, asked } = &under_way;
        let text = result_of(call, tool, asked, failed);
        let content = content.into_iter().map(UserBlock::from);
        let told = [UserBlock::Text { text }].into_iter().chain(content);
        let prompt: Vec<Value> = told.flat_map(|block| self.agent.told(block)).collect();
        let mut params = json!({ "sessionId": self.session, "prompt": kept_apart(prompt) });
        let is_steered = self.agent.steers & !self.rests;
        let step = match is_steered {
            true => {
                params["_meta"] = json!({ "steering": { "idleBehavior": "promptRequired" } });
                self.write("_session/steering", params)
            }
            false => {
                if !self.rests {
                    self.earlier.push(self.awaited);
                }
                self.rests = false;
                self.goes_on(Phase::Prompt, "session/prompt", params)
            }
        };
        let written = Written {
            of: under_way,
            is_steered,
        };
        self.written.insert(self.asked, written);
        vec![step]
    }

    /// Ends a turn that broke off after it had begun. One that was to stop only stopped, however it did.
    pub(crate) fn breaks_off(&mut self, why: &str) {
        if self.is_stopping() {
            return self.has_stopped();
        }
        self.answer.breaks_off(why);
        let used = self.its_usage();
        self.answer.over(&self.model, Stop::EndTurn, used);
    }

    fn write(&mut self, method: &str, params: Value) -> Step {
        self.asked += 1;
        Step::Write(request(self.asked, method, params))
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
                self.breaks_off(&said_no(error, &self.answer));
                // An agent that says no lives on, and so may what it started. A sign-in that is made again
                // is surely read only by a new command, and one that lost the session has it no more.
                let over = match is_gone | is_signed_out {
                    true => Over::BrokeOff,
                    false => Over::Said,
                };
                vec![Step::Over(over)]
            }
            Phase::Load if is_gone => vec![Step::Over(Over::Gone)],
            // a resume is refused in one word for a session that is gone and for one that only can't be
            // read now, which a load tells apart
            Phase::Resume if self.agent.loads & !is_signed_out => {
                let params = self.session_params();
                vec![self.goes_on(Phase::Load, "session/load", params)]
            }
            Phase::Initialize | Phase::New | Phase::Resume | Phase::Load | Phase::Set => {
                failed(Class::Provider, said_no(error, &self.answer))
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
        self.said_hello = Some(self.line);
        if self.stayed_open {
            self.phase = Phase::Resume;
            return self.asks_quota().into_iter().collect();
        }
        let (phase, method) = match (self.is_new, self.agent.reopens()) {
            (true, _) => (Phase::New, "session/new"),
            (false, Some(method)) if self.agent.resumes => (Phase::Resume, method),
            (false, Some(method)) => (Phase::Load, method),
            (false, None) => return vec![Step::Over(Over::Gone)],
        };
        let quota = self.asks_quota();
        let params = self.session_params();
        let opens = self.goes_on(phase, method, params);
        quota.into_iter().chain([opens]).collect()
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
        if self.agent.takes_system_words {
            let words = json!([{ "type": "text", "text": self.system }]);
            params["systemPrompt"] = json!({ "mode": "append", "content": words });
        }
        if let Some(meta) = &self.begins_with {
            params["_meta"] = meta.clone();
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
        self.said_opened = Some(self.line);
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
        self.asking_mode = self
            .asking_mode
            .take()
            .filter(|asking| modes.any(|mode| mode["id"] == asking.as_str()));
        if let Some(asking) = &self.asking_mode {
            let params = json!({ "sessionId": session, "modeId": asking });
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
        let has_a_place = self.agent.takes_system_words | self.begins_with.take().is_some();
        let stands_nowhere_else = self.is_new & !has_a_place;
        let system = stands_nowhere_else.then_some(system);
        let was_unheard = self.tells_what_it_did_meanwhile();
        let unheard = was_unheard.then(|| NOBODY_HEARD.to_owned());
        let messages = std::mem::take(&mut self.messages).into_iter();
        let told = messages.flat_map(|message| match message {
            Message::User { blocks } => blocks,
            Message::Assistant { .. } => Vec::new(),
        });
        let ahead = system.into_iter().chain(unheard);
        let prompt: Vec<Value> = ahead
            .map(|text| UserBlock::Text { text })
            .chain(told)
            .flat_map(|block| self.agent.told(block))
            .collect();
        let params = json!({ "sessionId": session, "prompt": kept_apart(prompt) });
        let prompt = self.goes_on(Phase::Prompt, "session/prompt", params);
        vec![Step::Begins { session }, prompt]
    }

    /// Shows what the agent did while no turn was open, and says whether it wrote words then. They answer
    /// nothing, so they show as thoughts.
    fn tells_what_it_did_meanwhile(&mut self) -> bool {
        let mut has_written = false;
        let mut of = Value::Null;
        for mut update in std::mem::take(&mut self.meanwhile) {
            if update["messageId"] != of {
                self.answer.close();
                of = update["messageId"].clone();
            }
            if update["sessionUpdate"] == WORDS {
                has_written = true;
                update["sessionUpdate"] = json!(THOUGHTS);
            }
            self.takes_in(&update);
        }
        self.answer.begins_to_answer();
        has_written
    }

    /// What this turn used.
    fn its_usage(&self) -> Usage {
        let Usage {
            input,
            output,
            cache_read,
            cache_write,
        } = self.used_before;
        Usage {
            input: self.used.input.saturating_sub(input),
            output: self.used.output.saturating_sub(output),
            cache_read: self.used.cache_read.saturating_sub(cache_read),
            cache_write: self.used.cache_write.saturating_sub(cache_write),
        }
    }

    fn uses(&mut self, result: &Value) {
        let sums_usage = self.sums_usage;
        let count = |held: &mut u64, name: &str| match result["usage"][name].as_u64() {
            Some(sum) if sums_usage => *held = sum,
            Some(more) => *held += more,
            None => {}
        };
        count(&mut self.used.input, "inputTokens");
        count(&mut self.used.output, "outputTokens");
        count(&mut self.used.cache_read, "cachedReadTokens");
        count(&mut self.used.cache_write, "cachedWriteTokens");
    }

    /// Its last prompt is answered. An agent that is done and still waits for what a call brings rests.
    fn ended(&mut self, result: &Value) -> Vec<Step> {
        self.uses(result);
        self.is_answered = true;
        if self.is_stopping() & (result["stopReason"] == "cancelled") {
            self.has_stopped();
            return vec![Step::Over(Over::Said)];
        }
        self.takes_in_what_came_since(|_| true);
        let stop = match result["stopReason"].as_str() {
            Some("max_tokens") => Stop::MaxTokens,
            Some("refusal") => Stop::Refusal,
            _ => Stop::EndTurn,
        };
        let waits = self.goes_on_without_these().next().is_some();
        self.rests = waits & (stop == Stop::EndTurn);
        match self.rests {
            true => {
                self.has_heard();
                self.answer.ends_a_message();
                Vec::new()
            }
            false => self.is_over(stop),
        }
    }

    /// The agent stopped as it was asked to. Words it said since are about that and no answer. What came of
    /// its calls it may not have read, so nothing says that it did.
    fn has_stopped(&mut self) {
        self.takes_in_what_came_since(|update| update["sessionUpdate"] != WORDS);
        let used = self.its_usage();
        self.answer.over(&self.model, Stop::ToolUse, used);
    }

    fn takes_in_what_came_since(&mut self, heeds: impl Fn(&Value) -> bool) {
        let since = self.since_the_stop.take().unwrap_or_default();
        for update in since.iter().filter(|update| heeds(update)) {
            self.takes_in(update);
        }
    }

    /// It ended by itself, so it has read what it took in.
    fn has_heard(&mut self) {
        self.answer.close();
        for call in std::mem::take(&mut self.took_in) {
            self.answer.had(call);
        }
    }

    fn is_over(&mut self, stop: Stop) -> Vec<Step> {
        self.has_heard();
        let used = self.its_usage();
        self.answer.over(&self.model, stop, used);
        vec![Step::Over(Over::Said)]
    }

    /// What the agent says while it works. Before that it only says again what an opened session holds, but
    /// where it stayed open, and once it was asked to stop, how it ends says what it was.
    fn updated(&mut self, update: &Value) -> Vec<Step> {
        if !self.has_begun() {
            if self.stayed_open {
                self.meanwhile.push(update.clone());
            }
            return Vec::new();
        }
        if update["sessionUpdate"] == "current_mode_update" {
            return self.stays_asking_first(update);
        }
        match &mut self.since_the_stop {
            Some(since) => since.push(update.clone()),
            None => self.takes_in(update),
        }
        Vec::new()
    }

    fn takes_in(&mut self, update: &Value) {
        let words = update["content"]["text"].as_str().unwrap_or_default();
        match update["sessionUpdate"].as_str() {
            Some(WORDS) => {
                self.answer.words_of(update["messageId"].as_str(), words);
            }
            Some(THOUGHTS) => self.answer.thoughts(words),
            Some("tool_call") => self.begins_a_step(update),
            Some("tool_call_update") => self.goes_on_with_a_step(update),
            Some("usage_update") => self.fills(update),
            _ => {}
        }
    }

    fn fills(&mut self, update: &Value) {
        if let Some(tokens) = update["used"].as_u64() {
            let window = update["size"].as_u64();
            self.answer.fills(Filled { tokens, window });
        }
    }

    /// A call of one of this network's tools shows as the call itself.
    fn begins_a_step(&mut self, step: &Value) {
        let id = id_of(step);
        if self.ours.contains(id) {
            self.calls.insert(id.to_owned());
            return self.ends_a_step(step);
        }
        let kind = step["kind"].as_str().unwrap_or("other");
        let title = step["title"].as_str().unwrap_or(kind);
        let (its_kind, _) = kinds::of(kind);
        self.kinds.insert(id.to_owned(), its_kind.to_owned());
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
            let id = id_of(step);
            self.answer.written(id, step["title"].as_str());
        }
        self.ends_a_step(step);
    }

    fn ends_a_step(&mut self, step: &Value) {
        let id = id_of(step);
        if let Some(status @ ("completed" | "failed")) = step["status"].as_str() {
            self.calls.remove(id);
            self.kinds.remove(id);
            self.answer.stepped(id, status);
        }
    }

    fn stays_asking_first(&mut self, update: &Value) -> Vec<Step> {
        match &self.asking_mode {
            Some(asking) if update["currentModeId"] != asking.as_str() => {
                let params = json!({ "sessionId": self.session, "modeId": asking });
                vec![self.write("session/set_mode", params)]
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// Whether a call an adapter read is one of a tool this agent has, with arguments it takes. Its asker
    /// decides about such a call, so nobody is asked about it here.
    fn has(&self, called: &Called) -> bool {
        let Some(takes) = self.tools.get(&called.tool) else {
            return false;
        };
        let Some(arguments) = &called.arguments else {
            return true;
        };
        let arguments = serde_json::from_slice::<Map<String, Value>>(arguments);
        arguments.is_ok_and(|held| held.keys().all(|name| takes.contains(name)))
    }

    /// Several ways to say yes are a choice, which no yes of a person names: the agent is told no, and asks
    /// in words (`ASKS_IN_WORDS`).
    fn is_asked(&mut self, id: &Value, params: &Value) -> Vec<Step> {
        if self.is_stopping() {
            return vec![Step::Write(decided(id, None))];
        }
        let step = &params["toolCall"];
        let Offered {
            yes,
            no,
            is_a_choice,
        } = Offered::of(params);
        if is_a_choice {
            return vec![Step::Write(decided(id, no))];
        }
        if self.questions_allowed | self.ours.contains(id_of(step)) {
            return vec![Step::Write(decided(id, yes))];
        }
        let title = step["title"].as_str().unwrap_or("a step it does not name");
        let of_the_step = self.kinds.get(id_of(step)).map(String::as_str);
        let kind = step["kind"].as_str().or(of_the_step).unwrap_or_default();
        let mut waiting = Waiting {
            id: id.clone(),
            yes,
            no,
            kind: kinds::of(kind).0.to_owned(),
            title: self.answer.sign_ins.shown(title, LONGEST_TITLE),
            shows: self.answer.sign_ins.shown(&input_of(step), LONGEST_INPUT),
        };
        if self.answer.hides {
            waiting.hides();
        }
        self.waiting.push_back(waiting);
        Vec::new()
    }
}

fn id_of(step: &Value) -> &str {
    step["toolCallId"].as_str().unwrap_or_default()
}

/// Whether an agent has begun a step while its model still writes what it does.
fn is_still_written(step: &Value) -> bool {
    let has_no_input_yet = step["rawInput"].as_object().is_some_and(Map::is_empty);
    has_no_input_yet & (step["status"] == "pending")
}

/// The agent's own answers to choose from.
struct Offered {
    yes: Option<String>,
    no: Option<String>,
    /// It offers more than one way to say yes.
    is_a_choice: bool,
}

impl Offered {
    fn of(params: &Value) -> Offered {
        let offered = params["options"].as_array();
        let options = |kind: &'static str| {
            let of_that_kind = offered
                .into_iter()
                .flatten()
                .filter(move |option| option["kind"] == kind);
            of_that_kind.map(|option| option["optionId"].as_str().map(str::to_owned))
        };
        Offered {
            yes: options("allow_once").next().flatten(),
            no: options("reject_once").next().flatten(),
            is_a_choice: options("allow_once").count() > 1,
        }
    }
}

pub(crate) fn asks_first(said: &Value) -> bool {
    said["method"] == ASKS_FIRST
}

/// What an agent is answered that asks something while no turn of its talk is open. Nobody is there to be
/// asked about a step then: it is taken where its person allowed all of them, and given up where not.
pub(crate) fn between_turns(said: &Value, questions_allowed: bool) -> Option<Value> {
    let (method, id) = said["method"].as_str().zip(said.get("id"))?;
    if method != ASKS_FIRST {
        let why = format!("this client offers no {method}");
        return Some(mcp::refused(id, UNKNOWN_METHOD, &why));
    }
    let Offered {
        yes, is_a_choice, ..
    } = Offered::of(&said["params"]);
    Some(decided(
        id,
        yes.filter(|_| questions_allowed & !is_a_choice),
    ))
}

/// The agent's own answer to choose, or that nobody chose, where it offers none for that.
fn decided(id: &Value, option: Option<String>) -> Value {
    let outcome = match option {
        Some(option) => json!({ "outcome": "selected", "optionId": option }),
        None => json!({ "outcome": "cancelled" }),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": { "outcome": outcome } })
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
