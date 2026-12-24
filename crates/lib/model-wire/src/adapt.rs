//! The adapter as pure steps: a harness-wire ask spelled in a provider's wire, a turn's streamed
//! events folded back into harness-wire events, a summary's read to its outcome, and a whole answer
//! read back. No I/O: the caller sends what `spell` answers and hands the answer to these steps.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::anthropic::{self, Ask as AnthropicAsk};
use crate::sign_in::{OFFERINGS, Offering};
use crate::{
    Block, Class, Event, Failure, Message, Model, Offered, Request, Stop, Summarized, SummaryEvent,
    Usage, UserBlock, codex, google, interactions,
};

pub const SUMMARIZE: &str = "Summarize this conversation so far for yourself, to continue it from the summary alone: what was asked, what was decided and done, what is open, and every detail the rest of the work needs. Answer with the summary only.";
pub const CLAUDE_AGENT_IDENTITY: &str =
    "You are a Claude agent, built on Anthropic's Claude Agent SDK.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credential {
    Key,
    Login,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Anthropic,
    Codex,
    Google,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Anthropic, Provider::Codex, Provider::Google];

    pub fn named(word: &str) -> Option<Provider> {
        match word {
            anthropic::PROVIDER => Some(Provider::Anthropic),
            codex::PROVIDER => Some(Provider::Codex),
            google::PROVIDER => Some(Provider::Google),
            _ => None,
        }
    }

    pub fn serving(base: &str) -> Option<Provider> {
        let host = host_of(base)?;
        let calls = |offering: &&Offering| {
            let bases = offering.ways.iter().map(|way| host_of(way.base));
            bases.into_iter().any(|offered| offered == Some(host))
        };
        OFFERINGS
            .iter()
            .find(calls)
            .map(|offering| offering.provider)
    }

    pub fn hosts() -> Vec<&'static str> {
        let ways = OFFERINGS.iter().flat_map(|offering| offering.ways);
        let mut hosts: Vec<&'static str> = ways.filter_map(|way| host_of(way.base)).collect();
        hosts.dedup();
        hosts
    }

    pub fn word(self) -> &'static str {
        match self {
            Provider::Anthropic => anthropic::PROVIDER,
            Provider::Codex => codex::PROVIDER,
            Provider::Google => google::PROVIDER,
        }
    }

    pub fn default_image_model(self) -> Option<&'static str> {
        match self {
            Provider::Codex => Some(codex::DEFAULT_IMAGE_MODEL),
            Provider::Google => Some(google::DEFAULT_IMAGE_MODEL),
            Provider::Anthropic => None,
        }
    }

    pub fn draws_with(self, credential: Credential) -> bool {
        match (self, credential) {
            (Provider::Codex, Credential::Key | Credential::Login) => true,
            (Provider::Google, Credential::Key) => true,
            (Provider::Google, Credential::Login) => false,
            (Provider::Anthropic, _) => false,
        }
    }

    pub fn draws_images(self) -> bool {
        self.draws_with(Credential::Key) || self.draws_with(Credential::Login)
    }
}

fn host_of(base: &str) -> Option<&str> {
    base.strip_prefix("https://")?.split('/').next()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    Turn,
    Summary,
    Model { name: String },
    Models,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub streams: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spelled {
    pub head: Head,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Folding {
    Anthropic(anthropic::Fold),
    Codex(codex::Fold),
    Google(google::Fold),
    Interactions(interactions::Fold),
}

impl Folding {
    pub fn new(provider: Provider, credential: Credential, model: &str) -> Folding {
        match (provider, credential) {
            (Provider::Anthropic, _) => Folding::Anthropic(anthropic::Fold::new(model)),
            (Provider::Codex, _) => Folding::Codex(codex::Fold::new(model)),
            (Provider::Google, Credential::Key) => Folding::Google(google::Fold::new(model)),
            (Provider::Google, Credential::Login) => {
                Folding::Interactions(interactions::Fold::new(model))
            }
        }
    }

    pub fn event(&mut self, data: &str) -> Vec<Event> {
        let mut events = match self {
            Folding::Anthropic(fold) => fold.event(data),
            Folding::Codex(fold) => fold.event(data),
            Folding::Google(fold) => fold.event(data),
            Folding::Interactions(fold) => fold.event(data),
        };
        events.retain(|event| !event.says_nothing());
        events
    }

    pub fn end(&mut self) -> Option<Event> {
        match self {
            Folding::Anthropic(fold) => fold.end(),
            Folding::Codex(fold) => fold.end(),
            Folding::Google(fold) => fold.end(),
            Folding::Interactions(fold) => fold.end(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Summarizing {
    Anthropic(anthropic::Gather),
    Codex(codex::Fold),
    Google(google::Fold),
    Interactions(interactions::Fold),
}

impl Summarizing {
    pub fn new(provider: Provider, credential: Credential, model: &str) -> Summarizing {
        match (provider, credential) {
            (Provider::Anthropic, _) => Summarizing::Anthropic(anthropic::Gather::new(model)),
            (Provider::Codex, _) => Summarizing::Codex(codex::Fold::new(model)),
            (Provider::Google, Credential::Key) => Summarizing::Google(google::Fold::new(model)),
            (Provider::Google, Credential::Login) => {
                Summarizing::Interactions(interactions::Fold::new(model))
            }
        }
    }

    pub fn event(&mut self, data: &str) -> Option<Result<Summarized, Failure>> {
        match self {
            Summarizing::Anthropic(gather) => gather.event(data),
            Summarizing::Codex(fold) => {
                let ended = fold.event(data).into_iter().find(Event::ends)?;
                Some(summary_of(Some(ended), fold.reported_usage()))
            }
            Summarizing::Interactions(fold) => {
                let ended = fold.event(data).into_iter().find(Event::ends)?;
                Some(summary_of(Some(ended), fold.reported_usage()))
            }
            Summarizing::Google(fold) => {
                let ended = fold.event(data).into_iter().find(Event::ends)?;
                Some(summary_of(Some(ended), fold.reported_usage()))
            }
        }
    }

    pub fn end(&mut self) -> Result<Summarized, Failure> {
        match self {
            Summarizing::Anthropic(gather) => Err(gather.end()),
            Summarizing::Codex(fold) => summary_of(fold.end(), fold.reported_usage()),
            Summarizing::Google(fold) => summary_of(fold.end(), fold.reported_usage()),
            Summarizing::Interactions(fold) => summary_of(fold.end(), fold.reported_usage()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub status: u16,
    pub body: Vec<u8>,
}

pub fn head(
    provider: Provider,
    credential: Credential,
    ask: &Ask,
    request: &Request,
    sealed: bool,
) -> Result<Head, Failure> {
    let posted = |target: &str, headers, streams| Head {
        method: "POST".to_owned(),
        target: target.to_owned(),
        headers,
        streams,
    };
    let head = match (provider, ask) {
        (Provider::Anthropic, Ask::Turn | Ask::Summary) => {
            let mut headers = anthropic::model_headers();
            headers.push(("content-type".to_owned(), "application/json".to_owned()));
            let compacts = *ask == Ask::Summary || sealed;
            if compacts {
                let beta = anthropic::COMPACTION_BETA.to_owned();
                headers.push(("anthropic-beta".to_owned(), beta));
            }
            posted(anthropic::MESSAGES, headers, true)
        }
        (Provider::Codex, Ask::Turn | Ask::Summary) => {
            posted(codex::RESPONSES, codex::headers(request), true)
        }
        (Provider::Google, Ask::Turn | Ask::Summary) if credential == Credential::Login => {
            posted(interactions::TURN, interactions::headers(), true)
        }
        (Provider::Google, Ask::Turn | Ask::Summary) => {
            posted(&google::turn_path(&request.model), google::headers(), true)
        }
        (Provider::Google, Ask::Model { name }) => Head {
            method: "GET".to_owned(),
            target: google::model_path(name),
            headers: Vec::new(),
            streams: false,
        },
        (Provider::Google, Ask::Models) => Head {
            method: "GET".to_owned(),
            target: google::LISTED.to_owned(),
            headers: Vec::new(),
            streams: false,
        },
        (Provider::Anthropic, Ask::Model { name }) => Head {
            method: "GET".to_owned(),
            target: anthropic::model_path(name),
            headers: anthropic::model_headers(),
            streams: false,
        },
        (Provider::Codex, Ask::Model { .. }) => {
            return Err(Failure::new(
                Class::Wire,
                "openai answers models without asking",
            ));
        }
        (Provider::Anthropic, Ask::Models) => Head {
            method: "GET".to_owned(),
            target: anthropic::LISTED.to_owned(),
            headers: anthropic::model_headers(),
            streams: false,
        },
        (Provider::Codex, Ask::Models) => Head {
            method: "GET".to_owned(),
            target: codex::listed(),
            headers: codex::client_version_headers(),
            streams: false,
        },
    };
    Ok(head)
}

pub fn body(
    provider: Provider,
    ask: &Ask,
    request: &Request,
    credential: Credential,
) -> Result<Vec<u8>, Failure> {
    let body = match (provider, ask) {
        (Provider::Anthropic, Ask::Turn) => {
            signed(anthropic::body(request, AnthropicAsk::Turn), credential)
        }
        (Provider::Anthropic, Ask::Summary) => {
            unblank(request)?;
            signed(anthropic::body(request, AnthropicAsk::Summary), credential)
        }
        (Provider::Codex, Ask::Turn) => codex::body(request),
        (Provider::Codex, Ask::Summary) => codex::body(&summary_turn(request)?),
        (Provider::Google, Ask::Turn) if credential == Credential::Login => {
            interactions::body(request)?
        }
        (Provider::Google, Ask::Summary) if credential == Credential::Login => {
            interactions::body(&summary_turn(request)?)?
        }
        (Provider::Google, Ask::Turn) => google::body(request),
        (Provider::Google, Ask::Summary) => google::body(&summary_turn(request)?),
        (_, Ask::Model { .. } | Ask::Models) => return Ok(Vec::new()),
    };
    Ok(body.to_string().into_bytes())
}

pub fn spell(
    provider: Provider,
    ask: &Ask,
    request: &Request,
    credential: Credential,
) -> Result<Spelled, Failure> {
    if !crate::unseal::sealed(request).is_empty() {
        return Err(Failure::new(
            Class::Wire,
            "a sealed image is opened on the model node before the request is spelled",
        ));
    }
    let sealed = carries_sealed(provider, request);
    Ok(Spelled {
        head: head(provider, credential, ask, request, sealed)?,
        body: body(provider, ask, request, credential)?,
    })
}

pub fn carries_sealed(provider: Provider, request: &Request) -> bool {
    request.messages.iter().any(|message| match message {
        Message::Assistant { lane, blocks } => {
            lane.provider == provider.word()
                && blocks.iter().any(|block| {
                    matches!(
                        block,
                        Block::Summary {
                            sealed: Some(_),
                            ..
                        }
                    )
                })
        }
        Message::User { .. } => false,
    })
}

pub fn known(provider: Provider, credential: Credential, ask: &Ask) -> Option<Vec<u8>> {
    let unmeasured = Model {
        provider: provider.word().to_owned(),
        window: None,
        pictures: None,
    };
    match (provider, credential, ask) {
        (Provider::Codex, _, Ask::Model { .. }) => Some(json_bytes(&unmeasured)),
        (Provider::Google, Credential::Login, Ask::Model { .. }) => Some(json_bytes(&unmeasured)),
        (Provider::Google, Credential::Login, Ask::Models) => {
            Some(json_bytes(&interactions::offered()))
        }
        _ => None,
    }
}

pub fn refused(
    provider: Provider,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    now: u64,
) -> Failure {
    match provider {
        Provider::Anthropic => anthropic::refused(status, headers, body, now),
        Provider::Codex => codex::refused(status, headers, body, now),
        Provider::Google => google::refused(status, headers, body, now),
    }
}

pub fn account_refused(provider: Provider, status: u16, body: &[u8]) -> Option<String> {
    let refuses = match provider {
        Provider::Anthropic => anthropic::refuses_account(status, body),
        Provider::Codex => codex::refuses_account(status),
        Provider::Google => google::refuses_account(status, body),
    };
    refuses.then(|| refused(provider, status, &[], body, 0).message)
}

pub fn read(
    provider: Provider,
    ask: &Ask,
    status: u16,
    headers: &[(String, String)],
    body: &[u8],
    now: u64,
) -> Read {
    let whole = |value: Result<Vec<u8>, Failure>| match value {
        Ok(body) => Read { status: 200, body },
        Err(failure) => Read {
            status: error_status(status),
            body: failed(&failure),
        },
    };
    match (provider, ask) {
        (Provider::Anthropic, Ask::Model { .. }) => {
            let read = anthropic::model(status, headers, body, now);
            whole(read.map(|model| json_bytes(&model)))
        }
        (Provider::Google, Ask::Model { .. }) => {
            let read = google::model(status, headers, body, now);
            whole(read.map(|model| json_bytes(&model)))
        }
        (_, Ask::Models) if status == 200 => {
            let offered = match provider {
                Provider::Anthropic => anthropic::offered(body),
                Provider::Codex => codex::offered(body),
                Provider::Google => google::offered(body),
            };
            let unread =
                || Failure::new(Class::Wire, "the provider's list of models does not read");
            whole(
                offered
                    .map(|offered| json_bytes(&offered))
                    .ok_or_else(unread),
            )
        }
        _ => whole(Err(refused(provider, status, headers, body, now))),
    }
}

pub fn failed(failure: &Failure) -> Vec<u8> {
    json_bytes(failure)
}

pub fn image_turn_model(
    provider: Provider,
    offered: &[Offered],
    asked_model: Option<&str>,
) -> Result<String, String> {
    match provider {
        Provider::Codex => offered
            .iter()
            .find(|offered| offered.priority.is_some())
            .map(|offered| offered.id.clone())
            .ok_or_else(|| format!("{} ranks none of its models to draw with", provider.word())),
        Provider::Google => {
            let explicit = asked_model.map(str::trim).filter(|model| !model.is_empty());
            if let Some(model) = explicit {
                return Ok(model.to_owned());
            }
            let preferred = offered
                .iter()
                .find(|offered| offered.id == google::DEFAULT_IMAGE_MODEL);
            let fallback = offered.iter().find(|offered| offered.draws);
            preferred
                .or(fallback)
                .map(|offered| offered.id.clone())
                .ok_or_else(|| format!("{} offers no image generation model", provider.word()))
        }
        Provider::Anthropic => Err(format!(
            "{} does not support image generation",
            provider.word()
        )),
    }
}

fn json_bytes<T: Serialize>(value: &T) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

fn error_status(status: u16) -> u16 {
    match status {
        200 => 502,
        status => status,
    }
}

impl From<Result<Summarized, Failure>> for SummaryEvent {
    fn from(read: Result<Summarized, Failure>) -> SummaryEvent {
        match read {
            Ok(summary) => SummaryEvent::Summary(summary),
            Err(failure) => SummaryEvent::Failed(failure),
        }
    }
}

pub fn unblank(asked: &Request) -> Result<(), Failure> {
    let blank = asked
        .compaction_instruction
        .as_ref()
        .is_some_and(|instruction| instruction.trim().is_empty());
    match blank {
        true => Err(Failure::new(
            Class::Wire,
            "compaction_instruction must not be blank",
        )),
        false => Ok(()),
    }
}

fn summary_turn(asked: &Request) -> Result<Request, Failure> {
    let mut asked = asked.clone();
    let instruction = asked
        .compaction_instruction
        .take()
        .unwrap_or_else(|| SUMMARIZE.to_owned());
    if instruction.trim().is_empty() {
        return Err(Failure::new(
            Class::Wire,
            "compaction_instruction must not be blank",
        ));
    }
    let ask = UserBlock::Text { text: instruction };
    match asked.messages.last_mut() {
        Some(Message::User { blocks }) => blocks.push(ask),
        Some(Message::Assistant { .. }) | None => {
            asked.messages.push(Message::User { blocks: vec![ask] })
        }
    }
    asked.tools.clear();
    asked.server_tools.clear();
    Ok(asked)
}

fn summary_of(ended: Option<Event>, usage: Option<Usage>) -> Result<Summarized, Failure> {
    let reply = match ended {
        Some(Event::Reply(reply)) => reply,
        Some(Event::Failed(failure)) => return Err(failure),
        _ => {
            return Err(Failure::new(
                Class::Dropped,
                "the summary's stream ended with no answer",
            ));
        }
    };
    if reply.stop != Stop::EndTurn {
        let message = format!(
            "the model did not finish the summary: it stopped with {:?}",
            reply.stop
        );
        return Err(Failure::new(Class::Provider, message));
    }
    let text: Vec<String> = reply
        .said
        .into_iter()
        .filter_map(|block| match block {
            Block::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    let text = text.join("\n\n");
    if text.is_empty() {
        return Err(Failure::new(
            Class::Provider,
            "the model answered no summary",
        ));
    }
    Ok(Summarized {
        model: (!reply.model.is_empty()).then_some(reply.model),
        usage,
        text,
        sealed: None,
        lane: reply.lane,
        tokens: reply.usage.output,
    })
}

fn signed(mut body: Value, credential: Credential) -> Value {
    let Some(fields) = body.as_object_mut() else {
        return body;
    };
    let system = fields
        .entry("system")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(blocks) = system.as_array_mut() else {
        return body;
    };
    let alone = unsigned(blocks);
    if credential == Credential::Login {
        let identity = json!({ "type": "text", "text": CLAUDE_AGENT_IDENTITY });
        blocks.insert(0, alone.unwrap_or(identity));
    }
    let emptied = blocks.is_empty();
    if emptied {
        fields.remove("system");
    }
    body
}

fn unsigned(blocks: &mut Vec<Value>) -> Option<Value> {
    let rest = blocks
        .first()
        .and_then(|block| block.get("text"))
        .and_then(Value::as_str)
        .and_then(|text| text.strip_prefix(CLAUDE_AGENT_IDENTITY))
        .map(|rest| rest.trim_start().to_owned())?;
    if !rest.is_empty() {
        blocks[0]["text"] = json!(rest);
        return None;
    }
    let mut alone = blocks.remove(0);
    alone["text"] = json!(CLAUDE_AGENT_IDENTITY);
    Some(alone)
}
