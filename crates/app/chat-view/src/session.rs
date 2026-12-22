//! Who reads: the session the host hands over (the seated key and the
//! account it holds), and what that lets them do in the open room.
use chat_contract::{Kind, Principal, Standing};
use conversations_contract::view::Names;
use view::methods::KeyState;
use view::prelude::*;

use crate::Chat;
use crate::choices::{Choice, choices};
use crate::queries::{accounts, narrowed};

const KEPT_ROSTER: &str = "roster";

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
        let account_changed = self.session.account != prev.account;
        let reader_changed = self.session.signer != prev.signer || account_changed;
        if network_changed {
            self.begun.network = None;
            self.roster = Reread::default();
        }
        if network_changed || reader_changed {
            self.begun.reader = None;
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
        self.listening.clear();
        self.posted.clear();
        self.listening_asked = false;
        *self.choices = Loadable::Idle;
        *self.managed_choices = Loadable::Idle;
        self.channels = Loadable::Idle;
        self.beside = Default::default();
        self.reading_channels = None;
        self.moved_channels = Default::default();
        self.reads.boundary = 0;
        self.reads.entering = self.reads.visible;
        self.reads.places = Default::default();
        self.create = None;
    }

    /// Asks for what this view has not asked for yet of the session's network and reader, once
    /// connected.
    pub(crate) fn begin_reads(&mut self, cx: &mut Context<Self>) {
        if !self.session.connected {
            return;
        }
        let network = Some(self.session.chain_id.clone());
        if self.begun.network != network {
            self.begun.network = network;
            self.load_names(cx);
            self.load_stored(cx);
        }
        let reader = Some((self.session.signer.clone(), self.session.account));
        if self.begun.reader != reader {
            self.begun.reader = reader;
            self.read_device(cx);
            self.load_kept(cx);
            self.load_channels(cx);
            self.read_room(cx);
            if self.details.is_some() {
                self.load_choices(cx);
            }
            self.load_member_counts(cx);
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

    pub(crate) fn load_names(&mut self, cx: &mut Context<Self>) {
        self.read_roster(cx);
        self.read_narrowed(cx);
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
            chat.names = Loadable::Ready(Names::from_accounts(accounts));
            cx.notify();
            chat.settle(crate::settle::Moved::NAMES, cx);
        })
        .detach();
    }

    pub(crate) fn identity_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let me = self.my_account();
        let devices = me.filter(|me| crate::sealing::identity_moved(change, *me, &self.stored));
        if devices.is_some() {
            self.keep_devices(false, cx);
            let open = self.room.as_ref().map(|room| room.id.clone());
            if let Some(id) = open.filter(|id| self.sealed(id)) {
                self.read_seal(id, cx);
            }
        }
        let Some(change) = change else {
            return self.load_names(cx);
        };
        for number in identity_contract::written::accounts(&change.keys) {
            let read = cx.host().query(identity_contract::ask::Get { number });
            cx.land(read, move |chat, read, cx| match read {
                Ok(account) => {
                    let Some(roster) = chat.roster.ready_mut() else {
                        return chat.read_roster(cx);
                    };
                    if !roster.put(number, account) {
                        return;
                    }
                    if roster.unnamed().is_empty() {
                        chat.roster_landed(cx);
                    } else {
                        chat.read_roster(cx);
                    }
                }
                Err(refusal) => cx.log_refused("an account", &refusal),
            })
            .detach();
        }
        for account in identity_contract::written::answers(&change.keys) {
            let read = cx.host().query(identity_contract::ask::Answers { account });
            cx.land(read, move |chat, read, cx| match read {
                Ok(answers) => chat.answers_put(account, answers, cx),
                Err(refusal) => cx.log_refused("whom an agent answers", &refusal),
            })
            .detach();
        }
    }

    fn answers_put(
        &mut self,
        account: u64,
        answers: Option<identity_contract::Ownership>,
        cx: &mut Context<Self>,
    ) {
        let Some(ownerships) = self.ownerships.ready_mut() else {
            return;
        };
        let moved = match answers {
            None | Some(identity_contract::Ownership::Anyone) => {
                ownerships.remove(&account).is_some()
            }
            Some(ownership) => {
                let held = ownerships.insert(account, ownership.clone());
                held.as_ref() != Some(&ownership)
            }
        };
        if moved {
            cx.notify();
        }
    }

    pub(crate) fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut chat.roster,
            |chat, cx| {
                let held = chat.roster.ready().cloned();
                accounts(cx.host(), held)
            },
            Self::read_roster,
            Self::roster_landed,
        );
    }

    fn read_narrowed(&mut self, cx: &mut Context<Self>) {
        cx.land(narrowed(cx.host()), Self::narrowed_landed).detach();
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.roster.refused().or(self.roster.failed()) {
            cx.log_refused("the names", refusal);
        }
        let Some(roster) = self.roster.ready() else {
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
            self.settle(crate::settle::Moved::NAMES, cx);
        }
    }

    fn narrowed_landed(
        &mut self,
        rows: Result<Vec<(u64, identity_contract::Ownership)>, Error>,
        cx: &mut Context<Self>,
    ) {
        let rows = match rows {
            Ok(rows) => rows,
            Err(refusal) => {
                cx.log_refused("whom each agent answers", &refusal);
                if self.ownerships.ready().is_none() {
                    self.ownerships = Loadable::Failed(refusal);
                }
                return cx.notify();
            }
        };
        let ownerships = rows.into_iter().collect();
        if self.ownerships.ready() != Some(&ownerships) {
            self.ownerships = Loadable::Ready(ownerships);
            cx.notify();
        }
    }

    // The open direct room's other person's picture, once read.
    pub(crate) fn dm_peer_picture(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<std::sync::Arc<view::Image>> {
        let room = self.room.as_ref()?;
        let peer = crate::names::dm_peer_of(self.my_account()?, &room.id)?;
        self.faces.of(peer, cx)
    }

    /// What the reader chose for each room's notices, read again.
    pub(crate) fn load_choices(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            *self.choices = Loadable::Idle;
            *self.managed_choices = Loadable::Idle;
            return;
        };
        cx.reread(
            self,
            |chat| &mut chat.choices,
            move |_, cx| choices(cx.host(), me),
            Self::load_choices,
        );
        cx.reread(
            self,
            |chat| &mut chat.managed_choices,
            move |chat, cx| {
                let known = chat.names.ready().map(|names| managed_by(names, me));
                managed_choices(cx.host(), me, chat.room_id(), known)
            },
            Self::load_choices,
        );
    }

    pub(crate) fn load_listening(&mut self, cx: &mut Context<Self>) {
        if self.my_account().is_none() {
            return;
        }
        self.listening_asked = true;
        self.read_listening(cx);
        self.read_posted(cx);
    }

    pub(crate) fn read_listening(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let read = crate::queries::listening(cx.host(), me);
        cx.land(read, move |chat, read, cx| match read {
            _ if chat.my_account() != Some(me) => {}
            Ok(rooms) => {
                let rooms: std::collections::BTreeSet<String> = rooms.into_iter().collect();
                if rooms != chat.listening {
                    chat.listening = rooms;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the rooms listened to", &refusal),
        })
        .detach();
    }

    pub(crate) fn read_posted(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let posted = crate::queries::posted_in(cx.host(), me);
        cx.land(posted, move |chat, read, cx| match read {
            _ if chat.my_account() != Some(me) => {}
            Ok(rooms) => {
                let rooms: std::collections::BTreeSet<String> = rooms.into_iter().collect();
                if rooms != chat.posted {
                    chat.posted = rooms;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the rooms written in", &refusal),
        })
        .detach();
    }

    pub(crate) fn lists_written(&mut self, me: u64, keys: &[Vec<u8>], cx: &mut Context<Self>) {
        let posted = conversations_contract::view::posted_in_written(keys, me, &self.stored);
        let written_in = posted
            .iter()
            .filter_map(|room| chat_contract::room_of(&room.key()));
        let before = self.posted.len();
        self.posted.extend(written_in);
        if self.posted.len() != before {
            cx.notify();
        }
        for resource in conversations_contract::view::listening_written(keys, me, &self.stored) {
            let Some(room) = chat_contract::room_of(&resource.key()) else {
                continue;
            };
            let chosen = conversations_contract::ask::Chosen {
                account: me,
                resource,
            };
            let read = cx.host().query(chosen);
            cx.land(read, move |chat, read, cx| match read {
                _ if chat.my_account() != Some(me) => {}
                Ok((listening, _)) => {
                    let moved = match listening {
                        true => chat.listening.insert(room),
                        false => chat.listening.remove(&room),
                    };
                    if moved {
                        cx.notify();
                    }
                }
                Err(refusal) => cx.log_refused("the rooms listened to", &refusal),
            })
            .detach();
        }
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

async fn managed_choices(
    host: Host,
    reader: u64,
    room: String,
    known: Option<Vec<u64>>,
) -> Result<Vec<(u64, Choice)>, Error> {
    if room.is_empty() || chat_contract::is_direct(&room) {
        return Ok(Vec::new());
    }
    let accounts = match known {
        Some(accounts) => accounts,
        None => managed_by(&crate::queries::roster(host.clone()).await?, reader),
    };
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let asked = conversations_contract::ask::ChosenBy {
        resource: crate::place::resource(&room),
        accounts,
    };
    let chosen = host.query(asked).await?;
    Ok(chosen
        .into_iter()
        .map(|chosen| (chosen.account, Choice::of(chosen.listening, chosen.notices)))
        .collect())
}
