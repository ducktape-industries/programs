//! An agent's front matter, edited where its setup shows: every press goes to `Agents::press_setup`,
//! `SetupDraft::press` says what follows, and a save lays only what was changed in the form on the
//! file as it stands then (`Change::on`) and commits over the snapshot it read, so a change made
//! beside it stays.
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::Paged;
use view::prelude::*;

use chat_contract::RoomName;
use harness_contract::config::{PromptConfig, with_front};
use harness_contract::{AgentSetup, Configured, ServerTool, Thinking};

use crate::create::write_file;
use crate::read::StandingFile;
use crate::sends::{self, Sent};
use crate::ui::model_pick::Picked;
use crate::{Agents, read};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SetupDraft {
    // the agent whose front matter is open, its file and what it held as the form opened
    pub agent: Option<u64>,
    pub path: String,
    pub opened: Fields,
    // the model as its vendor names it, and the provider whose pool answers it
    pub vendor: TextField,
    pub provider: Option<String>,
    pub max_tokens: TextField,
    pub thinking: Option<Thinking>,
    pub server_tools: Vec<ServerTool>,
    // the channel ids it hears every message of
    pub listen: Vec<String>,
    pub rooms: TextField,
    #[serde(skip)]
    pub found: Option<RoomsFound>,
    pub compact_at: TextField,
    pub problem: Option<String>,
    #[serde(skip)]
    pub sending: Option<Rc<Sent>>,
}

/// What the form edits of a front matter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Fields {
    model: String,
    provider: Option<String>,
    max_tokens: u32,
    thinking: Option<Thinking>,
    server_tools: Vec<ServerTool>,
    listen: Vec<String>,
    compact_at: Option<u64>,
}

/// What a save changes: the fields as the form opened and as it holds them now.
pub(crate) struct Change {
    from: Fields,
    to: Fields,
}

impl Change {
    /// `file` with what changed laid on the front matter it holds, all else as it stands. A model
    /// and the provider that answers it are one choice.
    fn on(self, file: &[u8]) -> Result<String, String> {
        let malformed = |malformed| format!("The file takes no new front matter: {malformed}.");
        let PromptConfig {
            mut config,
            mut pin,
            ..
        } = PromptConfig::parse(file).map_err(malformed)?;
        let Change { from, to } = self;
        let same_model = (&from.model, &from.provider) == (&to.model, &to.provider);
        if !same_model {
            config.model = to.model;
            pin.provider = to.provider;
        }
        if from.max_tokens != to.max_tokens {
            config.max_tokens = to.max_tokens;
        }
        if from.thinking != to.thinking {
            config.thinking = to.thinking;
        }
        if from.compact_at != to.compact_at {
            config.compact_at = to.compact_at;
        }
        config.server_tools = laid(config.server_tools, &from.server_tools, to.server_tools);
        config.listen = laid(config.listen, &from.listen, to.listen);
        let provider = pin.provider.ok_or(PICK_PROVIDER)?;
        with_front(file, &config, &provider).map_err(malformed)
    }
}

/// `now` without what was taken off `from`, and with what was put to it.
fn laid<T: PartialEq>(now: Vec<T>, from: &[T], to: Vec<T>) -> Vec<T> {
    let mut list = now;
    list.retain(|held| {
        let taken_off = from.contains(held) && !to.contains(held);
        !taken_off
    });
    for item in to {
        let put = !from.contains(&item) && !list.contains(&item);
        if put {
            list.push(item);
        }
    }
    list
}

/// The rooms chat finds by what the finder holds.
pub(crate) struct RoomsFound {
    pub typed: String,
    pub rooms: Paged<RoomName, Agents>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Open(Box<AgentSetup>),
    Close,
    Pick(Picked),
    Tool(ServerTool),
    Listen(String),
    Save,
}

pub(crate) enum Then {
    Stay,
    Opened,
    Asks,
    Write(Box<Change>),
}

impl SetupDraft {
    pub fn press(&mut self, press: Press) -> Then {
        if self.sending.is_some() {
            return Then::Stay;
        }
        match press {
            Press::Open(setup) => {
                *self = SetupDraft::opened(&setup);
                return Then::Opened;
            }
            Press::Close => *self = SetupDraft::default(),
            Press::Pick(Picked::Provider(provider)) => {
                self.provider = Some(provider);
                return Then::Asks;
            }
            Press::Pick(Picked::Model(model)) => self.vendor = TextField::new(model),
            Press::Pick(Picked::Thinking(thinking)) => self.thinking = thinking,
            Press::Tool(tool) => toggle(&mut self.server_tools, tool),
            Press::Listen(channel) => toggle(&mut self.listen, channel),
            Press::Save => match self.fields() {
                Ok(to) if to == self.opened => *self = SetupDraft::default(),
                Ok(to) => {
                    self.problem = None;
                    let from = self.opened.clone();
                    return Then::Write(Box::new(Change { from, to }));
                }
                Err(problem) => self.problem = Some(problem),
            },
        }
        Then::Stay
    }

    fn opened(setup: &AgentSetup) -> SetupDraft {
        let Some((_, config)) = setup.configured.config() else {
            return SetupDraft::default();
        };
        let field =
            |number: Option<u64>| TextField::new(number.map_or(String::new(), |n| n.to_string()));
        let opened = Fields {
            model: config.model.clone(),
            provider: provider_of(&setup.configured),
            max_tokens: config.max_tokens,
            thinking: config.thinking,
            server_tools: config.server_tools.clone(),
            listen: config.listen.clone(),
            compact_at: config.compact_at,
        };
        SetupDraft {
            agent: Some(setup.agent),
            path: setup.path.clone(),
            vendor: TextField::new(opened.model.clone()),
            provider: opened.provider.clone(),
            max_tokens: TextField::new(opened.max_tokens.to_string()),
            thinking: opened.thinking,
            server_tools: opened.server_tools.clone(),
            listen: opened.listen.clone(),
            compact_at: field(opened.compact_at),
            opened,
            ..SetupDraft::default()
        }
    }

    fn fields(&self) -> Result<Fields, String> {
        let model = self.vendor.text().trim().to_owned();
        if model.is_empty() {
            return Err(NAME_MODEL.into());
        }
        let max_tokens = match self.max_tokens.text().trim().parse::<u32>() {
            Ok(max) if max > 0 => max,
            _ => return Err("Max output tokens is a whole number, at least 1.".into()),
        };
        let compact_at = optional_positive_integer(
            &self.compact_at,
            "Compacts at is a whole number of tokens, at least 1, or empty.",
        )?;
        if self.provider.is_none() {
            return Err(PICK_PROVIDER.into());
        }
        Ok(Fields {
            model,
            provider: self.provider.clone(),
            max_tokens,
            thinking: self.thinking,
            server_tools: self.server_tools.clone(),
            listen: self.listen.clone(),
            compact_at,
        })
    }
}

pub(crate) const NAME_MODEL: &str = "Write the model it asks, as its vendor names it.";
pub(crate) const PICK_PROVIDER: &str = "Pick the provider whose accounts answer it.";

fn provider_of(configured: &Configured) -> Option<String> {
    match configured {
        Configured::Provided { provider, .. } => Some(provider.clone()),
        Configured::Unreadable { .. }
        | Configured::Malformed { .. }
        | Configured::Unprovided { .. }
        | Configured::External => None,
    }
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, item: T) {
    match list.iter().position(|held| *held == item) {
        Some(at) => {
            list.remove(at);
        }
        None => list.push(item),
    }
}

fn optional_positive_integer(field: &TextField, problem: &str) -> Result<Option<u64>, String> {
    let text = field.text();
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u64>() {
        Ok(number) if number > 0 => Ok(Some(number)),
        _ => Err(problem.to_owned()),
    }
}

impl Agents {
    pub(crate) fn press_setup(&mut self, press: Press, cx: &mut Context<Self>) {
        match self.setup_draft.press(press) {
            Then::Stay => {}
            Then::Opened | Then::Asks => self.pick_provider(cx),
            Then::Write(change) => {
                let draft = &self.setup_draft;
                let path = draft.path.clone();
                let agent = draft.agent.unwrap_or_default();
                let name = self.agent_name(agent);
                let message = format!("Configure agent {name} (account {agent})");
                let sent = Rc::new(Sent {
                    doing: format!("Saving the setup of {name}"),
                    from: self.screen,
                    asks: None,
                });
                self.setup_draft.sending = Some(sent.clone());
                let host = cx.host();
                let writing = async move {
                    let stands = read::standing(&host, &path).await?;
                    let Some(file) = stands.file else {
                        return Err(format!("No file is at {path}."));
                    };
                    let bytes = change.on(&file.bytes)?.into_bytes();
                    let written = StandingFile { bytes, ..file };
                    write_file(&host, path, stands.snapshot, written, message).await
                };
                cx.hear(writing, move |view, written, cx| {
                    view.setup_written(&sent, written, cx);
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn setup_written(
        &mut self,
        sent: &Rc<Sent>,
        written: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        let is_open = sends::ends(&mut self.setup_draft.sending, sent);
        match written {
            Ok(()) => {
                self.is_done(sent);
                if is_open {
                    self.setup_draft = SetupDraft::default();
                }
                self.read_again(cx);
            }
            Err(problem) => {
                if !is_open || self.screen != sent.from {
                    self.notice = Some(sent.notice(&problem));
                }
                if is_open {
                    self.setup_draft.problem = Some(problem);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn settle_rooms(&mut self, cx: &mut Context<Self>) {
        let typed = self.setup_draft.rooms.text().trim().to_owned();
        let found = self.setup_draft.found.as_ref();
        let asked = found.map_or("", |found| found.typed.as_str());
        if asked == typed {
            return;
        }
        let (rooms, starts) = (self.rooms.clone(), typed.clone());
        let last = self.setup_draft.found.take().map(|last| last.rooms);
        self.setup_draft.found = (!typed.is_empty()).then(|| {
            let rooms = Paged::new(
                move |reading, after| {
                    read::rooms_named(reading.host(), rooms.clone(), starts.clone(), after)
                },
                |view: &mut Agents| {
                    let found = view.setup_draft.found.as_mut();
                    found.map(|found| &mut found.rooms)
                },
                cx,
            );
            let rooms = rooms.after(last);
            RoomsFound { typed, rooms }
        });
    }
}
