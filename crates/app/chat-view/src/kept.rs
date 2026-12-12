//! What chat keeps on this device between runs (`store`), per network by the host and per
//! reader by the key: the heads each room was seen at (the unread dots), the workspace folders the
//! reader closed, the rooms opened here, whether long messages fold and where threads open.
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
        let folded = store::get::<BTreeSet<u64>>(&cx.host(), FOLDED);
        cx.land(folded, |chat, folded, cx| match folded {
            Ok(folded) => {
                chat.folded = folded.unwrap_or_default();
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the closed folders", &refusal),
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
        let threads_below = store::get::<bool>(&cx.host(), THREADS_BELOW);
        cx.land(threads_below, |chat, below, cx| match below {
            Ok(below) => {
                chat.threads_open.open = match below.unwrap_or(false) {
                    true => crate::threads_open::ThreadsOpen::BelowTheirMessage,
                    false => crate::threads_open::ThreadsOpen::BesideTheRoom,
                };
                cx.notify();
            }
            Err(refusal) => cx.log_refused("where threads open", &refusal),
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

    pub(crate) fn save_folders(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), FOLDED, Some(&self.folded));
    }

    pub(crate) fn save_folding(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), FOLDING, Some(&self.folds.on));
    }

    pub(crate) fn save_threads_open(&self, cx: &mut Context<Self>) {
        store::set(&cx.host(), THREADS_BELOW, Some(&self.threads_open.below()));
    }
}
