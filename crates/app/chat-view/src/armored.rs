//! Armored data in a room (J-840): a message that is one age file's ASCII armor under who it is
//! for, drawn as a card, opened on press with this device's key, and copied as armor or text.
//! Plaintext lives only in memory here.
use std::collections::{BTreeMap, BTreeSet};

use chat::Principal;
use conversations::{Block, Mark};
use delivery::{age, armor};
use view::prelude::*;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Opened {
    Text(String),
    Elsewhere,
    Unread,
}

#[derive(Default)]
pub(crate) struct Armoring {
    opened: BTreeMap<String, Opened>,
    busy: BTreeSet<String>,
    problems: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) names: Vec<String>,
    pub(crate) opens: bool,
    pub(crate) busy: bool,
    pub(crate) opened: Option<Opened>,
    pub(crate) problem: Option<String>,
}

impl Chat {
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

async fn open(host: Host, slot: crate::member::Slot, text: String) -> Result<Opened, Error> {
    let device = crate::member::agreement(&host, &slot).await?;
    let Ok(file) = armor::dearmor(&text) else {
        return Ok(Opened::Unread);
    };
    Ok(match age::open(&device.secret, &file) {
        Ok(plain) => Opened::Text(String::from_utf8_lossy(&plain).into_owned()),
        Err(_) => Opened::Elsewhere,
    })
}
