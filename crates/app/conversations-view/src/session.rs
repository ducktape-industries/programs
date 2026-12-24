//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat_contract::Principal;
use view::methods::KeyState;
use view::prelude::*;

use crate::queries::{self, KEPT_ROSTER};
use crate::{Conversation, Pane};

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
        let network_changed = self.session.chain_id != prev.chain_id;
        let reader_replaced = network_changed
            || (&self.session.signer, self.session.account) != (&prev.signer, prev.account);
        if network_changed {
            self.roster = Reread::default();
            self.ownerships = Reread::default();
            self.statuses = Default::default();
            self.titles = Default::default();
            self.fences = Default::default();
            self.away = None;
        }
        if reader_replaced {
            self.reads.reset();
            self.origins = Default::default();
            self.quotes = Default::default();
            self.unfollow_room();
            self.forget_reports();
            self.forget_files();
            self.previews = Default::default();
            self.left.clear();
            self.opened.forget();
            self.seat_writer(prev.account);
            for draft in self.drafts.values_mut() {
                draft.quote_preview = None;
            }
            let account = self.session.account;
            if let Some(room) = &mut self.room {
                room.reader = account;
                room.closed.clear();
            }
            self.typing = Default::default();
            self.keep_settled(cx);
            self.reader_changed(cx);
        }
        self.begin_reads(cx);
        let joined = !prev.connected && self.session.connected;
        if joined {
            self.retry_refused(cx);
        }
    }

    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        if self.roster.rests() {
            self.load_names(cx);
            self.follow_emojis(cx);
            self.follow_stored(cx);
        }
        if self.session.begins_after(&self.began) {
            self.began = self.session.clone();
            self.records.ask_again();
            self.load_kept(cx);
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
    }

    fn retry_refused(&mut self, cx: &mut Context<Self>) {
        self.retry_reads(|_| true, cx);
        self.retry_files();
        self.check_deliveries(cx);
    }

    /// A node told a block, so what no node was there to answer is asked again.
    pub(crate) fn retry_unreached(&mut self, cx: &mut Context<Self>) {
        self.retry_reads(view::host::unreached, cx);
    }

    fn retry_reads(&mut self, again: impl Fn(&Error) -> bool, cx: &mut Context<Self>) {
        let refusal = |pane: &Pane| {
            let room = self.room.as_ref()?;
            match pane.root() {
                None => room.messages.failed(),
                Some(root) => room.threads.get(&root)?.replies.failed(),
            }
        };
        let refused = |pane: &Pane| refusal(pane).is_some_and(&again);
        let refused: Vec<Pane> = self.panes().into_iter().filter(refused).collect();
        for pane in refused {
            self.retry_read(pane, cx);
        }
    }

    pub(crate) fn load_names(&mut self, cx: &mut Context<Self>) {
        if self.names.failed().is_some() {
            self.names = Loadable::Idle;
        }
        self.read_roster(cx);
        self.read_ownerships(cx);
        self.read_statuses(cx);
    }

    pub(crate) fn seed_names(&mut self, cx: &mut Context<Self>) {
        if self.names.ready().is_some() {
            return;
        }
        let kept = view::store::get::<Vec<identity_contract::Account>>(&cx.host(), KEPT_ROSTER);
        cx.land(kept, |chat, kept, cx| {
            let Ok(Some(accounts)) = kept else {
                return;
            };
            if chat.names.ready().is_none() {
                chat.faces.list(&accounts);
                chat.names =
                    Loadable::Ready(conversations_contract::view::Names::from_accounts(accounts));
                cx.notify();
            }
        })
        .detach();
    }

    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut chat.roster,
            |_, reading| queries::roster(reading.host()),
            Self::read_roster,
            Self::roster_landed,
        );
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        let refused = self.roster.refused().or(self.roster.failed()).cloned();
        if let Some(refusal) = refused {
            cx.log_refused("the names", &refusal);
            if self.names.ready().is_none() {
                self.names = Loadable::Failed(refusal);
                cx.notify();
            }
        }
        let Some(roster) = self.roster.ready() else {
            return;
        };
        if self.faces.list(&roster.accounts) {
            cx.notify();
        }
        if self.names.ready() != Some(&roster.names) {
            view::store::set(&cx.host(), KEPT_ROSTER, Some(&roster.accounts));
            self.names = Loadable::Ready(roster.names.clone());
            cx.notify();
        }
    }

    fn read_ownerships(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |chat| &mut chat.ownerships,
            |_, reading| queries::ownerships(reading.host()),
            Self::read_ownerships,
        );
    }

    pub(crate) fn follow_stored(&mut self, cx: &mut Context<Self>) {
        let read = cx.keep(
            |_, reading| queries::stored(reading.host()),
            |chat, read, cx| match read {
                Ok(stored) if chat.stored != stored => {
                    chat.stored = stored;
                    cx.notify();
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("the renamed programs", &refusal),
            },
        );
        self.stored_followed = Some(read);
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
        (access.posting == conversations_contract::Posting::Closed).then_some(Gate::Closed)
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
