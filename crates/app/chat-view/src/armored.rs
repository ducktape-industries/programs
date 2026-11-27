//! Armored data in a room (J-840): what is typed, sealed as one age file to the picked people's
//! live device keys and this device's, posted as its ASCII armor under who it is for; and an
//! armored message opened on press with this device's key. Plaintext lives only in memory here.
use std::collections::{BTreeMap, BTreeSet};

use chat::Principal;
use conversations::{Block, Mark};
use delivery::{FILE_KEY, KEY, PAYLOAD_NONCE, age, armor};
use view::TextField;
use view::prelude::*;

use crate::composer::{Send, Target};
use crate::{Chat, words};

pub(crate) struct Armored<'a> {
    pub(crate) recipients: Vec<u64>,
    pub(crate) armor: &'a str,
}

pub(crate) fn armored(blocks: &[Block]) -> Option<Armored<'_>> {
    let [Block::Paragraph(said), Block::Code { text, .. }] = blocks else {
        return None;
    };
    if !armor::is_armored(text) {
        return None;
    }
    let (first, named) = said.split_first()?;
    if !first.marks.is_empty() || first.text != words::armored_for("") {
        return None;
    }
    let mut recipients = Vec::new();
    for (at, span) in named.iter().enumerate() {
        match (at % 2, span.marks.as_slice()) {
            (0, [Mark::Mention(Principal::Account(account))]) => {
                if !recipients.contains(account) {
                    recipients.push(*account);
                }
            }
            (1, []) if span.text == ", " => {}
            _ => return None,
        }
    }
    (named.len() % 2 == 1).then_some(Armored {
        recipients,
        armor: text,
    })
}

pub(crate) fn body(recipients: &[u64], armored: &str) -> String {
    let named: Vec<String> = recipients
        .iter()
        .map(|account| format!("<@{account}>"))
        .collect();
    let armored = armored.trim_end();
    format!(
        "{}\n\n```text\n{armored}\n```",
        words::armored_for(&named.join(", "))
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    Text(String),
    Elsewhere,
    Unread,
}

#[derive(Default)]
pub(crate) struct Armoring {
    pub(crate) ask: Option<Asking>,
    opened: BTreeMap<String, Opened>,
    busy: BTreeSet<String>,
    problems: BTreeMap<String, String>,
}

pub(crate) struct Person {
    pub(crate) account: u64,
    pub(crate) name: String,
}

pub(crate) struct Asking {
    pub(crate) target: Target,
    pub(crate) people: Vec<Person>,
    pub(crate) devices: Option<BTreeMap<u64, usize>>,
    pub(crate) picked: BTreeSet<u64>,
    pub(crate) text: TextField,
    pub(crate) busy: bool,
    pub(crate) problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) names: Vec<String>,
    pub(crate) opens: bool,
    pub(crate) busy: bool,
    pub(crate) opened: Option<Opened>,
    pub(crate) problem: Option<String>,
}

impl Asking {
    pub(crate) fn ready(&self) -> bool {
        !self.busy && !self.picked.is_empty() && !self.text.text().is_empty()
    }
}

impl Chat {
    pub(crate) fn armors(&self, target: &Target) -> bool {
        matches!(target, Target::Post { .. }) && !self.sealed(target.channel())
    }

    pub(crate) fn armor_card(&self, message: &crate::message::ChatMessage) -> Option<Card> {
        let armored = armored(&message.blocks)?;
        let me = self.my_account();
        let named = |account: u64| match (Some(account) == me, self.names.ready()) {
            (true, _) => words::ARMOR_YOU.to_owned(),
            (false, Some(names)) => names.member(&Principal::Account(account)),
            (false, None) => format!("<@{account}>"),
        };
        let mine = me.is_some_and(|me| {
            message.from == Principal::Account(me) || armored.recipients.contains(&me)
        });
        let id = &message.id;
        Some(Card {
            names: armored.recipients.iter().copied().map(named).collect(),
            opens: mine,
            busy: self.armor.busy.contains(id),
            opened: self.armor.opened.get(id).cloned(),
            problem: self.armor.problems.get(id).cloned(),
        })
    }

    pub(crate) fn begin_armor(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.armor.ask.as_ref().is_some_and(|asking| asking.busy) {
            return;
        }
        let me = self.my_account();
        let names = self.names.ready();
        let program = |principal: &Principal| {
            names
                .and_then(|names| names.kind(principal))
                .is_some_and(|kind| {
                    matches!(kind, chat::Kind::Program { .. } | chat::Kind::System(_))
                })
        };
        let people: Vec<Person> = self
            .roster()
            .into_iter()
            .filter(|(principal, _)| !program(principal))
            .filter_map(|(principal, name)| match principal {
                Principal::Account(account) if Some(account) != me => {
                    Some(Person { account, name })
                }
                _ => None,
            })
            .collect();
        let accounts: Vec<u64> = people.iter().map(|person| person.account).collect();
        self.armor.ask = Some(Asking {
            target,
            people,
            devices: None,
            picked: BTreeSet::new(),
            text: TextField::new(""),
            busy: false,
            problem: None,
        });
        let host = cx.host();
        cx.land(devices(host, accounts), |chat, read, cx| {
            if let Some(asking) = &mut chat.armor.ask {
                match read {
                    Ok(devices) => asking.devices = Some(devices),
                    Err(refusal) => {
                        asking.devices = Some(BTreeMap::new());
                        asking.problem = design::failure(&Err(refusal));
                    }
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn cancel_armor(&mut self) {
        if !self.armor.ask.as_ref().is_some_and(|asking| asking.busy) {
            self.armor.ask = None;
        }
    }

    pub(crate) fn pick_armored(&mut self, account: u64) {
        let Some(asking) = self.armor.ask.as_mut().filter(|asking| !asking.busy) else {
            return;
        };
        let held = asking
            .devices
            .as_ref()
            .is_some_and(|devices| devices.get(&account).is_some_and(|n| *n > 0));
        if !asking.picked.remove(&account) && held {
            asking.picked.insert(account);
        }
    }

    pub(crate) fn submit_armor(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let Some(asking) = self.armor.ask.as_mut().filter(|asking| asking.ready()) else {
            return;
        };
        asking.busy = true;
        asking.problem = None;
        let picked: Vec<u64> = asking.picked.iter().copied().collect();
        let text = asking.text.text();
        let host = cx.host();
        let slot = self.seals.slot.clone();
        cx.land(seal(host, slot, picked, me, text), |chat, sealed, cx| {
            let Some(asking) = chat.armor.ask.take() else {
                return;
            };
            match sealed {
                Ok(body) => chat.post_armored(asking.target, body, cx),
                Err(refusal) => {
                    chat.armor.ask = Some(Asking {
                        busy: false,
                        problem: design::failure(&Err(refusal)),
                        ..asking
                    });
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn post_armored(&mut self, target: Target, body: String, cx: &mut Context<Self>) {
        let key = target.key();
        let send = Send {
            body,
            quote: None,
            to_channel: false,
        };
        let draft = self.drafts.entry(key.clone()).or_default();
        draft.in_flight.push(send.clone());
        self.send(key, send, Vec::new(), None, target, cx);
    }

    pub(crate) fn open_armored(
        &mut self,
        message: &crate::message::ChatMessage,
        cx: &mut Context<Self>,
    ) {
        let Some(armored) = armored(&message.blocks) else {
            return;
        };
        let id = message.id.clone();
        if !self.armor.busy.insert(id.clone()) {
            return;
        }
        self.armor.problems.remove(&id);
        let host = cx.host();
        let slot = self.seals.slot.clone();
        let text = armored.armor.to_owned();
        cx.land(open(host, slot, text), move |chat, opened, cx| {
            chat.armor.busy.remove(&id);
            match opened {
                Ok(opened) => {
                    chat.armor.opened.insert(id, opened);
                }
                Err(refusal) => {
                    let said = design::failure(&Err(refusal)).unwrap_or_default();
                    chat.armor.problems.insert(id, said);
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn hide_armored(&mut self, id: &str) {
        self.armor.opened.remove(id);
    }

    pub(crate) fn copy_armor(
        &mut self,
        message: &crate::message::ChatMessage,
        cx: &mut Context<Self>,
    ) {
        if let Some(armored) = armored(&message.blocks) {
            let text = format!("{}\n", armored.armor.trim_end());
            self.copy_text(text, words::ARMOR_COPIED, cx);
        }
    }

    pub(crate) fn copy_armored(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(Opened::Text(text)) = self.armor.opened.get(id) {
            let text = text.clone();
            self.copy_text(text, words::ARMOR_COPIED_TEXT, cx);
        }
    }
}

fn array<const N: usize>(bytes: &[u8]) -> Result<[u8; N], Error> {
    bytes
        .try_into()
        .map_err(|_| Error::new("host_fault", "host.random answered another length"))
}

async fn devices(host: Host, accounts: Vec<u64>) -> Result<BTreeMap<u64, usize>, Error> {
    let live = crate::sealing::agreement_keys(&host, &accounts).await?;
    let mut devices = BTreeMap::new();
    for (account, _) in live {
        *devices.entry(account).or_insert(0) += 1;
    }
    Ok(devices)
}

async fn seal(
    host: Host,
    slot: crate::sealing::Slot,
    picked: Vec<u64>,
    me: u64,
    text: String,
) -> Result<String, Error> {
    let device = mls_view::agreement(&host, &slot).await?;
    let mut accounts = picked.clone();
    accounts.push(me);
    let live = crate::sealing::agreement_keys(&host, &accounts).await?;
    let missing = |account: &u64| !live.iter().any(|(holder, _)| holder == account);
    if picked.iter().any(missing) {
        return Err(Error::new("not_found", words::ARMOR_MISSING));
    }
    let mut keys: Vec<[u8; KEY]> = live.iter().map(|(_, key)| *key).collect();
    keys.push(device.public);
    keys.sort_unstable();
    keys.dedup();
    let drawn = crate::sealing::random(&host, keys.len() * KEY + FILE_KEY + PAYLOAD_NONCE).await?;
    let (ephemerals, rest) = drawn.split_at(keys.len() * KEY);
    let (file_key, nonce) = rest.split_at(FILE_KEY);
    let mut recipients = Vec::with_capacity(keys.len());
    for (key, ephemeral) in keys.into_iter().zip(ephemerals.chunks(KEY)) {
        recipients.push(age::Recipient {
            key,
            ephemeral_secret: array(ephemeral)?,
        });
    }
    let file = age::seal(
        &recipients,
        &array(file_key)?,
        &array(nonce)?,
        text.as_bytes(),
    )
    .map_err(|refusal| Error::new("invalid_input", format!("sealing refused: {refusal}")))?;
    Ok(body(&picked, &armor::armor(&file)))
}

async fn open(host: Host, slot: crate::sealing::Slot, text: String) -> Result<Opened, Error> {
    let device = mls_view::agreement(&host, &slot).await?;
    let Ok(file) = armor::dearmor(&text) else {
        return Ok(Opened::Unread);
    };
    Ok(match age::open(&device.secret, &file) {
        Ok(plain) => Opened::Text(String::from_utf8_lossy(&plain).into_owned()),
        Err(_) => Opened::Elsewhere,
    })
}
