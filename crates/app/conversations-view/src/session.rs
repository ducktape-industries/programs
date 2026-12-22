//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat::Principal;
use view::methods::KeyState;
use view::prelude::*;

use crate::Conversation;
use crate::queries::{KEPT_ROSTER, ownerships, roster};

/// Why the reader may not write in the open room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    /// every write is an account's: a key that holds none only reads
    NoAccount,
    /// no key is seated on this device: it reads until the host unlocks one
    Locked,
    // the host is opening the key: nothing is drawn until it opens or fails
    Opening,
    // the key could not be opened; why is `Conversation::key`'s
    Failed,
    /// its program takes no more posts
    Closed,
    Sealed,
}

impl Conversation {
    pub(crate) fn key_changed(&mut self, key: KeyState, cx: &mut Context<Self>) {
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            cx.notify();
        }
    }

    pub(crate) fn key_failure(&self) -> &str {
        match &self.key {
            Some(KeyState::Failed(why)) => why,
            _ => "",
        }
    }

    pub(crate) fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        if !self.session_heard {
            self.session_heard = true;
            cx.notify();
        }
        if next == self.session {
            return;
        }
        cx.notify();
        let prev = std::mem::replace(&mut self.session, next);
        self.previews.forget_refused();
        let reader_changed = self.session.signer != prev.signer
            || self.session.endpoint != prev.endpoint
            || self.session.chain_id != prev.chain_id;
        let account_changed = self.session.account != prev.account;
        let reader_replaced = reader_changed || account_changed;
        if reader_replaced {
            self.reads.reset();
            self.origins.facts = Default::default();
            self.quotes.clear();
            self.forget_files();
            self.previews = Default::default();
            self.left.clear();
            for draft in self.drafts.values_mut() {
                draft.quote_preview = None;
            }
        }
        if reader_changed || account_changed {
            let account = self.session.account;
            if let Some(room) = &mut self.room {
                room.reader = account;
                room.closed.clear();
            }
            if prev.connected && self.session.connected {
                self.refresh(cx);
            }
        }
        if reader_replaced {
            self.typing = Default::default();
        }
        if reader_changed {
            self.load_names(cx);
            self.load_avatars(cx);
            self.load_emojis(cx);
            self.load_stored(cx);
        }
        if reader_replaced {
            self.reader_changed(cx);
        }
        if reader_changed {
            self.specs = Default::default();
        }
        if self.session.connected && (reader_changed || !prev.connected) {
            self.load_kept(cx);
        }
        if !prev.connected && self.session.connected {
            self.refresh(cx);
        }
    }

    pub(crate) fn visibility_changed(&mut self, visible: bool, cx: &mut Context<Self>) {
        if !visible {
            self.opening = None;
        }
        if self.reads.visible == visible {
            return;
        }
        self.reads.visible = visible;
        if !visible {
            self.reads.reset();
        }
        cx.notify();
        if visible && self.session.connected {
            self.read_head(cx);
        }
    }

    // The roster's names and every agent that narrowed whom it answers,
    // read again with the ones on screen kept.
    pub(crate) fn load_names(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        if self.names.ready().is_none() {
            let kept = view::store::get::<Vec<identity::Account>>(&host, KEPT_ROSTER);
            cx.land(kept, |chat, kept, cx| {
                let Ok(Some(accounts)) = kept else {
                    return;
                };
                let seeded = conversations::view::Names::from_accounts(accounts);
                chat.names = match std::mem::take(&mut chat.names) {
                    Loadable::Loading(read) => Loadable::Reloading(seeded, read),
                    Loadable::Idle | Loadable::Failed(_) => Loadable::Ready(seeded),
                    shown => shown,
                };
                cx.notify();
            })
            .detach();
        }
        cx.load(self, roster(host.clone()), |chat| &mut chat.names);
        cx.load(self, ownerships(host), |chat| &mut chat.ownerships);
    }

    // Each account's picture, read again; what is on screen stays until a
    // different set lands.
    pub(crate) fn load_avatars(&mut self, cx: &mut Context<Self>) {
        if self.faces.pictures.is_none() {
            self.faces.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        }
        let host = cx.host();
        let read = identity::view::avatars(move |ask| host.query(ask));
        cx.land(read, |chat, read, cx| match read {
            Ok(avatars) => {
                if *chat.faces.avatars != avatars {
                    chat.faces.avatars = std::rc::Rc::new(avatars);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the pictures", &refusal),
        })
        .detach();
    }

    /// The reader's account number, as the host resolved it.
    pub(crate) fn my_account(&self) -> Option<u64> {
        self.session.account
    }

    /// The principal chat writes the reader as: their account; none while their
    /// key holds none, since only an account writes.
    pub(crate) fn me(&self) -> Option<Principal> {
        Principal::writer(self.my_account())
    }

    /// The reader, as a query's `viewer`.
    pub(crate) fn viewer(&self) -> Vec<Principal> {
        self.me().into_iter().collect()
    }

    pub(crate) fn holds_account(&self) -> bool {
        self.me().is_some()
    }

    /// Why the reader may not write in the open room; none when they may.
    pub(crate) fn write_gate(&self) -> Option<Gate> {
        if !self.holds_account() {
            return Some(match &self.key {
                Some(KeyState::Open(_) | KeyState::Absent) => Gate::NoAccount,
                Some(KeyState::Closed | KeyState::Password | KeyState::Locked) => Gate::Locked,
                Some(KeyState::Failed(_)) => Gate::Failed,
                Some(KeyState::Opening) | None => Gate::Opening,
            });
        }
        let room = self.room.as_ref()?;
        let sealed_unheard = self.sealed(&room.id) && !self.reads.hears;
        if sealed_unheard {
            return Some(Gate::Sealed);
        }
        let access = room.access.ready()?.as_ref()?;
        (access.posting == conversations::Posting::Closed).then_some(Gate::Closed)
    }

    pub(crate) fn may_write(&self) -> bool {
        self.write_gate().is_none()
    }

    // why the agent `principal` would give the reader no answer (`crate::names::unanswered`)
    pub(crate) fn unanswered(&self, principal: &Principal) -> Option<&'static str> {
        let names = self.names.ready()?;
        let ownerships = self.ownerships.ready()?;
        crate::names::unanswered(names, ownerships, principal, self.my_account()?)
    }
}
