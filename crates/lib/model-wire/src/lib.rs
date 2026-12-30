//! The harness wire: the one vocabulary harness speaks to a model. Each provider's own words are its
//! adapter's (`crates/traits/model-adapter`), and none stands here.
pub mod budget;
pub mod forming;
pub mod named;
pub mod naming;
pub mod pace;
pub mod picture;
pub mod time;
pub mod unseal;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

// where the model program's node answers each ask
pub const TURN: &str = "/turn";
pub const SUMMARY: &str = "/summary";
pub const MODELS: &str = "/models/";
pub const LISTED: &str = "/models";
pub const SEALED_TURN: &str = "/sealed-turn";
pub const USAGE_HEADER: &str = "x-harness-usage";

pub fn model_path(name: &str) -> String {
    format!("{MODELS}{name}")
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub model: String,
    pub max_tokens: u32,
    #[serde(default)]
    pub thinking: Option<Thinking>,
    #[serde(default)]
    pub system: Vec<String>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    #[serde(default)]
    pub server_tools: Vec<ServerTool>,
    pub messages: Vec<Message>,
    #[serde(default)]
    pub target: Target,
    #[serde(default)]
    pub cache_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_instruction: Option<String>,
}

/// A turn sealed to a gateway's key, opened: the turn, and the one-time key its answer is sealed to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SealedTurn {
    pub reply_to: [u8; 32],
    pub turn: Request,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    #[default]
    Unpinned,
    Pinned {
        service: String,
        account: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Thinking {
    Off,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerTool {
    WebSearch,
    WebFetch,
    ImageGeneration(Box<Image>),
}

impl ServerTool {
    pub fn word(&self) -> &'static str {
        match self {
            ServerTool::WebSearch => "web_search",
            ServerTool::WebFetch => "web_fetch",
            ServerTool::ImageGeneration(_) => "image_generation",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moderation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_fidelity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_compression: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_image_mask: Option<ImageMask>,
}

// the picture whose transparent area an edit draws in: its media type and its bytes as base64, or the
// blobs that hold them in turn, until the node that answers reads those (`named`)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageMask {
    pub media: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blobs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

// the provider, model, service and account that wrote an assistant message: what it sealed goes
// back only to a reader of that provider that can read it (model-adapter's `fit`)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lane {
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Lane {
    pub fn of(provider: &str, model: &str) -> Lane {
        Lane {
            provider: provider.to_owned(),
            model: model.to_owned(),
            ..Lane::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    User { blocks: Vec<UserBlock> },
    Assistant { lane: Lane, blocks: Vec<Block> },
}

// `Tools` is what changed in the tools from this message on: the ones defined anew or differently,
// and the names of the ones withdrawn; `Request.tools` stays as it was first sent
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum UserBlock {
    Text {
        text: String,
    },
    Image {
        media: String,
        data: String,
    },
    Result {
        call: String,
        failed: bool,
        content: Vec<Shown>,
    },
    SealedImage {
        media: String,
        blob: String,
        agent: u64,
        node: String,
    },
    Kept {
        media: String,
        blobs: Vec<String>,
    },
    Tools {
        #[serde(default)]
        defined: Vec<Tool>,
        #[serde(default)]
        withdrawn: Vec<String>,
    },
}

// what a tool result shows: its text, and the pictures it carries, or names by the blobs that hold
// their bytes (`Kept`) or their sealed bytes (`SealedImage`), as `UserBlock` does (`named`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shown {
    Text {
        text: String,
    },
    Image {
        media: String,
        data: String,
    },
    SealedImage {
        media: String,
        blob: String,
        agent: u64,
        node: String,
    },
    Kept {
        media: String,
        blobs: Vec<String>,
    },
}

const SHOWN_OF_A_CALL: usize = 500;

/// As much of what a call asked as tells it from another.
pub fn on_a_line(asked: &str) -> String {
    let line = asked.replace('\n', " ");
    match line.floor_char_boundary(SHOWN_OF_A_CALL) {
        end if end < line.len() => format!("{}…", &line[..end]),
        _ => line,
    }
}

/// What a result that comes apart from its call begins with, since results come in any order.
pub fn result_of(call: &str, tool: &str, asked: &str, failed: bool) -> String {
    let verdict = match failed {
        true => " (failed)",
        false => "",
    };
    let asked = match asked.is_empty() {
        true => String::new(),
        false => format!(", which asked {asked}"),
    };
    format!("Result of tool call {call} ({tool}){verdict}{asked}:")
}

impl From<Shown> for UserBlock {
    fn from(shown: Shown) -> UserBlock {
        match shown {
            Shown::Text { text } => UserBlock::Text { text },
            Shown::Image { media, data } => UserBlock::Image { media, data },
            Shown::SealedImage {
                media,
                blob,
                agent,
                node,
            } => UserBlock::SealedImage {
                media,
                blob,
                agent,
                node,
            },
            Shown::Kept { media, blobs } => UserBlock::Kept { media, blobs },
        }
    }
}

// an assistant's block; `sealed` and `citations` hold what the provider issued and takes back
// verbatim, which nothing on harness's side reads; `Image` is a drawn image as the provider sent
// it, `Kept` that image as the files chunk blobs the model node put, which is how the node says it,
// and `Undrawn` a drawing that came to nothing, `message` why in the provider's code and words
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        citations: Vec<String>,
    },
    Reasoning {
        text: String,
        #[serde(default)]
        sealed: Option<String>,
    },
    Redacted {
        sealed: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: String,
    },
    ServerToolUse {
        id: String,
        name: String,
        input: String,
    },
    ServerToolResult {
        sealed: String,
    },
    Summary {
        text: String,
        #[serde(default)]
        sealed: Option<String>,
    },
    Image {
        media: String,
        data: String,
        #[serde(default)]
        revised_prompt: String,
    },
    Kept {
        media: String,
        chunks: Vec<String>,
        size: u64,
        #[serde(default)]
        revised_prompt: String,
    },
    Undrawn {
        class: Class,
        message: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
    Pause,
    Refusal,
    #[serde(other)]
    Unknown,
}

// tokens as harness counts them: `input` is the prompt's uncached share, `output` includes any
// reasoning
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

// a model's whole answer, the authority on the turn: `model` as the provider named it, `prompt`
// the prompt's own size where the provider reports it before answering, `stop_details` what the
// provider said of a refusal, as it said it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub model: String,
    pub lane: Lane,
    pub said: Vec<Block>,
    pub stop: Stop,
    pub usage: Usage,
    #[serde(default)]
    pub prompt: Option<u64>,
    #[serde(default)]
    pub context: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_details: Option<String>,
}

// how an answer ends whose events were all of it: what they said stands, and nothing is said again.
// `usage` is what the whole turn spent, over as many model calls as it took; what its agent's context
// holds is another fact, which only the agent can say
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Over {
    pub model: String,
    pub stop: Stop,
    pub usage: Usage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Filled>,
}

// how many tokens an agent's context holds, and how many fit in it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filled {
    pub tokens: u64,
    pub window: Option<u64>,
}

// one server-sent event of a turn: a block opens at its place in the reply, grows by text (its
// text, its reasoning, or its input's JSON), and ends; the stream ends with a reply, with a failure,
// or, where who answers does the whole turn itself, with an `Over`. Such a turn also says of each
// call that its agent was told it goes on (`UnderWay`), and of each whose result it was handed while
// it went on that the agent took it (`Had`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Block {
        index: u64,
        block: Block,
    },
    Delta {
        index: u64,
        text: String,
    },
    End {
        index: u64,
    },
    Reply(Reply),
    Failed(Failure),
    Over(Over),
    Had {
        call: String,
    },
    UnderWay {
        call: String,
    },
    #[serde(other, deserialize_with = "passed_over")]
    Unknown,
}

fn passed_over<'de, D: Deserializer<'de>>(event: D) -> Result<(), D::Error> {
    IgnoredAny::deserialize(event).map(drop)
}

impl Event {
    pub fn ends(&self) -> bool {
        matches!(self, Event::Reply(_) | Event::Failed(_) | Event::Over(_))
    }

    pub fn says_nothing(&self) -> bool {
        matches!(self, Event::Delta { text, .. } if text.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub class: Class,
    pub message: String,
    #[serde(default)]
    pub reset: Option<u64>,
    #[serde(default)]
    pub limit: Option<String>,
}

impl Failure {
    pub fn new(class: Class, message: impl Into<String>) -> Failure {
        Failure {
            class,
            message: message.into(),
            reset: None,
            limit: None,
        }
    }
}

// why a call failed: the stream broke or ended early, or a summary called a tool in place of its
// words (`dropped`), the provider refused or failed it (`provider`), it was busy (`overloaded`),
// its answer could not be read (`wire`), the prompt does not fit the model's window (`overflow`),
// the model refused its images (`pictures`), the account is out of its limit until `reset`, in
// seconds since the epoch (`limited`), the limit named in `limit` as its provider names it, or the
// words asked were turned down (`refused`): the
// provider names them as what it refuses, or the model finished with nothing of what was asked for,
// so the same words asked again are answered the same
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Dropped,
    Provider,
    Overloaded,
    Wire,
    Overflow,
    Pictures,
    Limited,
    Refused,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    pub provider: String,
    pub window: Option<u64>,
    #[serde(default)]
    pub pictures: Option<Pictures>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offered {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draws: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pictures {
    pub most_base64: u64,
    pub most_side: u32,
}

// a thread summarized: what a model of any provider reads, what its own provider takes back, and
// the tokens the summary took
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summarized {
    pub text: String,
    #[serde(default)]
    pub sealed: Option<String>,
    pub lane: Lane,
    pub tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryEvent {
    Summary(Summarized),
    Failed(Failure),
    #[serde(other, deserialize_with = "passed_over")]
    Unknown,
}

impl From<Result<Summarized, Failure>> for SummaryEvent {
    fn from(read: Result<Summarized, Failure>) -> SummaryEvent {
        match read {
            Ok(summary) => SummaryEvent::Summary(summary),
            Err(failure) => SummaryEvent::Failed(failure),
        }
    }
}

pub fn summary_sse(event: &SummaryEvent) -> Result<String, serde_json::Error> {
    Ok(format!("data: {}\n\n", serde_json::to_string(event)?))
}

pub fn page_words(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let lower = text.to_ascii_lowercase();
    let titled = lower.find("<title").and_then(|open| {
        let start = open + lower[open..].find('>')? + 1;
        let end = start + lower[start..].find("</title")?;
        Some(
            text[start..end]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        )
    });
    titled.filter(|title| !title.is_empty())
}

pub fn event_data(event: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(event);
    let data: Vec<&str> = text
        .split(['\n', '\r'])
        .filter_map(|line| line.strip_prefix("data:"))
        .map(|value| value.strip_prefix(' ').unwrap_or(value))
        .collect();
    let has_data = !data.is_empty();
    has_data.then(|| data.join("\n"))
}

pub fn sse(event: &Event) -> String {
    let data = serde_json::to_string(event).expect("an event is JSON");
    format!("data: {data}\n\n")
}

/// The media type an image block carries when it holds a PDF, sent as each provider's document.
pub const PDF: &str = "application/pdf";

/// Whether a provider's refusal names the PDF of the request it refused.
pub fn blames_a_pdf(said: &str) -> bool {
    let said = said.to_lowercase();
    ["pdf", "input_file", "document has no pages"]
        .iter()
        .any(|words| said.contains(words))
}
