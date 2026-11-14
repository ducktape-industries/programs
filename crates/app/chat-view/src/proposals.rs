//! An op an ask proposes: the `application/vnd.ducktape.op+json` file it carries, `{program, op,
//! why}`, read by its program's schema and told in the program's own words; Approve sends it as
//! the reader and Decline declines it, each answering the ask in its thread.
use std::collections::BTreeMap;

use borsh_json::Interface;
use chat::Block;
use chat::message::Attachment;
use serde::Deserialize;
use view::Host;
use view::methods::{Call, Description, Field, NamedSubmit, ProgramDescribe, Submitted, Value};
use view::prelude::*;

use crate::attach::{FileKey, Unread};
use crate::message::ChatMessage;
use crate::program_schema::Schemas;
use crate::{Chat, Pane, words};

pub(crate) const OP_FILE: &str = "application/vnd.ducktape.op+json";

#[derive(Deserialize)]
struct Proposed {
    program: String,
    op: serde_json::Value,
    #[serde(default)]
    why: String,
}

/// What a proposal file reads as.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Read {
    /// the file, its program's schema or its words are being read
    Reading,
    /// the op's bytes, what its program says they do, and the proposer's reason
    Op {
        program: String,
        bytes: Vec<u8>,
        said: Description,
        why: String,
    },
    /// why the file is no op its program reads
    Unread(String),
}

/// What became of the reader's Approve, until the reply that answers the ask is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// the host is signing and sending the op
    Sending,
    /// the host sent nothing: the reader cancelled its confirm, or it refused the op
    Unsent(String),
    /// the op was sent: the outcome its reply posts, held until that reply is in the thread
    Sent(String),
}

#[derive(Default)]
pub(crate) struct Proposals {
    read: BTreeMap<FileKey, Read>,
    pressed: BTreeMap<(String, u64), Pressed>,
    schemas: Schemas,
}

pub(crate) fn proposed(blocks: &[Block]) -> Option<&Attachment> {
    chat::every_block(blocks).find_map(|block| match block {
        Block::Attachment(file) if file.content_type == OP_FILE => Some(file),
        _ => None,
    })
}

impl Chat {
    pub(crate) fn proposal(&self, message: &ChatMessage) -> Option<(Read, Option<Pressed>)> {
        let file = proposed(&message.blocks)?;
        let key = (file.path.clone(), file.snapshot);
        let unread = self.unread_files.get(&key).map(|(_, unread)| *unread);
        let read = match (self.proposals.read.get(&key), unread) {
            (Some(read), _) => read.clone(),
            (None, Some(Unread::Absent | Unread::Refused)) => {
                Read::Unread(words::PROPOSAL_ABSENT.to_owned())
            }
            (None, _) => Read::Reading,
        };
        let place = (self.room_id(), message.seq);
        Some((read, self.proposals.pressed.get(&place).cloned()))
    }

    pub(crate) fn read_proposal(
        &mut self,
        file: &Attachment,
        text: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        if file.content_type != OP_FILE {
            return;
        }
        let key = (file.path.clone(), file.snapshot);
        let proposed = text
            .ok_or_else(|| words::PROPOSAL_NOT_TEXT.to_owned())
            .and_then(|text| {
                serde_json::from_str::<Proposed>(text)
                    .map_err(|error| words::proposal_not_json(&error.to_string()))
            });
        let proposed = match proposed {
            Ok(proposed) => proposed,
            Err(why) => {
                self.proposals.read.insert(key, Read::Unread(why));
                return;
            }
        };
        self.proposals.read.insert(key.clone(), Read::Reading);
        let host = cx.host();
        let schemas = self.proposals.schemas.clone();
        let read = async move { Ok::<_, Error>(read_op(&host, proposed, &schemas).await) };
        cx.land(read, move |chat, read, cx| {
            let read = read.unwrap_or_else(|refusal| Read::Unread(design::sentence(&refusal)));
            chat.proposals.read.insert(key, read);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn approve_proposal(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some(Read::Op { program, bytes, .. }) = self.proposal_read(pane, seq) else {
            return;
        };
        let call = Call {
            target: program.clone(),
            body: bytes.clone(),
        };
        let place = (self.room_id(), seq);
        if self.proposal_held(&place) {
            return;
        }
        self.proposals
            .pressed
            .insert(place.clone(), Pressed::Sending);
        let ask = cx.host().ask::<NamedSubmit>(call);
        cx.land(ask, move |chat, answer, cx| {
            chat.proposal_sent(place, answer, cx)
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn decline_proposal(&mut self, seq: u64, cx: &mut Context<Self>) {
        let place = (self.room_id(), seq);
        if self.proposal_held(&place) {
            return;
        }
        self.proposals.pressed.remove(&place);
        self.post_in_thread(place.0, seq, words::DECLINED.to_owned(), cx);
        cx.notify();
    }

    pub(crate) fn post_proposal_outcome(&mut self, seq: u64, cx: &mut Context<Self>) {
        let place = (self.room_id(), seq);
        let Some(Pressed::Sent(said)) = self.proposals.pressed.get(&place).cloned() else {
            return;
        };
        self.post_in_thread(place.0, seq, said, cx);
        cx.notify();
    }

    fn proposal_held(&self, place: &(String, u64)) -> bool {
        let pressed = self.proposals.pressed.get(place);
        matches!(pressed, Some(Pressed::Sending | Pressed::Sent(_)))
    }

    fn proposal_read(&self, pane: Pane, seq: u64) -> Option<&Read> {
        let row = self.shown(pane).find(|row| row.seq == seq)?;
        let file = proposed(&row.blocks)?;
        self.proposals.read.get(&(file.path.clone(), file.snapshot))
    }

    fn proposal_sent(
        &mut self,
        (channel, seq): (String, u64),
        answer: Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let said = match answer {
            Ok(Submitted::Applied { frame, .. }) => words::approved_applied(&abi::hex(&frame)),
            Ok(Submitted::Refused { refusal, .. }) => {
                words::approved_refused(&design::sentence(&refusal))
            }
            Ok(Submitted::InDoubt { frame, .. }) => words::approved_in_doubt(&abi::hex(&frame)),
            Err(refusal) => {
                let unsent = Pressed::Unsent(design::sentence(&refusal));
                self.proposals.pressed.insert((channel, seq), unsent);
                cx.notify();
                return;
            }
        };
        let sent = Pressed::Sent(said.clone());
        self.proposals.pressed.insert((channel.clone(), seq), sent);
        self.post_in_thread(channel, seq, said, cx);
        cx.notify();
    }
}

async fn read_op(host: &Host, proposed: Proposed, schemas: &Schemas) -> Read {
    let Proposed { program, op, why } = proposed;
    let interface = match crate::program_schema::read(host, &program, schemas).await {
        Ok(interface) => interface,
        Err(why) => return Read::Unread(why),
    };
    let bytes = match interface.encode_op(&op) {
        Ok(bytes) => bytes,
        Err(fault) => return Read::Unread(fault.to_string()),
    };
    let described = host.ask::<ProgramDescribe>((program.clone(), bytes.clone()));
    let said = match described.await.ok().flatten() {
        Some(said) => said,
        None => match schema_read(&program, &interface, &bytes) {
            Ok(said) => said,
            Err(why) => return Read::Unread(why),
        },
    };
    Read::Op {
        program,
        bytes,
        said,
        why,
    }
}

fn schema_read(program: &str, interface: &Interface, bytes: &[u8]) -> Result<Description, String> {
    let decoded = interface
        .decode_op(bytes)
        .map_err(|fault| fault.to_string())?;
    let (variant, arguments) = match decoded {
        serde_json::Value::String(name) => (name, serde_json::Value::Null),
        serde_json::Value::Object(only) => only.into_iter().next().unwrap_or_default(),
        other => (String::new(), other),
    };
    let fields = match arguments {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Object(named) => (named.into_iter())
            .map(|(label, value)| Field {
                label,
                value: Value::Text(argument(value)),
            })
            .collect(),
        whole => vec![Field {
            label: words::ARGUMENTS.to_owned(),
            value: Value::Text(argument(whole)),
        }],
    };
    Ok(Description {
        title: words::proposed_op(program, &variant),
        fields,
    })
}

fn argument(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}
