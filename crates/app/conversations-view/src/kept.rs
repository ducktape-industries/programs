//! What conversations-view keeps on this device between runs (`store`), per network by the host
//! and per reader by the key: the recent reactions and skin tone, whether long messages fold, and
//! the spec ops settled.
use view::prelude::*;
use view::store;

use crate::Conversation;

const EMOJI: &str = "emoji";
const TONE: &str = "tone";
const SETTLED: &str = "settled";
const FOLDING: &str = "fold";

impl Conversation {
    fn reader_key(&self) -> Option<String> {
        (!self.session.signer.is_empty()).then(|| format!("reader/{}", self.session.signer))
    }

    pub(crate) fn load_kept(&mut self, cx: &mut Context<Self>) {
        if self.reader_key().is_none() {
            return;
        }
        let emoji = store::get::<Vec<String>>(&cx.host(), EMOJI);
        cx.land(emoji, move |chat, emoji, cx| {
            cx.notify();
            let emoji = emoji.unwrap_or_else(|refusal| {
                cx.log_refused("the kept reactions", &refusal);
                None
            });
            for kept in emoji.unwrap_or_default() {
                if !chat.recent_emoji.contains(&kept) {
                    chat.recent_emoji.push(kept);
                }
            }
            chat.recent_emoji.truncate(crate::emoji::RECENT);
        })
        .detach();
        let tone = store::get::<usize>(&cx.host(), TONE);
        cx.land(tone, |chat, tone, cx| match tone {
            Ok(tone) => {
                chat.skin_tone = tone.unwrap_or_default();
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the kept skin tone", &refusal),
        })
        .detach();
        let folding = store::get::<bool>(&cx.host(), FOLDING);
        cx.land(folding, |chat, folding, cx| match folding {
            Ok(on) => {
                chat.folds.on = on.unwrap_or_default();
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the fold setting", &refusal),
        })
        .detach();
        self.load_settled(cx);
    }

    pub(crate) fn save_emoji(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), EMOJI, Some(&self.recent_emoji));
    }

    pub(crate) fn save_tone(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), TONE, Some(&self.skin_tone));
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
