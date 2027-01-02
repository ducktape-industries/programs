//! Chat's notifier: the names and rooms, followed for the sidebar's
//! `notify.lists`, `notify.folder_lists` and `notify.titles` (`lists.rs`), where a room never
//! read begins (`origins.rs`), and this device kept among its account's others, so that a new one
//! reads the sealed rooms an older one is in (`devices_sealed::Devices`). Chat's notices are
//! sidebar's, from attribution's changes, and where each room was read is the host's (README).
use crate::ChannelInfo;
use crate::member::Rooms;
use crate::queries::Peers;
use chat_contract::Principal;
use conversations_sealed::{Devices, Sealed};
use view::Notifier;
use view::accounts::Names;
use view::prelude::*;

#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    peers: Peers,
    names: Reread<Names>,
    rooms: Reread<Vec<ChannelInfo>>,
    lists: lists::Lists,
    origins: origins::Origins,
    devices: Option<Entity<Devices<Sealed<Rooms>>>>,
}

impl Notifier for ChatNotices {
    const NAME: &'static str = crate::sentences::chat.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Chain,
        // this device's member of the account's group for chat
        Capability::Key,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        Self::follow_list_asks(cx);
        Self {
            devices: Some(cx.new(Devices::keep)),
            ..Self::default()
        }
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ChatNotices::NAME));
}

impl ChatNotices {
    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let network_changed = next.chain_id != self.session.chain_id;
        let reader_changed =
            (&next.signer, next.account) != (&self.session.signer, self.session.account);
        self.session = next.clone();
        if network_changed {
            *self = Self {
                session: next,
                lists: std::mem::take(&mut self.lists).kept(),
                devices: self.devices.take(),
                ..Self::default()
            };
        } else if reader_changed {
            self.rooms = Reread::default();
            self.peers = Peers::default();
            self.names = Reread::default();
            self.lists = std::mem::take(&mut self.lists).kept();
            self.origins = origins::Origins::default();
            self.lists_moved(cx);
        }
        if !self.session.connected {
            return;
        }
        self.settle_origins(cx);
        if self.rooms.rests() {
            self.read_rooms(cx);
        }
    }

    pub(crate) fn reader(&self) -> Option<Principal> {
        Principal::writer(self.session.account)
    }

    fn name_peers(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rooms) = self.rooms.ready() else {
            return false;
        };
        let titled = self.lists.rooms_titled();
        let held = rooms.iter().map(|info| info.channel.id.as_str());
        let rooms = held.chain(titled.iter().map(String::as_str));
        let peers = self.session.account.map(|me| Peers::of(me, rooms));
        let peers = peers.unwrap_or_default();
        let named = !self.names.rests() && self.peers.covers(&peers);
        if !named {
            self.peers = peers;
            self.read_names(cx);
        }
        !named
    }

    fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |notices| &mut notices.names,
            |notices, reading| notices.peers.clone().names(reading.host()),
            Self::read_names,
            |notices, cx| {
                if let Some(refusal) = notices.names.failed().or(notices.names.refused()) {
                    log_refused(cx, "the names", refusal);
                }
                notices.lists_moved(cx);
            },
        );
    }

    fn read_rooms(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |notices| &mut notices.rooms,
            |notices, reading| crate::queries::channels(reading.host(), notices.reader()),
            Self::read_rooms,
            |notices, cx| {
                if let Some(refusal) = notices.rooms.failed().or(notices.rooms.refused()) {
                    log_refused(cx, "the rooms", refusal);
                }
                notices.settle_origins(cx);
                if !notices.name_peers(cx) {
                    notices.lists_moved(cx);
                }
            },
        );
    }
}

mod lists;
mod origins;
#[cfg(test)]
mod tests;
