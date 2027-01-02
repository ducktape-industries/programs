//! What chat keeps between runs: which workspace folders the reader closed, where threads open on a
//! desktop, whether long messages fold and whether words take the whole width, shared across the
//! account's devices through files-sealed settings; on this device per reader, the rooms opened here.
use std::collections::BTreeSet;

use files_sealed::settings::{self, Kind, Seat, Shared, Sharing, Write};
use view::prelude::*;
use view::store;

use crate::Chat;
use crate::threads_open::ThreadsOpen;

const PROGRAM: &str = "chat";
const CLOSED: &str = "closed/";
const OPENED: &str = "opened";
const SETTLED: &str = "settled";
const FOLDED_IN_AN_EARLIER_BUILD: &str = "folded";
// the room list's own folders and order, cut from names and kept per device before the workspace
// held where each room sits: removed as chat loads
const RETIRED_FOLDERS: &str = "folders";
const RETIRED_ORDER: &str = "order";
const FOLDING: &str = "fold";
const THREADS_BELOW: &str = "threads-below";
const FULL_WIDTH: &str = "full-width";
const FULL_WIDTH_ON_DESKTOPS: &str = "full-width-on-desktops";

fn closed(folder: u64) -> String {
    format!("{CLOSED}{folder}")
}

impl Sharing for Chat {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_changed(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        if keys.iter().any(|key| key.starts_with(CLOSED)) {
            let kept = self.shared.keys(CLOSED).into_iter();
            let closed = kept.filter(|key| self.shared.value::<bool>(key) == Some(true));
            self.folded = closed
                .filter_map(|key| key.strip_prefix(CLOSED)?.parse().ok())
                .collect();
            self.order_moved(cx);
        }
        if keys.iter().any(|key| key == THREADS_BELOW) {
            self.threads_open.open = match self.shared.value::<bool>(THREADS_BELOW) {
                Some(true) => ThreadsOpen::BelowTheirMessage,
                _ => ThreadsOpen::BesideTheRoom,
            };
        }
        if keys.iter().any(|key| key == FOLDING) {
            self.folds.on = self.shared.value(FOLDING).unwrap_or_default();
        }
        if keys.iter().any(|key| key == FULL_WIDTH) {
            self.full_width.on_phones = self.shared.value(FULL_WIDTH).unwrap_or_default();
        }
        if keys.iter().any(|key| key == FULL_WIDTH_ON_DESKTOPS) {
            let on = self.shared.value(FULL_WIDTH_ON_DESKTOPS);
            self.full_width.on_desktops = on.unwrap_or_default();
        }
        cx.notify();
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        self.choices_read = true;
        cx.notify();
    }
}

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

impl Chat {
    fn reads_key(&self) -> Option<String> {
        (!self.session.signer.is_empty()).then(|| reads_key(&self.session.signer))
    }

    /// Whether how the reader would have a room drawn is still being read: whether words take the
    /// whole width, where threads open, whether long messages fold. A room waits for it, so it is
    /// drawn once, never as it is by default first.
    pub(crate) fn choices_are_out(&self) -> bool {
        !self.choices_read && (!self.session_heard || self.session.connected)
    }

    pub(crate) fn load_kept(&mut self, cx: &mut Context<Self>) {
        store::remove(&cx.host(), RETIRED_FOLDERS);
        let Some(reads) = self.reads_key() else {
            return;
        };
        store::remove(&cx.host(), &format!("{reads}/{RETIRED_ORDER}"));
        let fields = vec![
            settings::children(CLOSED, Kind::Flag),
            settings::field(THREADS_BELOW, Kind::Flag),
            settings::field(FOLDING, Kind::Flag),
            settings::field(FULL_WIDTH, Kind::Flag),
            settings::field(FULL_WIDTH_ON_DESKTOPS, Kind::Flag),
        ];
        let seat = Seat::of(&self.session);
        if let Err(refusal) = Shared::open(self, PROGRAM, fields, seat, cx) {
            cx.log_refused("opening the shared chat settings", &refusal);
        }
        let folded = store::get::<BTreeSet<u64>>(&cx.host(), FOLDED_IN_AN_EARLIER_BUILD);
        let below = store::get::<bool>(&cx.host(), THREADS_BELOW);
        let folding = store::get::<bool>(&cx.host(), FOLDING);
        let earlier = async move { Ok::<_, Error>((folded.await?, below.await?, folding.await?)) };
        cx.land(earlier, |chat, earlier, cx| {
            let (folded, below, folding) = match earlier {
                Ok(earlier) => earlier,
                Err(refusal) => return cx.log_refused("the kept chat settings", &refusal),
            };
            let mut first: Vec<_> = (folded.unwrap_or_default().into_iter())
                .map(|folder| (closed(folder), Some(settings::encode(&true))))
                .collect();
            let below = below.filter(|_| !cx.touch());
            let switches = [(THREADS_BELOW, below), (FOLDING, folding)];
            let kept = switches
                .into_iter()
                .filter_map(|(key, on)| Some((key, on?)));
            first.extend(kept.map(|(key, on)| (key.to_owned(), Some(settings::encode(&on)))));
            if first.is_empty() {
                return;
            }
            if let Err(refusal) = Shared::edit(chat, Write::Offer, first, cx) {
                cx.log_refused("offering the kept chat settings", &refusal);
            }
        })
        .detach();
        let settled = format!("{reads}/{SETTLED}");
        self.fences.screens().keep_at(Some(settled), cx);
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

    pub(crate) fn opened_no_room_here(&self) -> bool {
        let loaded = self.opened_kept.is_some() && self.opened_kept == self.opened_key();
        loaded && self.opened.is_empty()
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

    pub(crate) fn save_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        let value = self
            .folded
            .contains(&folder)
            .then(|| settings::encode(&true));
        let edit = vec![(closed(folder), value)];
        if let Err(refusal) = Shared::edit(self, Write::Edit, edit, cx) {
            cx.log_refused("sharing a closed folder", &refusal);
        }
    }

    pub(crate) fn save_folding(&mut self, cx: &mut Context<Self>) {
        let on = settings::encode(&self.folds.on);
        let edit = vec![(FOLDING.to_owned(), Some(on))];
        if let Err(refusal) = Shared::edit(self, Write::Edit, edit, cx) {
            cx.log_refused("sharing whether long messages fold", &refusal);
        }
    }

    pub(crate) fn save_full_width(&mut self, on: bool, cx: &mut Context<Self>) {
        let key = match cx.touch() {
            true => FULL_WIDTH,
            false => FULL_WIDTH_ON_DESKTOPS,
        };
        let edit = vec![(key.to_owned(), Some(settings::encode(&on)))];
        if let Err(refusal) = Shared::edit(self, Write::Edit, edit, cx) {
            cx.log_refused("sharing whether words take the whole width", &refusal);
        }
    }

    pub(crate) fn save_threads_open(&mut self, cx: &mut Context<Self>) {
        let below = settings::encode(&self.threads_open.below());
        let edit = vec![(THREADS_BELOW.to_owned(), Some(below))];
        if let Err(refusal) = Shared::edit(self, Write::Edit, edit, cx) {
            cx.log_refused("sharing where threads open", &refusal);
        }
    }
}
