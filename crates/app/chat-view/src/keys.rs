//! A secret asked for in a room (chat's RequestKey) and its answer on this device: the asker's
//! one-time X25519 key waits in the device's secret store until the answer opens, and an answer
//! goes as an age file sealed to it. Plaintext lives only in memory here; chat holds the age file.
use std::collections::{BTreeMap, BTreeSet};

use chat::{Block, KeyRequestState, KeyRow, Notice, Op, ask};
use delivery::{FILE_KEY, PAYLOAD_NONCE, Pending};
use view::TextField;
use view::prelude::*;

use crate::message::ChatMessage;
use crate::{Chat, Pane, words};

pub(crate) const REQUEST: &str = "key-request";
pub(crate) const ANSWER: &str = "key-answer";
pub(crate) const WITHDRAWN: &str = "key-withdrawn";
const DRAWN: usize = delivery::KEY + FILE_KEY + PAYLOAD_NONCE;

pub(crate) fn kept_under(message_id: &str) -> String {
    format!("keys/{message_id}")
}

pub(crate) fn notice(blocks: &[Block]) -> Option<&Notice> {
    match blocks {
        [Block::Notice(notice)] if notice.kind.starts_with("key-") => Some(notice),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct Keys {
    channel: String,
    read: BTreeMap<u64, Read>,
    asking: bool,
    fields: BTreeMap<u64, TextField>,
    opened: BTreeMap<u64, TextField>,
    busy: BTreeSet<u64>,
    problems: BTreeMap<u64, String>,
    pub(crate) ask: Option<Asking>,
}

pub(crate) struct Asking {
    pub(crate) channel: String,
    pub(crate) label: TextField,
    pub(crate) busy: bool,
    pub(crate) problem: Option<String>,
}

struct Read {
    message_id: String,
    replied: Option<u64>,
    row: Option<Request>,
    failed: bool,
}

struct Request {
    requester: u64,
    recipient: [u8; 32],
    state: KeyRequestState,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Shown {
    Reading,
    Failed,
    Waiting { mine: bool },
    Arrived { opened: Option<TextField> },
    Answer { field: TextField },
    Answered,
    Withdrawn,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) seq: u64,
    pub(crate) label: String,
    pub(crate) shown: Shown,
    pub(crate) busy: bool,
    pub(crate) problem: Option<String>,
}

impl Keys {
    pub(crate) fn field(&self, seq: u64) -> Option<&TextField> {
        self.fields.get(&seq)
    }

    pub(crate) fn opened(&self, seq: u64) -> Option<&TextField> {
        self.opened.get(&seq)
    }
}

impl Chat {
    pub(crate) fn settle_keys(&mut self, cx: &mut Context<Self>) {
        let Some(room) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        if self.keys.channel != room {
            let ask = self.keys.ask.take();
            self.keys = Keys {
                channel: room.clone(),
                ask,
                ..Keys::default()
            };
        }
        let roots: BTreeMap<u64, (String, Option<u64>)> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .flat_map(|pane| self.shown(pane))
            .filter(|row| row.thread.is_none() && !row.deleted && row.seq > 0)
            .filter(|row| notice(&row.blocks).is_some_and(|notice| notice.kind == REQUEST))
            .map(|row| (row.seq, (row.message_id.clone(), row.last_reply_seq)))
            .collect();
        let keys = &mut self.keys;
        keys.read.retain(|seq, _| roots.contains_key(seq));
        keys.fields.retain(|seq, _| roots.contains_key(seq));
        keys.opened.retain(|seq, _| roots.contains_key(seq));
        for seq in roots.keys() {
            keys.fields
                .entry(*seq)
                .or_insert_with(|| TextField::new(""));
        }
        if keys.asking {
            return;
        }
        let stale: Vec<u64> = roots
            .iter()
            .filter(|&(seq, (_, replied))| {
                keys.read
                    .get(seq)
                    .is_none_or(|read| read.replied != *replied)
            })
            .map(|(seq, _)| *seq)
            .collect();
        if stale.is_empty() {
            return;
        }
        for seq in &stale {
            let (message_id, replied) = roots[seq].clone();
            let row = keys.read.remove(seq).and_then(|read| read.row);
            let read = Read {
                message_id,
                replied,
                row,
                failed: false,
            };
            keys.read.insert(*seq, read);
        }
        keys.asking = true;
        let host = cx.host();
        let seqs = stale.clone();
        let channel_id = room.clone();
        let asked = async move { host.query(ask::Keys { channel_id, seqs }).await };
        cx.land(asked, move |chat, answered, cx| {
            chat.keys.asking = false;
            if chat.keys.channel != room {
                cx.notify();
                return;
            }
            let rows: BTreeMap<u64, KeyRow> = match answered {
                Ok(rows) => rows.into_iter().collect(),
                Err(_) => {
                    for seq in &stale {
                        if let Some(read) = chat.keys.read.get_mut(seq) {
                            read.row = None;
                            read.failed = true;
                        }
                    }
                    cx.notify();
                    return;
                }
            };
            for seq in &stale {
                let Some(read) = chat.keys.read.get_mut(seq) else {
                    continue;
                };
                match rows.get(seq) {
                    Some(KeyRow::Request {
                        requester,
                        recipient,
                        state,
                        ..
                    }) => {
                        read.row = Some(Request {
                            requester: *requester,
                            recipient: *recipient,
                            state: state.clone(),
                        });
                        read.failed = false;
                    }
                    _ => read.failed = read.row.is_none(),
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn key_card(&self, message: &ChatMessage) -> Option<Card> {
        let notice = notice(&message.blocks).filter(|notice| notice.kind == REQUEST)?;
        let root = message.thread.is_none() && message.seq > 0;
        if !root || message.deleted || message.pending {
            return None;
        }
        let seq = message.seq;
        let keys = &self.keys;
        let read = keys.read.get(&seq);
        let shown = match read {
            Some(Read { row: Some(row), .. }) => {
                let mine = self.my_account() == Some(row.requester);
                match &row.state {
                    KeyRequestState::Open if !mine && self.may_write() => Shown::Answer {
                        field: keys
                            .fields
                            .get(&seq)
                            .map(TextField::snapshot)
                            .unwrap_or_default(),
                    },
                    KeyRequestState::Open => Shown::Waiting { mine },
                    KeyRequestState::Answered { .. } if mine => Shown::Arrived {
                        opened: keys.opened.get(&seq).map(TextField::snapshot),
                    },
                    KeyRequestState::Answered { .. } => Shown::Answered,
                    KeyRequestState::Withdrawn => Shown::Withdrawn,
                }
            }
            Some(Read { failed: true, .. }) => Shown::Failed,
            _ => Shown::Reading,
        };
        Some(Card {
            seq,
            label: notice.subject.clone(),
            shown,
            busy: keys.busy.contains(&seq),
            problem: keys.problems.get(&seq).cloned(),
        })
    }

    pub(crate) fn read_key_again(&mut self, seq: u64) {
        self.keys.read.remove(&seq);
    }

    pub(crate) fn begin_key_ask(&mut self, channel: String) {
        if self.keys.ask.as_ref().is_some_and(|asking| asking.busy) {
            return;
        }
        self.keys.ask = Some(Asking {
            channel,
            label: TextField::new(""),
            busy: false,
            problem: None,
        });
    }

    pub(crate) fn cancel_key_ask(&mut self) {
        if !self.keys.ask.as_ref().is_some_and(|asking| asking.busy) {
            self.keys.ask = None;
        }
    }

    pub(crate) fn submit_key_ask(&mut self, cx: &mut Context<Self>) {
        let Some(asking) = self.keys.ask.as_mut().filter(|asking| !asking.busy) else {
            return;
        };
        let label = asking.label.text().trim().to_owned();
        if label.is_empty() {
            return;
        }
        asking.busy = true;
        asking.problem = None;
        let channel_id = asking.channel.clone();
        let host = cx.host();
        cx.land(request(host, channel_id, label), |chat, sent, cx| {
            match design::failure(&sent) {
                None => chat.keys.ask = None,
                Some(said) => {
                    if let Some(asking) = &mut chat.keys.ask {
                        asking.busy = false;
                        asking.problem = Some(said);
                    }
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn send_key(&mut self, seq: u64, cx: &mut Context<Self>) {
        let keys = &mut self.keys;
        let recipient = match keys.read.get(&seq).and_then(|read| read.row.as_ref()) {
            Some(row) if row.state == KeyRequestState::Open => row.recipient,
            _ => return,
        };
        let Some(value) = keys.fields.get(&seq).map(TextField::text) else {
            return;
        };
        if value.is_empty() || !keys.busy.insert(seq) {
            return;
        }
        keys.problems.remove(&seq);
        let channel_id = keys.channel.clone();
        let host = cx.host();
        let sent = answer(host, channel_id, seq, recipient, value.to_owned());
        cx.land(sent, move |chat, sent, cx| {
            if chat.landed(seq, &sent) {
                chat.keys.fields.insert(seq, TextField::new(""));
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn withdraw_key(&mut self, seq: u64, cx: &mut Context<Self>) {
        let keys = &mut self.keys;
        let Some(message_id) = keys.read.get(&seq).map(|read| read.message_id.clone()) else {
            return;
        };
        if !keys.busy.insert(seq) {
            return;
        }
        keys.problems.remove(&seq);
        let channel_id = keys.channel.clone();
        let host = cx.host();
        cx.land(
            withdraw(host, channel_id, seq, message_id),
            move |chat, sent, cx| {
                chat.landed(seq, &sent);
                cx.notify();
            },
        )
        .detach();
    }

    pub(crate) fn open_key(&mut self, seq: u64, cx: &mut Context<Self>) {
        let keys = &mut self.keys;
        let Some(read) = keys.read.get(&seq) else {
            return;
        };
        let sealed = match read.row.as_ref().map(|row| &row.state) {
            Some(KeyRequestState::Answered { sealed, .. }) => sealed.clone(),
            _ => return,
        };
        let message_id = read.message_id.clone();
        if !keys.busy.insert(seq) {
            return;
        }
        keys.problems.remove(&seq);
        let host = cx.host();
        cx.land(open(host, message_id, sealed), move |chat, opened, cx| {
            chat.keys.busy.remove(&seq);
            match opened {
                Ok(value) => {
                    chat.keys.opened.insert(seq, TextField::new(value));
                }
                Err(error) => {
                    let said = design::failure(&Err(error)).unwrap_or_default();
                    chat.keys.problems.insert(seq, said);
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn copy_key(&mut self, seq: u64, cx: &mut Context<Self>) {
        if let Some(value) = self.keys.opened.get(&seq).map(TextField::text) {
            let value = value.to_owned();
            self.copy_text(value, words::KEY_COPIED, cx);
        }
    }

    fn landed(&mut self, seq: u64, sent: &Result<Submitted, Error>) -> bool {
        self.keys.busy.remove(&seq);
        match design::failure(sent) {
            None => {
                self.keys.problems.remove(&seq);
                true
            }
            Some(said) => {
                self.keys.problems.insert(seq, said);
                false
            }
        }
    }
}

fn array<const N: usize>(bytes: &[u8]) -> Result<[u8; N], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::new("host_fault", "host.random answered another length"))
}

async fn forget(host: &Host, message_id: &str) -> Result<(), Error> {
    view::store::secret_set::<[u8; 32]>(host, &kept_under(message_id), None).await
}

async fn request(host: Host, channel_id: String, label: String) -> Result<Submitted, Error> {
    let message_id = host.ask::<HostId>("message".into()).await?;
    let secret: [u8; 32] = array(&crate::sealing::random(&host, delivery::KEY).await?)?;
    let kept = kept_under(&message_id);
    view::store::secret_set(&host, &kept, Some(&secret)).await?;
    let op = Op::RequestKey {
        channel_id,
        message_id: message_id.clone(),
        label,
        recipient: Pending::from_seed(secret).recipient(),
    };
    let sent = host.ask::<Submit<::chat::Chat>>(op).await;
    if let Ok(Submitted::Refused { .. }) = &sent {
        forget(&host, &message_id).await?;
    }
    sent
}

async fn answer(
    host: Host,
    channel_id: String,
    request: u64,
    key: [u8; 32],
    value: String,
) -> Result<Submitted, Error> {
    let drawn = crate::sealing::random(&host, DRAWN).await?;
    let (ephemeral, rest) = drawn.split_at(delivery::KEY);
    let (file_key, nonce) = rest.split_at(FILE_KEY);
    let seeds = delivery::Seeds {
        ephemeral: array(ephemeral)?,
        file_key: array(file_key)?,
        nonce: array(nonce)?,
    };
    let sealed = delivery::seal(key, &seeds, value.as_bytes())
        .map_err(|refusal| Error::new("invalid_input", format!("sealing refused: {refusal}")))?;
    let message_id = host.ask::<HostId>("message".into()).await?;
    let op = Op::AnswerKey {
        channel_id,
        request,
        message_id,
        sealed,
    };
    host.ask::<Submit<::chat::Chat>>(op).await
}

async fn withdraw(
    host: Host,
    channel_id: String,
    request: u64,
    request_id: String,
) -> Result<Submitted, Error> {
    let message_id = host.ask::<HostId>("message".into()).await?;
    let op = Op::WithdrawKeyRequest {
        channel_id,
        request,
        message_id,
    };
    let sent = host.ask::<Submit<::chat::Chat>>(op).await;
    if let Ok(Submitted::Applied { .. }) = &sent {
        forget(&host, &request_id).await?;
    }
    sent
}

async fn open(host: Host, request_id: String, sealed: Vec<u8>) -> Result<String, Error> {
    let kept = kept_under(&request_id);
    let Some(secret) = view::store::secret_get::<[u8; 32]>(&host, &kept).await? else {
        return Err(Error::new("not_found", words::KEY_ELSEWHERE));
    };
    let opened = Pending::from_seed(secret)
        .accept(&sealed)
        .map_err(|_| Error::new("invalid_input", words::KEY_UNOPENABLE))?;
    forget(&host, &request_id).await?;
    Ok(String::from_utf8_lossy(&opened).into_owned())
}
