//! Recent emoji form one field, separate from skin tone. Receiving a list replaces the
//! previous list without recording new reactions or changing the open conversation.
use view::methods::PersonalType;
use view::prelude::*;
use view::store::{self, Sharing};

use super::{EMOJI, TONE};
use crate::Conversation;

impl Conversation {
    pub(crate) fn open_preferences(&mut self, cx: &mut Context<Self>) {
        let revision = self.preferences.start();
        let open = cx.store().personal(vec![
            store::field(EMOJI, PersonalType::TextList),
            store::field(TONE, PersonalType::Number),
        ]);
        cx.land(open, move |chat, mode, cx| {
            if !chat.preferences.current(revision) {
                return;
            }
            match mode {
                Ok(mode) => {
                    chat.preferences.opened(&cx.store(), mode);
                    chat.read_preferences(cx);
                }
                Err(error) => cx.log_refused("opening emoji settings", &error),
            }
        })
        .detach();
    }

    fn read_preferences(&mut self, cx: &mut Context<Self>) {
        if self.preferences.mode() == Sharing::Opening {
            return;
        }
        let revision = self.preferences.changed();
        let store = cx.store();
        let emoji = store.get::<Vec<String>>(EMOJI);
        let tone = store.get::<usize>(TONE);
        let read = async move { Ok::<_, Error>((emoji.await?, tone.await?)) };
        cx.land(read, move |chat, result, cx| {
            if !chat.preferences.current(revision) {
                return;
            }
            match result {
                Ok((emoji, tone)) => {
                    let mut recent = Vec::new();
                    for item in emoji.unwrap_or_default() {
                        if !recent.contains(&item) {
                            recent.push(item);
                        }
                        if recent.len() == crate::emoji::RECENT {
                            break;
                        }
                    }
                    chat.recent_emoji = recent;
                    chat.skin_tone = tone.unwrap_or_default();
                    cx.notify();
                }
                Err(error) => cx.log_refused("reading emoji settings", &error),
            }
        })
        .detach();
    }

    pub(crate) fn preference_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        if matches!(key, EMOJI | TONE) {
            self.read_preferences(cx);
        }
    }

    pub(crate) fn save_emoji(&mut self, cx: &mut Context<Self>) {
        self.preferences.set(&cx.store(), EMOJI, &self.recent_emoji);
        self.read_preferences(cx);
    }

    pub(crate) fn save_tone(&mut self, cx: &mut Context<Self>) {
        self.preferences.set(&cx.store(), TONE, &self.skin_tone);
        self.read_preferences(cx);
    }
}
