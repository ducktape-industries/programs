//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use conversations_contract::Principal;
use view::accounts::{Accounts, Found};
use view::methods::KeyState;
use view::nobody::Nobody;
use view::prelude::*;

use crate::composer::Target;
use crate::queries;
use crate::{Conversation, Pane};

/// Why the reader may not write in the open room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    /// every write is an account's, and none is here
    Nobody(Nobody),
    /// the app has not said who reads: nothing is drawn until it does
    Opening,
    /// its program takes no more posts
    Closed,
    Sealed,
    /// a thread from before the place sealed what is written to an agent
    NoThreads,
}

impl Gate {
    /// What the way to Account is called where this gate is opened there.
    pub(crate) fn way(&self, cx: &App) -> Option<&'static str> {
        match self {
            Gate::Nobody(nobody) => nobody.way(cx),
            Gate::Opening | Gate::Closed | Gate::Sealed | Gate::NoThreads => None,
        }
    }

    /// Whether nothing is drawn where a message is written: nobody is known yet to be kept from it, or whoever is
    /// here only reads.
    pub(crate) fn is_silent(&self) -> bool {
        matches!(self, Gate::Opening | Gate::Nobody(Nobody::ReadsOnly))
    }
}

impl Conversation {
    pub(crate) fn key_changed(&mut self, key: KeyState, cx: &mut Context<Self>) {
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            cx.notify();
        }
    }

    pub(crate) fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let was_unread = self.session_unread.take().is_some();
        if was_unread || !self.session_heard {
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
        let left_a_network = network_changed && !prev.chain_id.is_empty();
        if left_a_network {
            self.follow_accounts(cx);
        }
        let reader_replaced = network_changed
            || (&self.session.signer, self.session.account) != (&prev.signer, prev.account);
        if network_changed {
            self.stored_followed = None;
            self.statuses = Default::default();
            self.titles = Default::default();
            self.fences = fence_view::Fences::new(cx);
            self.dress_screens(cx);
            self.away = None;
        }
        if reader_replaced {
            self.reads.reset();
            self.origins = Default::default();
            self.quotes = Default::default();
            self.unfollow_room();
            self.forget_reports();
            self.forget_saved_page();
            self.files_mut().forget();
            self.previews = Default::default();
            self.left.clear();
            self.opened.forget();
            self.seat_writer(prev.account);
            for mut draft in self.drafts.values_mut() {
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
            self.tell_refused_drafts_again();
            self.retry_refused(cx);
        }
    }

    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        if self.stored_followed.is_none() {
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
        match visible {
            true => self.tell_refused_drafts_again(),
            false => {
                self.reads.reset();
                self.let_the_lines_of_work_go();
            }
        }
        self.leaves_once_unseen();
        self.settle_account_drafts(cx);
        cx.notify();
    }

    pub(crate) fn read_names_again(&mut self, cx: &mut Context<Self>) {
        self.accounts.ask_again();
        cx.notify();
    }

    fn retry_refused(&mut self, cx: &mut Context<Self>) {
        self.accounts.ask_again();
        self.statuses.ask_again();
        self.retry_reads(|_| true, cx);
        self.files_held().update(cx, |files, cx| files.retry(cx));
        self.check_deliveries(cx);
    }

    /// A node told a block, so what no node was there to answer is asked again.
    pub(crate) fn retry_unreached(&mut self, cx: &mut Context<Self>) {
        self.retry_reads(view::host::unreached, cx);
        self.retry_seals(cx);
    }

    /// Why the messages of `pane` could not be read.
    pub(crate) fn unread(&self, pane: Pane) -> Option<Error> {
        let room = self.room.as_ref()?;
        match pane.root() {
            None => room.messages.failed().cloned(),
            Some(root) => room.threads.get(root)?.replies.failed().cloned(),
        }
    }

    fn retry_reads(&mut self, again: impl Fn(&Error) -> bool, cx: &mut Context<Self>) {
        let refused = |pane: &Pane| self.unread(*pane).is_some_and(|why| again(&why));
        let refused: Vec<Pane> = self.panes().into_iter().filter(refused).collect();
        for pane in refused {
            self.retry_read(pane, cx);
        }
    }

    pub(crate) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |chat| &mut chat.accounts,
            |chat, cx| {
                chat.dress_screens(cx);
                chat.tell_heard(cx);
            },
        );
        self.people = Found::who_answer();
    }

    fn dress_screens(&self, cx: &mut Context<Self>) {
        self.fences.screens().wear(self.accounts.faces(), cx);
    }

    pub(crate) fn follow_stored(&mut self, cx: &mut Context<Self>) {
        let read = cx.keep(
            |_, reading| queries::stored(reading.host()),
            |chat, read, cx| match read {
                Ok(names) if chat.stored.names != names => {
                    chat.stored.names = names;
                    cx.notify();
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("the renamed programs", &refusal),
            },
        );
        self.stored_followed = Some(read);
    }

    pub(crate) fn follow_seats(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(self, agents_trait::NAME, |chat| &mut chat.agents, |_, _| {});
        cx.follow_seat(
            self,
            abi::role::IDENTITY,
            |chat| &mut chat.accounts_kept,
            Conversation::follow_the_picked,
        );
        cx.follow_seat(
            self,
            harness_provider_trait::NAME,
            |chat| &mut chat.models,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            rooms_trait::NAME,
            |chat| &mut chat.chat,
            Self::rooms_kept,
        );
        self.rooms_kept(cx);
    }

    fn rooms_kept(&mut self, cx: &mut Context<Self>) {
        let keeps_them = self.chat.program().map(str::to_owned);
        if self.stored.chat != keeps_them {
            self.stored.chat = keeps_them;
            cx.notify();
        }
    }

    /// Why nobody reads here yet; none while somebody does.
    pub(crate) fn nobody(&self) -> Option<Nobody> {
        let session = &self.session;
        Nobody::of(&session.chain_id, session.account, self.key.as_ref())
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
            return Some(self.nobody().map_or(Gate::Opening, Gate::Nobody));
        }
        let room = self.room.as_ref()?;
        let sealed_unheard = self.sealed(&room.id) && !self.reads.hears;
        if sealed_unheard {
            return Some(Gate::Sealed);
        }
        let access = room.access.ready()?.as_ref()?;
        (access.posting == conversations_contract::Posting::Closed).then_some(Gate::Closed)
    }

    /// Why the reader may not write `target`; none when they may.
    pub(crate) fn write_gate_to(&self, target: &Target) -> Option<Gate> {
        let Target::Post { channel, thread } = target else {
            return self.write_gate();
        };
        let has_no_threads = thread.is_some() & self.seals_to_an_agent(channel);
        let of_the_thread = || has_no_threads.then_some(Gate::NoThreads);
        self.write_gate().or_else(of_the_thread)
    }

    pub(crate) fn may_write(&self) -> bool {
        self.write_gate().is_none()
    }

    /// Whether no key opens here, so what needs an account is left out where a member's is drawn dim.
    pub(crate) fn only_reads(&self) -> bool {
        self.write_gate() == Some(Gate::Nobody(Nobody::ReadsOnly))
    }

    /// Whether the reader writes messages here: what a card shows is there to read and has no field,
    /// since a press on the card opens the place, which has one.
    pub(crate) fn writes_here(&self) -> bool {
        self.may_write() & !self.inline
    }
}
