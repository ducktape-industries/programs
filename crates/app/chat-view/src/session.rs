//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat_contract::{Kind, Principal, Standing};
use conversations_contract::view::Names;
use view::faces::Wearer;
use view::methods::KeyState;
use view::prelude::*;

use crate::Chat;
use crate::choices::{Choice, choices};
use crate::queries::{named_accounts, narrowed};

const KEPT_ROSTER: &str = "roster";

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
        if next == self.session {
            return;
        }
        cx.notify();
        let prev = std::mem::replace(&mut self.session, next);
        let network_changed = self.session.chain_id != prev.chain_id;
        let reader_changed =
            (&self.session.signer, self.session.account) != (&prev.signer, prev.account);
        if network_changed {
            self.roster = Reread::default();
            self.ownerships = Reread::default();
        }
        if network_changed || reader_changed {
            self.reader_replaced();
            self.rooms_moved(cx);
        }
        self.begin_reads(cx);
        self.settle(crate::settle::Moved::SESSION, cx);
    }

    fn reader_replaced(&mut self) {
        self.frames.forget_stood();
        let account = self.session.account;
        if let Some(room) = &mut self.room {
            room.reader = account;
        }
        self.channels = Reread::default();
        self.spoken = Reread::default();
        self.choices = Reread::default();
        self.managed_choices = Reread::default();
        self.reads.boundary = 0;
        self.reads.entering = self.reads.visible;
        self.reads.places = Default::default();
        self.create = None;
    }

    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        if self.roster.rests() {
            self.read_roster(cx);
            self.read_narrowed(cx);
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
        self.settle(crate::settle::Moved::PLACE, cx);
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
            if chat.names.ready().is_some() {
                return;
            }
            chat.faces.list(&accounts);
            chat.names = Loadable::Ready(Names::from_accounts(accounts));
            cx.notify();
            chat.settle(crate::settle::Moved::NAMES, cx);
        })
        .detach();
    }

    pub(crate) fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut chat.roster,
            |_, reading| named_accounts(reading.host()),
            Self::read_roster,
            Self::roster_landed,
        );
    }

    fn read_narrowed(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |chat| &mut chat.ownerships,
            |_, reading| {
                let rows = narrowed(reading.host());
                async move { Ok(rows.await?.into_iter().collect()) }
            },
            Self::read_narrowed,
        );
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.roster.refused().or(self.roster.failed()) {
            cx.log_refused("the names", refusal);
        }
        let Some(roster) = self.roster.ready() else {
            return;
        };
        let names =
            Names::from_accounts(roster.accounts.iter().cloned()).with_links(&roster.linked);
        if self.faces.list(&roster.accounts) {
            cx.notify();
        }
        if self.names.ready() != Some(&names) {
            view::store::set(&cx.host(), KEPT_ROSTER, Some(&roster.accounts));
            self.names = Loadable::Ready(names);
            cx.notify();
            self.settle(crate::settle::Moved::NAMES, cx);
        }
    }

    // The open direct room's other person's face.
    pub(crate) fn dm_peer_face(&self, cx: &mut Context<Self>) -> Wearer {
        let peer = || {
            let names = self.names.ready()?;
            crate::names::direct_peer_of(names, self.my_account()?, &self.room.as_ref()?.id)
        };
        peer().map_or_else(Wearer::unknown, |peer| self.faces.by(&peer, cx))
    }

    // The reader's own face, on the phone's first page.
    pub(crate) fn reader_face(&self, cx: &mut Context<Self>) -> Wearer {
        self.my_account()
            .map_or_else(Wearer::unknown, |me| self.faces.of(me, cx))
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

    fn read_managed_choices(&mut self, me: u64, cx: &mut Context<Self>) {
        let Some(names) = self.names.ready() else {
            return;
        };
        let room = self.room_id();
        let accounts = match room.is_empty() || chat_contract::is_direct(&room) {
            true => Vec::new(),
            false => managed_by(names, me),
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
        let Some(me) = self.my_account().filter(|_| self.details.is_some()) else {
            self.choices.rest();
            self.managed_choices.rest();
            return;
        };
        if self.choices.rests() {
            self.read_choices(cx);
        }
        self.read_managed_choices(me, cx);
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
        me.and_then(|me| self.names.ready()?.name(&me).map(str::to_owned))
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

    // why the agent `principal` would give the reader no answer (`crate::names::unanswered`)
    pub(crate) fn unanswered(&self, principal: &Principal) -> Option<&'static str> {
        let names = self.names.ready()?;
        let ownerships = self.ownerships.ready()?;
        crate::names::unanswered(names, ownerships, principal, self.my_account()?)
    }
}

fn managed_by(names: &Names, reader: u64) -> Vec<u64> {
    let managed = |number: &u64| {
        matches!(
            names.kind(&Principal::Account(*number)),
            Some(Kind::Program { manager, standing: Standing::Active, .. }) if *manager == reader
        )
    };
    names.people().filter(managed).collect()
}
