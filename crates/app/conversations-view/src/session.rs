//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat_contract::Principal;
use conversations_contract::view::Names;
use view::methods::KeyState;
use view::prelude::*;

use crate::Conversation;
use crate::queries::{KEPT_ROSTER, accounts, ownerships};

/// The network and the reader this view has asked for since it opened: each is asked for whole
/// once, and from then on what moved is the feeds' to say.
#[derive(Default)]
pub(crate) struct Begun {
    network: Option<String>,
    reader: Option<(String, Option<u64>)>,
}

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
        let reader_changed = network_changed
            || self.session.signer != prev.signer
            || self.session.account != prev.account;
        if network_changed {
            self.begun.network = None;
            self.roster = Reread::default();
            self.fences = Default::default();
        }
        if reader_changed {
            self.begun.reader = None;
            self.reader_replaced(cx);
        }
        let begins = self.begin_reads(cx);
        if begins {
            self.follow_room(cx);
            self.refresh(cx);
        }
    }

    fn reader_replaced(&mut self, cx: &mut Context<Self>) {
        self.reads.reset();
        self.origins.facts = Default::default();
        self.quotes.clear();
        self.forget_files();
        self.previews = Default::default();
        self.left.clear();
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

    /// Asks for what this view has not asked for yet of the session's network and reader, once
    /// connected; whether it began for another reader.
    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.session.connected {
            return false;
        }
        let network = Some(self.session.chain_id.clone());
        if self.begun.network != network {
            self.begun.network = network;
            self.load_names(cx);
            self.load_emojis(cx);
            self.load_stored(cx);
        }
        let reader = Some((self.session.signer.clone(), self.session.account));
        let begins = self.begun.reader != reader;
        if begins {
            self.begun.reader = reader;
            self.load_kept(cx);
        }
        begins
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

    pub(crate) fn load_names(&mut self, cx: &mut Context<Self>) {
        self.read_roster(cx);
        self.read_narrowed(cx);
    }

    // The names as this device last held them, until the roster lands.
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
                chat.names = Loadable::Ready(Names::from_accounts(accounts));
                cx.notify();
            }
        })
        .detach();
    }

    /// Identity's block: the accounts it wrote are read alone, each put in its place.
    pub(crate) fn identity_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(change) = change else {
            return self.load_names(cx);
        };
        for number in identity_contract::written::accounts(&change.keys) {
            let read = cx.host().query(identity_contract::ask::Get { number });
            cx.land(read, move |chat, read, cx| match read {
                Ok(account) => chat.account_landed(number, account, cx),
                Err(refusal) => cx.log_refused("an account", &refusal),
            })
            .detach();
        }
        for account in identity_contract::written::answers(&change.keys) {
            let read = cx.host().query(identity_contract::ask::Answers { account });
            cx.land(read, move |chat, read, cx| match read {
                Ok(answers) => chat.answers_landed(account, answers, cx),
                Err(refusal) => cx.log_refused("whom an agent answers", &refusal),
            })
            .detach();
        }
    }

    fn account_landed(
        &mut self,
        number: u64,
        account: Option<identity_contract::Account>,
        cx: &mut Context<Self>,
    ) {
        let Some(roster) = self.roster.ready_mut() else {
            return self.read_roster(cx);
        };
        if !roster.put(number, account) {
            return;
        }
        if roster.unnamed().is_empty() {
            self.roster_landed(cx);
        } else {
            self.read_roster(cx);
        }
    }

    fn answers_landed(
        &mut self,
        account: u64,
        answers: Option<identity_contract::Ownership>,
        cx: &mut Context<Self>,
    ) {
        let Some(ownerships) = self.ownerships.ready_mut() else {
            return self.read_narrowed(cx);
        };
        match answers {
            None | Some(identity_contract::Ownership::Anyone) => ownerships.remove(&account),
            Some(ownership) => ownerships.insert(account, ownership),
        };
        cx.notify();
    }

    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut chat.roster,
            |chat, cx| accounts(cx.host(), chat.roster.ready().cloned()),
            Self::read_roster,
            Self::roster_landed,
        );
    }

    // Whom each agent of the roster answers, read again with what is on screen kept.
    fn read_narrowed(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |chat| &mut chat.ownerships,
            |_, cx| ownerships(cx.host()),
            Self::read_narrowed,
        );
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.roster.refused().or(self.roster.failed()) {
            cx.log_refused("the names", refusal);
        }
        let Some(roster) = self.roster.ready() else {
            let refused = self.roster.failed().cloned();
            if let (Some(refusal), None) = (refused, self.names.ready()) {
                self.names = Loadable::Failed(refusal);
                cx.notify();
            }
            return;
        };
        let (names, avatars) = (roster.names(), roster.avatars());
        if *self.faces.avatars != avatars {
            self.faces.avatars = std::rc::Rc::new(avatars);
            cx.notify();
        }
        if self.names.ready() != Some(&names) {
            view::store::set(&cx.host(), KEPT_ROSTER, Some(&roster.rows().to_vec()));
            self.names = Loadable::Ready(names);
            cx.notify();
            self.names_moved(cx);
        }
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
