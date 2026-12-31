use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::fmt;
use store::sizes::Size;

pub const FENCE: &str = "+++";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub model: String,
    pub max_tokens: u32,
    pub wait: Option<u64>,
    pub thinking: Option<Thinking>,
    pub server_tools: Vec<ServerTool>,
    pub listen: Vec<String>,
    pub compact_at: Option<u64>,
    pub system: String,
    pub single_conversation: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pin {
    /// Who does its turns: a program that answers by the `harness-provider` trait or says through which one it
    /// works, as an adapter does. A word that the program in that role knows, such as `anthropic`, is an
    /// older name for such an adapter, and as good.
    pub provider: Option<String>,
    pub opens_with: Vec<String>,
    pub light: Option<Light>,
    /// The only tools the agent has, where its file names them beside the whole manual.
    pub tools: Option<Vec<String>>,
}

impl Pin {
    /// The tools the agent's file names, which are then all it has; none where it has every tool.
    pub fn named_tools(&self) -> Option<&[String]> {
        let of_light = self.light.as_ref().map(|light| &light.tools);
        of_light.or(self.tools.as_ref()).map(Vec::as_slice)
    }
}

/// An agent that is told who it is, where it speaks and the tools named here, and answers by writing.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct Light {
    #[serde(default)]
    pub tools: Vec<String>,
}

/// What an agent's file has in place of its own keys for work of one size; a key left out stays the file's.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct ForSize {
    pub model: Option<String>,
    pub provider: Option<String>,
    pub max_tokens: Option<u32>,
    pub thinking: Option<Thinking>,
    pub compact_at: Option<u64>,
}

/// The sizes of work an agent's file names other settings for.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct Sizes {
    pub small: Option<ForSize>,
    pub middle: Option<ForSize>,
    pub large: Option<ForSize>,
}

impl Sizes {
    pub fn of(&self, size: Size) -> Option<&ForSize> {
        match size {
            Size::Small => self.small.as_ref(),
            Size::Middle => self.middle.as_ref(),
            Size::Large => self.large.as_ref(),
        }
    }

    pub fn is_empty(&self) -> bool {
        Size::ALL.iter().all(|size| self.of(*size).is_none())
    }

    fn front(&self) -> String {
        let of_each = Size::ALL.map(|size| (size, self.of(size)));
        let named = of_each.iter().filter_map(|(size, of)| Some((size, (*of)?)));
        named
            .map(|(size, of)| format!("[{SIZES}.{}]\n{}", size.word(), of.front()))
            .collect()
    }
}

impl ForSize {
    fn checked(&self) -> Result<(), Malformed> {
        match (self.max_tokens, self.compact_at) {
            (Some(0), _) => Err(Malformed::NoTokens),
            (_, Some(0)) => Err(Malformed::NoCompactAt),
            _ => Ok(()),
        }
    }

    fn front(&self) -> String {
        let text = |text: &String| toml::Value::String(text.clone()).to_string();
        let keys = [
            ("model", self.model.as_ref().map(text)),
            ("provider", self.provider.as_ref().map(text)),
            (
                "max_tokens",
                self.max_tokens.map(|tokens| tokens.to_string()),
            ),
            (
                "thinking",
                self.thinking.map(|level| format!("\"{}\"", level.word())),
            ),
            (
                "compact_at",
                self.compact_at.map(|tokens| tokens.to_string()),
            ),
        ];
        let said = keys
            .into_iter()
            .filter_map(|(key, said)| Some((key, said?)));
        said.map(|(key, said)| format!("{key} = {said}\n"))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PromptConfig {
    pub config: Config,
    pub pin: Pin,
    pub tool_continuation: ToolContinuation,
    pub also_posts_in: Vec<String>,
    pub keep_at_work: Option<u64>,
    pub sizes: Later<Sizes>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolContinuation {
    #[default]
    Async,
    Sync,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Thinking {
    Off,
    Low,
    Medium,
    High,
    Max,
    Xhigh,
}

impl Thinking {
    pub const ALL: &'static [Thinking] = &[
        Thinking::Off,
        Thinking::Low,
        Thinking::Medium,
        Thinking::High,
        Thinking::Xhigh,
        Thinking::Max,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Thinking::Off => "off",
            Thinking::Low => "low",
            Thinking::Medium => "medium",
            Thinking::High => "high",
            Thinking::Max => "max",
            Thinking::Xhigh => "xhigh",
        }
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ServerTool {
    WebSearch,
    WebFetch,
}

impl ServerTool {
    pub const ALL: &'static [ServerTool] = &[ServerTool::WebSearch, ServerTool::WebFetch];

    pub fn word(self) -> &'static str {
        match self {
            ServerTool::WebSearch => "web_search",
            ServerTool::WebFetch => "web_fetch",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Malformed {
    NotText,
    NoOpeningFence,
    NoClosingFence,
    FrontMatter(String),
    NoTokens,
    NoCompactAt = 7,
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Malformed::NotText => f.write_str("it is not UTF-8 text"),
            Malformed::NoOpeningFence => {
                write!(
                    f,
                    "it does not open with a {FENCE} line before its front matter"
                )
            }
            Malformed::NoClosingFence => {
                write!(f, "its front matter has no closing {FENCE} line")
            }
            Malformed::FrontMatter(reason) => write!(f, "its front matter is not valid: {reason}"),
            Malformed::NoTokens => f.write_str("max_tokens is at least 1"),
            Malformed::NoCompactAt => f.write_str("compact_at, when given, is at least 1 token"),
        }
    }
}

pub const RETIRED: &[&str] = &["service", "branches"];
pub const KEEP_AT_WORK: &str = "keep_at_work";
pub const LIGHT: &str = "light";
pub const TOOLS: &str = "tools";
pub const SIZES: &str = "sizes";
const TOOLS_BESIDE_LIGHT: &str =
    "light names its tools itself: write them there, or leave light out and keep tools";

struct Front {
    settings: Settings,
    keep_at_work: Option<u64>,
    light: Option<Light>,
    tools: Option<Vec<String>>,
    sizes: Sizes,
}

#[derive(
    Clone, Debug, PartialEq, Eq, Deserialize, BorshSerialize, BorshDeserialize, BorshSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub model: String,
    pub max_tokens: u32,
    pub provider: Option<String>,
    pub thinking: Option<Thinking>,
    pub compact_at: Option<u64>,
    #[serde(default)]
    pub server_tools: Vec<ServerTool>,
    #[serde(default)]
    pub listen: Vec<String>,
    #[serde(default)]
    pub tool_continuation: ToolContinuation,
    #[serde(default)]
    pub opens_with: Vec<String>,
    #[serde(default)]
    pub single_conversation: bool,
    #[serde(default)]
    pub also_posts_in: Vec<String>,
}

impl Settings {
    pub fn parse(bytes: &[u8]) -> Result<Settings, Malformed> {
        front_and_body(bytes).map(|(front, _)| front.settings)
    }
}

impl Front {
    fn read(front: &str) -> Result<Front, Malformed> {
        let malformed = |error: toml::de::Error| Malformed::FrontMatter(error.message().into());
        let mut matter: toml::Table = toml::from_str(front).map_err(malformed)?;
        for key in RETIRED {
            matter.remove(*key);
        }
        let keep_at_work = matter.remove(KEEP_AT_WORK);
        let keep_at_work = keep_at_work.map(<u64 as Deserialize>::deserialize);
        let keep_at_work = keep_at_work.transpose().map_err(malformed)?;
        let light = matter.remove(LIGHT);
        let light = light.map(<Light as Deserialize>::deserialize);
        let light = light.transpose().map_err(malformed)?;
        let tools = matter.remove(TOOLS);
        let tools = tools.map(<Vec<String> as Deserialize>::deserialize);
        let tools = tools.transpose().map_err(malformed)?;
        let sizes = matter.remove(SIZES);
        let sizes = sizes.map(<Sizes as Deserialize>::deserialize);
        let sizes = sizes.transpose().map_err(malformed)?.unwrap_or_default();
        for of in Size::ALL.iter().filter_map(|size| sizes.of(*size)) {
            of.checked()?;
        }
        let names_them_twice = light.is_some() && tools.is_some();
        if names_them_twice {
            return Err(Malformed::FrontMatter(TOOLS_BESIDE_LIGHT.into()));
        }
        let settings = <Settings as Deserialize>::deserialize(toml::Value::Table(matter))
            .map_err(malformed)?;
        if settings.max_tokens == 0 {
            return Err(Malformed::NoTokens);
        }
        if settings.compact_at == Some(0) {
            return Err(Malformed::NoCompactAt);
        }
        let mut server_tools: Vec<ServerTool> = Vec::new();
        for tool in settings.server_tools {
            if !server_tools.contains(&tool) {
                server_tools.push(tool);
            }
        }
        Ok(Front {
            settings: Settings {
                provider: settings.provider.filter(|provider| !provider.is_empty()),
                server_tools,
                ..settings
            },
            keep_at_work,
            light,
            tools,
            sizes,
        })
    }
}

fn front_and_body(bytes: &[u8]) -> Result<(Front, &str), Malformed> {
    let text = std::str::from_utf8(bytes).map_err(|_| Malformed::NotText)?;
    let [_, front, _, body] = front_matter_parts(text)?;
    Ok((Front::read(front)?, body))
}

fn fence(line: &str) -> bool {
    line.trim_end() == FENCE
}

impl Config {
    pub fn parse(bytes: &[u8]) -> Result<Config, Malformed> {
        Config::parse_pinned(bytes).map(|(config, _)| config)
    }

    pub fn parse_pinned(bytes: &[u8]) -> Result<(Config, Pin), Malformed> {
        PromptConfig::parse(bytes).map(|parsed| (parsed.config, parsed.pin))
    }
}

impl PromptConfig {
    pub fn parse(bytes: &[u8]) -> Result<Self, Malformed> {
        let (front, body) = front_and_body(bytes)?;
        let Front {
            settings,
            keep_at_work,
            light,
            tools,
            sizes,
        } = front;
        let pin = Pin {
            provider: settings.provider,
            opens_with: settings.opens_with,
            light,
            tools,
        };
        let config = Config {
            model: settings.model,
            max_tokens: settings.max_tokens,
            wait: None,
            thinking: settings.thinking,
            server_tools: settings.server_tools,
            listen: settings.listen,
            compact_at: settings.compact_at,
            system: body.trim().to_owned(),
            single_conversation: settings.single_conversation,
        };
        Ok(Self {
            config,
            pin,
            tool_continuation: settings.tool_continuation,
            also_posts_in: settings.also_posts_in,
            keep_at_work,
            sizes: Later(sizes),
        })
    }

    pub fn front(&self) -> String {
        let mut front = self.config.front(&self.pin);
        if self.tool_continuation == ToolContinuation::Sync {
            front.push_str("tool_continuation = \"sync\"\n");
        }
        if !self.also_posts_in.is_empty() {
            let rooms = self.also_posts_in.iter().cloned().map(toml::Value::String);
            let rooms = toml::Value::Array(rooms.collect());
            front.push_str(&format!("also_posts_in = {rooms}\n"));
        }
        if let Some(number) = self.keep_at_work {
            front.push_str(&format!("{KEEP_AT_WORK} = {number}\n"));
        }
        front.push_str(&self.sizes.0.front());
        front
    }

    pub fn write(&self) -> String {
        format!("{FENCE}\n{}{FENCE}\n{}\n", self.front(), self.config.system)
    }
}

impl Config {
    pub fn paragraphs(&self) -> Vec<String> {
        let mut paragraphs = Vec::new();
        let mut lines: Vec<&str> = Vec::new();
        for line in self.system.lines().chain([""]) {
            let blank = line.trim().is_empty();
            match blank {
                false => lines.push(line),
                true if lines.is_empty() => {}
                true => paragraphs.push(std::mem::take(&mut lines).join("\n")),
            }
        }
        paragraphs
    }

    pub fn write(&self, pin: &Pin) -> String {
        let front = self.front(pin);
        format!("{FENCE}\n{front}{FENCE}\n{}\n", self.system)
    }

    pub fn front(&self, pin: &Pin) -> String {
        let model = toml::Value::String(self.model.clone());
        let mut front = format!("model = {model}\nmax_tokens = {}\n", self.max_tokens);
        if let Some(thinking) = self.thinking {
            front.push_str(&format!("thinking = \"{}\"\n", thinking.word()));
        }
        if !self.server_tools.is_empty() {
            let words: Vec<String> = self
                .server_tools
                .iter()
                .map(|tool| format!("\"{}\"", tool.word()))
                .collect();
            front.push_str(&format!("server_tools = [{}]\n", words.join(", ")));
        }
        if !self.listen.is_empty() {
            let channels = self.listen.iter().cloned().map(toml::Value::String);
            let listen = toml::Value::Array(channels.collect());
            front.push_str(&format!("listen = {listen}\n"));
        }
        if let Some(compact_at) = self.compact_at {
            front.push_str(&format!("compact_at = {compact_at}\n"));
        }
        if self.single_conversation {
            front.push_str("single_conversation = true\n");
        }
        if let Some(provider) = &pin.provider {
            let provider = toml::Value::String(provider.clone());
            front.push_str(&format!("provider = {provider}\n"));
        }
        if !pin.opens_with.is_empty() {
            let paths = pin.opens_with.iter().cloned().map(toml::Value::String);
            let paths = toml::Value::Array(paths.collect());
            front.push_str(&format!("opens_with = {paths}\n"));
        }
        if let Some(Light { tools }) = &pin.light {
            front.push_str(&format!("{LIGHT} = {{ tools = {} }}\n", listed(tools)));
        }
        if let Some(tools) = &pin.tools {
            front.push_str(&format!("{TOOLS} = {}\n", listed(tools)));
        }
        front
    }
}

fn listed(tools: &[String]) -> toml::Value {
    let tools = tools.iter().cloned().map(toml::Value::String);
    toml::Value::Array(tools.collect())
}

pub fn front_matter_parts(text: &str) -> Result<[&str; 4], Malformed> {
    let Some(open) = text.split_inclusive('\n').next().filter(|line| fence(line)) else {
        return Err(Malformed::NoOpeningFence);
    };
    let mut at = open.len();
    for line in text[at..].split_inclusive('\n') {
        if fence(line) {
            let body = at + line.len();
            return Ok([open, &text[open.len()..at], line, &text[body..]]);
        }
        at += line.len();
    }
    Err(Malformed::NoClosingFence)
}

pub fn with_front(file: &[u8], config: &Config, provider: &str) -> Result<String, Malformed> {
    let parsed = PromptConfig::parse(file)?;
    let pin = Pin {
        provider: Some(provider.to_owned()),
        ..parsed.pin
    };
    let text = std::str::from_utf8(file).map_err(|_| Malformed::NotText)?;
    let [open, _, close, body] = front_matter_parts(text)?;
    let parsed = PromptConfig {
        config: Config {
            single_conversation: parsed.config.single_conversation,
            ..config.clone()
        },
        pin,
        tool_continuation: parsed.tool_continuation,
        also_posts_in: parsed.also_posts_in,
        keep_at_work: parsed.keep_at_work,
        sizes: parsed.sizes,
    };
    Ok(format!("{open}{}{close}{body}", parsed.front()))
}

pub fn with_body(file: &[u8], system: &str) -> Result<String, Malformed> {
    let text = std::str::from_utf8(file).map_err(|_| Malformed::NotText)?;
    let [open, front, close, _] = front_matter_parts(text)?;
    let close = close.trim_end();
    Ok(format!("{open}{front}{close}\n{system}\n"))
}
