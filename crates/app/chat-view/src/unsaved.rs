//! A room's description and agent instructions while they are being written: kept in the device's
//! store until they are saved, and shown again wherever the room's details are next opened.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::unsent::{Records, Writes};

use crate::Chat;
use crate::channel_meta::Text;

const TEXTS: [Text; 2] = [Text::Description, Text::Instructions];

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Unsaved {
    texts: BTreeMap<String, String>,
    records: Records,
}

impl Unsaved {
    pub(crate) fn saved(&mut self, name: &str, text: &str) {
        if self.texts.get(name).is_some_and(|kept| kept == text) {
            self.texts.remove(name);
        }
    }
}

impl Chat {
    pub(crate) fn unsaved_name(&self, text: Text) -> String {
        format!("{}/{}", text.key(), self.room_id())
    }

    pub(crate) fn text_to_write(&self, text: Text) -> TextField {
        let unsaved = self.unsaved.texts.get(&self.unsaved_name(text));
        let stands = || self.room_text(text).unwrap_or_default().to_owned();
        TextField::new(unsaved.cloned().unwrap_or_else(stands))
    }

    pub(crate) fn settle_unsaved(&mut self, cx: &mut Context<Self>) {
        for text in TEXTS {
            self.note_unsaved(text);
        }
        Records::settle(self, cx);
    }

    fn note_unsaved(&mut self, text: Text) {
        let (Some(details), Some(_)) = (&self.details, self.room_info()) else {
            return;
        };
        let field = text.draft(details);
        let (written, is_typed) = (field.text(), field.is_typed());
        let name = self.unsaved_name(text);
        let is_saved = self.room_text(text) == Some(written.trim());
        let is_unsaved = !written.trim().is_empty() & !is_saved;
        let is_ours = is_typed | self.unsaved.texts.contains_key(&name);
        match is_unsaved & is_ours {
            true => self.unsaved.texts.insert(name, written),
            false => self.unsaved.texts.remove(&name),
        };
    }

    fn show_unsaved(&mut self, text: Text) {
        let field = self.text_to_write(text);
        if let Some(details) = &mut self.details {
            *text.draft_mut(details) = field;
        }
    }
}

impl Writes for Chat {
    fn records(&mut self) -> &mut Records {
        &mut self.unsaved.records
    }

    fn writer(&self) -> Option<u64> {
        self.my_account()
    }

    fn written(&self) -> BTreeMap<String, Vec<u8>> {
        let texts = self.unsaved.texts.iter();
        texts
            .map(|(name, text)| (name.clone(), text.clone().into_bytes()))
            .collect()
    }

    fn take_up(&mut self, name: &str, words: Option<&[u8]>, _: &mut Context<Self>) {
        self.unsaved.texts.remove(name);
        let text = words.and_then(|words| String::from_utf8(words.to_vec()).ok());
        let text = text.map(|text| (name.to_owned(), text));
        self.unsaved.texts.extend(text);
        for text in TEXTS {
            if self.unsaved_name(text) == name {
                self.show_unsaved(text);
            }
        }
    }

    fn hand_over(&mut self, _: &mut Context<Self>) {
        self.unsaved.texts.clear();
        for text in TEXTS {
            self.show_unsaved(text);
        }
    }
}
