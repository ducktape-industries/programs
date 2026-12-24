//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat_contract::Principal;
use view::accounts::Accounts;
use view::faces::Wearer;
use view::methods::KeyState;
use view::prelude::*;

use crate::Chat;
use crate::choices::{Choice, choices};
use crate::queries::managed;

/// Why the reader may not write in the open room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    /// every write is an account's: a key that holds none only reads
    NoAccount,
    /// no key is seated on this device: it reads until the host unlocks one
    Locked,
    // the host is opening the key: nothing is drawn until it opens or fails
    Opening,
    // the key could not be opened; why is `Chat::key`'s
    Failed,
    Archived,
    /// members-only, and they are not on the roster
    NotMember,
}

impl Chat {
    pub(crate) fn key_changed(&mut self, key: KeyState, cx: &mut Context<Self>) {
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            cx.notify();
        }
    }

    pub(crate) fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        if !self.session_heard {
            self.session_heard = true;
            cx.notify();
        }
        let somebody_else = self.whose.changes(&next);
        if next == self.session {
            return;
        }
        cx.notify();
        let prev = std::mem::replace(&mut self.session, next);
        let network_changed = self.session.chain_id != prev.chain_id;
        let reader_changed =
            (&self.session.signer, self.session.account) != (&prev.signer, prev.account);
        let left_a_network = network_changed && !prev.chain_id.is_empty();
        if left_a_network {
            self.follow_accounts(cx);
        }
        let connected = self.session.connected && !prev.connected;
        if connected {
            self.accounts.ask_again();
        }
        if network_changed || reader_changed {
            self.reader_replaced(somebody_else, cx);
        }
        self.begin_reads(cx);
    }

    fn reader_replaced(&mut self, somebody_else: bool, cx: &mut Context<Self>) {
        self.frames.forget_stood();
        self.seals_replaced();
        self.waits_replaced(somebody_else, cx);
        let account = self.session.account;
        if let Some(room) = &mut self.room {
            room.reader = account;
        }
        self.channels = Reread::default();
        self.spoken = Reread::default();
        self.choices = Reread::default();
        self.managed = Reread::default();
        self.managed_choices = Reread::default();
        self.reads.boundary = 0;
        self.reads.entering = self.reads.visible;
        self.reads.places = Default::default();
        self.search.hits = Loadable::Idle;
        self.search.paging = None;
        if somebody_else {
            self.create = None;
        }
    }

    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        if self.channels.rests() {
            self.follow_device(cx);
            self.load_kept(cx);
            self.read_channels(cx);
            self.read_room(cx);
        }
    }

    pub(crate) fn visibility_changed(&mut self, visible: bool, cx: &mut Context<Self>) {
        if !visible && self.create.take().is_some() {
            cx.notify();
        }
        if self.reads.visible == visible {
            return;
        }
        self.reads.visible = visible;
        self.reads.entering = visible;
        self.take_entry(cx);
    }

    pub(crate) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |chat| &mut chat.accounts,
            |chat, cx| chat.fences.screens().wear(chat.accounts.faces(), cx),
        );
    }

    // The open direct room's other person's face.
    pub(crate) fn dm_peer_face(&self) -> Wearer {
        let peer = || {
            let names = self.names();
            crate::names::direct_peer_of(names, self.my_account()?, &self.room.as_ref()?.id)
        };
        peer().map_or_else(Wearer::unknown, |peer| self.faces().by(&peer))
    }

    // The reader's own face, on the phone's first page.
    pub(crate) fn reader_face(&self) -> Wearer {
        self.my_account()
            .map_or_else(Wearer::unknown, |me| self.faces().of(me))
    }

    fn read_choices(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        cx.reread(
            self,
            |chat| &mut chat.choices,
            move |_, reading| choices(reading.host(), me),
            Self::read_choices,
        );
    }

    fn read_managed(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        cx.reread_then(
            self,
            |chat| &mut chat.managed,
            move |_, reading| managed(reading.host(), me),
            Self::read_managed,
            Self::read_managed_choices,
        );
    }

    fn read_managed_choices(&mut self, cx: &mut Context<Self>) {
        let Some(agents) = self.managed.ready() else {
            return;
        };
        let room = self.room_id();
        let accounts = match room.is_empty() || chat_contract::is_direct(&room) {
            true => Vec::new(),
            false => agents.clone(),
        };
        if accounts.is_empty() {
            self.managed_choices = Reread::from(Loadable::Ready(Vec::new()));
            return;
        }
        let resource = crate::place::resource(&room);
        cx.stand(
            self,
            |chat| &mut chat.managed_choices,
            conversations_contract::ask::ChosenBy { resource, accounts },
            |chosen| {
                (chosen.into_iter())
                    .map(|chosen| {
                        let choice = Choice::of(chosen.listening, chosen.notices);
                        (chosen.account, choice)
                    })
                    .collect()
            },
            |_, _| {},
        );
    }

    pub(crate) fn settle_choices(&mut self, cx: &mut Context<Self>) {
        let reads = self.my_account().is_some() && self.details.is_some();
        if !reads {
            self.choices.rest();
            self.managed.rest();
            self.managed_choices.rest();
            return;
        }
        if self.choices.rests() {
            self.read_choices(cx);
        }
        match self.managed.rests() {
            true => self.read_managed(cx),
            false => self.read_managed_choices(cx),
        }
    }

    pub(crate) fn load_channels(&mut self, cx: &mut Context<Self>) {
        self.channels = Reread::default();
        self.read_channels(cx);
    }

    /// The network the session is on, by its label (`<label>#<salt>`).
    pub(crate) fn network(&self) -> &str {
        let chain = self.session.chain_id.as_str();
        chain.split_once('#').map_or(chain, |(label, _)| label)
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

    /// The reader's account name for the first page's avatar, as the
    /// roster names it (Expo `chat/index.tsx:110`, `connection.account.name`);
    /// empty until the session and the roster both say who the reader is.
    pub(crate) fn reader_name(&self) -> String {
        let me = self.me();
        me.and_then(|me| self.names().name(&me).map(str::to_owned))
            .unwrap_or_default()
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
        let info = self.room_info()?;
        if info.channel.archived {
            return Some(Gate::Archived);
        }
        let me = self.me()?;
        let seated = self
            .room
            .as_ref()
            .and_then(|room| room.members.ready())
            .is_some_and(|members| members.iter().any(|m| m.principal == me));
        (!info.channel.admits(&me, seated)).then_some(Gate::NotMember)
    }

    pub(crate) fn unanswered(&self, principal: &Principal) -> Option<&'static str> {
        let face = self.names().face(principal)?;
        mention_view::roster::unanswered(face, self.my_account()?)
    }
}
