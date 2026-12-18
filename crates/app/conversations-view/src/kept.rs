//! What conversations-view keeps between runs: the recent reactions and skin tone, shared across
//! the account's devices through files-sealed settings (this device's earlier values offered once
//! as first values), and the spec ops settled, kept on this device per reader.
use files_sealed::settings::{self, Kind, Seat, Shared, Sharing, WriteMode};
use view::prelude::*;
use view::store;

use crate::Conversation;

const PROGRAM: &str = "conversations";
const EMOJI: &str = "emoji";
const TONE: &str = "tone";
const SETTLED: &str = "settled";

impl Sharing for Conversation {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        if keys.iter().any(|key| key == EMOJI) {
            let mut recent = Vec::new();
            for item in self.shared.value::<Vec<String>>(EMOJI).unwrap_or_default() {
                if !recent.contains(&item) {
                    recent.push(item);
                }
            }
            recent.truncate(crate::emoji::RECENT);
            self.recent_emoji = recent;
        }
        if keys.iter().any(|key| key == TONE) {
            let tone = self.shared.value::<u64>(TONE).unwrap_or_default();
            self.skin_tone = usize::try_from(tone).unwrap_or_default();
        }
        cx.notify();
    }
}

impl Conversation {
    fn reader_key(&self) -> Option<String> {
        (!self.session.signer.is_empty()).then(|| format!("reader/{}", self.session.signer))
    }

    pub(crate) fn load_kept(&mut self, cx: &mut Context<Self>) {
        if self.reader_key().is_none() {
            return;
        }
        let fields = vec![
            settings::field(EMOJI, Kind::TextList),
            settings::field(TONE, Kind::Number),
        ];
        let seat = Seat::of(&self.session);
        if let Err(refusal) = Shared::open(self, PROGRAM, fields, seat, cx) {
            cx.log_refused("opening the shared reactions", &refusal);
        }
        let emoji = store::get::<Vec<String>>(&cx.host(), EMOJI);
        let tone = store::get::<u64>(&cx.host(), TONE);
        let earlier = async move { Ok::<_, Error>((emoji.await?, tone.await?)) };
        cx.land(earlier, |chat, earlier, cx| {
            let (emoji, tone) = match earlier {
                Ok(earlier) => earlier,
                Err(refusal) => return cx.log_refused("the kept reactions", &refusal),
            };
            let mut first = Vec::new();
            if let Some(emoji) = emoji {
                first.push((EMOJI.to_owned(), Some(settings::encode(&emoji))));
            }
            if let Some(tone) = tone {
                first.push((TONE.to_owned(), Some(settings::encode(&tone))));
            }
            if first.is_empty() {
                return;
            }
            if let Err(refusal) = Shared::edit(chat, WriteMode::Initial, first, cx) {
                cx.log_refused("offering the kept reactions", &refusal);
            }
        })
        .detach();
        self.load_settled(cx);
    }

    pub(crate) fn save_emoji(&mut self, cx: &mut Context<Self>) {
        let edit = vec![(EMOJI.to_owned(), Some(settings::encode(&self.recent_emoji)))];
        if let Err(refusal) = Shared::edit(self, WriteMode::Edit, edit, cx) {
            cx.log_refused("sharing the recent reactions", &refusal);
        }
    }

    pub(crate) fn save_tone(&mut self, cx: &mut Context<Self>) {
        let tone = self.skin_tone as u64;
        let edit = vec![(TONE.to_owned(), Some(settings::encode(&tone)))];
        if let Err(refusal) = Shared::edit(self, WriteMode::Edit, edit, cx) {
            cx.log_refused("sharing the skin tone", &refusal);
        }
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

    pub(crate) fn save_settled(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = &self.specs.settled_kept {
            store::set(&cx.host(), key, Some(&self.specs.kept()));
        }
    }
}
