//! Recent emoji and skin tone follow the account; settled spec operations stay on this device.
mod preferences;
use view::prelude::*;
use view::store;

use crate::Conversation;

const EMOJI: &str = "emoji";
const TONE: &str = "tone";
const SETTLED: &str = "settled";

impl Conversation {
    fn reader_key(&self) -> Option<String> {
        (!self.session.signer.is_empty()).then(|| format!("reader/{}", self.session.signer))
    }

    pub(crate) fn load_kept(&mut self, cx: &mut Context<Self>) {
        if self.reader_key().is_none() {
            return;
        }
        self.open_preferences(cx);
        self.load_settled(cx);
    }

    fn settled_key(&self) -> Option<String> {
        self.reader_key().map(|key| format!("{key}/{SETTLED}"))
    }

    fn load_settled(&mut self, cx: &mut Context<Self>) {
        self.specs.settled_kept = None;
        let Some(key) = self.settled_key() else {
            return;
        };
        let settled = store::get::<crate::specs::Kept>(&cx.host(), &key);
        cx.land(settled, move |chat, settled, cx| {
            if chat.settled_key().as_ref() != Some(&key) {
                return;
            }
            match settled {
                Ok(settled) => {
                    let loaded = settled.unwrap_or_default();
                    chat.specs.keep(loaded.clone());
                    chat.specs.settled_kept = Some(key);
                    if chat.specs.kept() != loaded {
                        chat.save_settled(cx);
                    }
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the settled spec ops", &refusal),
            }
        })
        .detach();
    }

    pub(crate) fn save_settled(&self, cx: &mut Context<Self>) {
        if let Some(key) = &self.specs.settled_kept {
            store::set(&cx.host(), key, Some(&self.specs.kept()));
        }
    }
}
