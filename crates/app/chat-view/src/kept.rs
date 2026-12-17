//! Local room history, read positions and long-message folding stay apart from the
//! account's shared closed folders and thread-opening preference.
mod preferences;

use std::collections::BTreeSet;
use view::prelude::*;
use view::store;

use crate::Chat;

const OPENED: &str = "opened";
const FOLDED: &str = "folded";
// the room list's own folders and order, cut from names and kept per device before the workspace
// held where each room sits: removed as chat loads
const RETIRED_FOLDERS: &str = "folders";
const RETIRED_ORDER: &str = "order";
const FOLDING: &str = "fold";
const THREADS_BELOW: &str = "threads-below";

impl Chat {
    fn reads_key(&self) -> Option<String> {
        (!self.session.signer.is_empty()).then(|| crate::notifier::reads_key(&self.session.signer))
    }

    pub(crate) fn load_kept(&mut self, cx: &mut Context<Self>) {
        store::remove(&cx.host(), RETIRED_FOLDERS);
        let Some(reads) = self.reads_key() else {
            return;
        };
        store::remove(&cx.host(), &format!("{reads}/{RETIRED_ORDER}"));
        self.open_preferences(cx);
        let folding = store::get::<bool>(&cx.host(), FOLDING);
        cx.land(folding, |chat, folding, cx| match folding {
            Ok(on) => {
                chat.folds.on = on.unwrap_or_default();
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the fold setting", &refusal),
        })
        .detach();
        self.load_opened(cx);
        self.follow_reads(cx);
    }

    fn opened_key(&self) -> Option<String> {
        self.reads_key().map(|key| format!("{key}/{OPENED}"))
    }

    fn load_opened(&mut self, cx: &mut Context<Self>) {
        self.opened.clear();
        self.opened_kept = None;
        let Some(key) = self.opened_key() else {
            return;
        };
        let opened = store::get::<BTreeSet<String>>(&cx.host(), &key);
        cx.land(opened, move |chat, opened, cx| {
            if chat.opened_key().as_ref() != Some(&key) {
                return;
            }
            let kept = opened.unwrap_or_else(|refusal| {
                cx.log_refused("the rooms opened here", &refusal);
                None
            });
            let kept = kept.unwrap_or_default();
            let grew = chat.opened.iter().any(|room| !kept.contains(room));
            chat.opened.extend(kept);
            chat.opened_kept = Some(key);
            if grew {
                chat.save_opened(cx);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn settle_opened(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        if self.opened.insert(room.id.clone()) {
            self.save_opened(cx);
        }
    }

    fn save_opened(&mut self, cx: &mut Context<Self>) {
        let key = self.opened_key();
        if key.is_none() || key != self.opened_kept {
            return;
        }
        let key = key.unwrap_or_default();
        store::set(&cx.host(), &key, Some(&self.opened));
    }

    pub(crate) fn save_folding(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), FOLDING, Some(&self.folds.on));
    }
}
