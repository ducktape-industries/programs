//! An agent's front matter, edited where its setup shows: every press goes to `Agents::press_setup`,
//! `SetupDraft::press` says what follows, and a save reads the file at the snapshot harness read,
//! rewrites its front matter alone (`with_front`) and commits over that snapshot.
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::Paged;
use view::prelude::*;

use chat_contract::RoomName;
use harness_contract::{AgentSetup, BlobId, Config, Configured, ServerTool, Thinking};

use crate::create::{base_of, write_file};
use crate::sends::{self, Sent};
use crate::ui::model_pick::Picked;
use crate::{Agents, read};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SetupDraft {
    // the agent whose front matter is open, its file and the snapshot harness read it at
    pub agent: Option<u64>,
    pub path: String,
    pub snapshot: Option<[u8; 32]>,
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
    Write(Config, String),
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
            Press::Save => match (self.config(), self.provider.clone()) {
                (Ok(config), Some(provider)) => {
                    self.problem = None;
                    return Then::Write(config, provider);
                }
                (Ok(_), None) => self.problem = Some(PICK_PROVIDER.into()),
                (Err(problem), _) => self.problem = Some(problem),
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
        SetupDraft {
            agent: Some(setup.agent),
            path: setup.path.clone(),
            snapshot: base_of(&setup.configured),
            vendor: TextField::new(config.model.clone()),
            provider: provider_of(&setup.configured),
            max_tokens: TextField::new(config.max_tokens.to_string()),
            thinking: config.thinking,
            server_tools: config.server_tools.clone(),
            listen: config.listen.clone(),
            compact_at: field(config.compact_at),
            ..SetupDraft::default()
        }
    }

    // the front matter as the fields hold it; its `system` is empty, as the file keeps its body
    pub fn config(&self) -> Result<Config, String> {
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
        Ok(Config {
            model,
            max_tokens,
            wait: None,
            thinking: self.thinking,
            server_tools: self.server_tools.clone(),
            listen: self.listen.clone(),
            compact_at,
            system: String::new(),
            single_conversation: false,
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
            Then::Write(config, provider) => {
                let draft = &self.setup_draft;
                let (path, at) = (draft.path.clone(), draft.snapshot);
                let agent = draft.agent.unwrap_or_default();
                let name = self.agent_name(agent);
                let message = format!("Configure agent {name} (account {agent})");
                let sent = Rc::new(Sent {
                    doing: format!("Saving the setup of {name}"),
                    from: self.screen,
                });
                self.setup_draft.sending = Some(sent.clone());
                let host = cx.host();
                let writing = async move {
                    let file = read::file(&host, &path, at.map(BlobId::Sha256)).await?;
                    let written = harness_contract::config::with_front(&file, &config, &provider)
                        .map_err(|malformed| {
                        format!("The file takes no new front matter: {malformed}.")
                    })?;
                    write_file(&host, path, at, written.into_bytes(), message).await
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
        self.setup_draft.found = (!typed.is_empty()).then(|| RoomsFound {
            typed,
            rooms: Paged::new(
                move |reading, after| {
                    read::rooms_named(reading.host(), rooms.clone(), starts.clone(), after)
                },
                |view: &mut Agents| {
                    let found = view.setup_draft.found.as_mut();
                    found.map(|found| &mut found.rooms)
                },
                cx,
            ),
        });
    }
}
