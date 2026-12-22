//! Inbox: the messages the reader saved, newest saved first, each opening in its room; one taken
//! back out shows Undo in its place while the list stays open.
mod saved;
mod ui;
mod words;

use std::collections::BTreeMap;
use std::rc::Rc;

use chat_contract::Principal;
use conversations_contract::SavedMessage;
use conversations_contract::view::Names;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::ChannelInfo;

pub(crate) const PAGE: u64 = 200;

pub(crate) use crate::Faces;

#[derive(Default, Serialize, Deserialize)]
pub struct Inbox {
    #[serde(skip)]
    pub(crate) me: Option<u64>,
    #[serde(skip)]
    pub(crate) chain: String,
    #[serde(skip)]
    pub(crate) touch: bool,
    #[serde(skip)]
    pub(crate) chain_now: Option<u64>,
    #[serde(skip)]
    pub(crate) names: Loadable<Names>,
    #[serde(skip)]
    pub(crate) stored: conversations_contract::view::Stored,
    #[serde(skip)]
    pub(crate) rooms: BTreeMap<String, String>,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) saved: Loadable<Vec<SavedMessage>>,
    #[serde(skip)]
    pub(crate) removed: Vec<SavedMessage>,
    #[serde(skip)]
    pub(crate) saved_cursor: usize,
    #[serde(skip)]
    pub(crate) saved_menu: Option<saved::RowMenu>,
    #[serde(skip)]
    pub(crate) saved_refused: Option<String>,
    #[serde(skip)]
    pub(crate) saved_copied: bool,
}

impl View for Inbox {
    const NAME: &'static str = "Inbox";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Blob,
        Capability::Clipboard,
    ];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |desk, session, cx| match session {
            Ok(session) => desk.session_changed(session.account, session.chain_id, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |desk, head, cx| match head {
            Ok(head) => desk.ticked(head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        let saved: &[&dyn program::Reads] = &[
            &conversations_contract::tables::SAVED,
            &conversations_contract::tables::MESSAGES,
            &conversations_contract::tables::REACTIONS,
        ];
        cx.follow_reads::<::conversations_contract::Contract>(
            saved,
            |desk, change, cx| match change {
                Ok(change) => desk.saved_heard(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("conversations' live heads", &refusal),
            },
        )
        .detach();
    }
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.touch = window.touch();
        match self.touch {
            true => ui::phone::render(self, cx).into_any_element(),
            false => ui::render(self, cx).into_any_element(),
        }
    }
}

pub(crate) enum Moved {
    Opened { room: String, seq: u64 },
    Closed,
}

impl EventEmitter<Moved> for Inbox {}

impl crate::Chat {
    pub(crate) fn seat_inbox(&mut self, window: &mut Window, cx: &mut Context<crate::Chat>) {
        let inbox = cx.new(|_| Inbox::default());
        inbox.update(cx, |inbox, cx| inbox.attach(window, cx));
        cx.observe(&inbox, |chat, _, cx| {
            chat.read_beside(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&inbox, |chat, _, moved, cx| {
            chat.inbox_open = false;
            if let Moved::Opened { room, seq } = moved {
                chat.search_clear();
                chat.open_at(room.clone(), *seq, cx);
            }
            cx.notify();
        })
        .detach();
        self.inbox = Some(inbox);
    }

    pub(crate) fn open_inbox(&mut self, cx: &mut Context<crate::Chat>) {
        if self.room.is_some() {
            self.close_room();
        }
        self.inbox_open = true;
        self.read_beside(cx);
        cx.notify();
    }

    pub(crate) fn settle_inbox(&mut self, cx: &mut Context<crate::Chat>) {
        let Some(inbox) = self.inbox.clone() else {
            return;
        };
        let listed = self.channels.ready().into_iter().flatten();
        let channels: Vec<&ChannelInfo> = listed.chain(self.beside.rooms()).collect();
        let names = self.names.ready();
        let faces = self.faces.clone();
        let stored = &self.stored;
        inbox.update(cx, |inbox, cx| {
            inbox.take_from_chat(&channels, names, faces, stored, cx)
        });
    }
}

impl Inbox {
    fn session_changed(&mut self, me: Option<u64>, chain: String, cx: &mut Context<Self>) {
        let reader_changed = self.me != me;
        let unchanged = !reader_changed && self.chain == chain;
        if unchanged {
            return;
        }
        self.me = me;
        self.chain = chain;
        if reader_changed {
            self.saved = Loadable::Idle;
            self.removed.clear();
            self.saved_menu = None;
            self.saved_refused = None;
            self.saved_copied = false;
            self.saved_cursor = 0;
        }
        self.read_saved(cx);
        cx.notify();
    }

    fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let drawn = self.chain_now;
        let reads_otherwise = drawn.is_none_or(|drawn| {
            let aged = |shown: &saved::Shown<'_>| {
                view::design::ago(drawn, shown.saved_at())
                    != view::design::ago(time, shown.saved_at())
            };
            self.saved_shown().iter().any(aged)
        });
        if reads_otherwise {
            self.chain_now = Some(time);
            cx.notify();
        }
    }

    pub(crate) fn take_from_chat(
        &mut self,
        channels: &[&ChannelInfo],
        names: Option<&Names>,
        faces: Faces,
        stored: &conversations_contract::view::Stored,
        cx: &mut Context<Self>,
    ) {
        if self.stored != *stored {
            self.stored = stored.clone();
        }
        let named =
            |info: &ChannelInfo| self.rooms.get(&info.channel.id) == Some(&info.channel.name);
        let rooms_moved =
            self.rooms.len() != channels.len() || !channels.iter().copied().all(named);
        if rooms_moved {
            let by_id =
                (channels.iter()).map(|info| (info.channel.id.clone(), info.channel.name.clone()));
            self.rooms = by_id.collect();
        }
        let names_moved = names.is_some_and(|names| self.names.ready() != Some(names));
        if let Some(names) = names.filter(|_| names_moved) {
            self.names = Loadable::Ready(names.clone());
        }
        let faces_moved = !Rc::ptr_eq(&self.faces.avatars, &faces.avatars)
            || self.faces.pictures.is_none() != faces.pictures.is_none();
        self.faces = faces;
        if names_moved || rooms_moved || faces_moved {
            cx.notify();
        }
    }

    pub(crate) fn shown_now(&self) -> u64 {
        self.chain_now.unwrap_or_default()
    }

    pub(crate) fn room_name(&self, id: &str) -> String {
        let peer = (self.names.ready())
            .zip(self.me)
            .and_then(|(names, me)| Some(names.member(&direct_peer_of(names, me, id)?)));
        let name = |name: &str| match chat_contract::is_direct(id) {
            true => name.to_owned(),
            false => format!("#{name}"),
        };
        peer.unwrap_or_else(|| match self.rooms.get(id) {
            Some(shown) => name(shown),
            None => name(&view::design::short_hex(id)),
        })
    }

    pub(crate) fn open_in_chat(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        cx.emit(Moved::Opened {
            room: room.to_owned(),
            seq,
        });
    }
}

pub(crate) fn agent(names: &Names, principal: &Principal) -> bool {
    matches!(
        names.kind(principal),
        Some(chat_contract::Kind::Program {
            category: chat_contract::Category::Agent,
            ..
        })
    )
}

static NO_NAMES_HEARD_YET: Names = Names::empty();

impl Inbox {
    pub(crate) fn names_heard(&self) -> &Names {
        self.names.ready().unwrap_or(&NO_NAMES_HEARD_YET)
    }
}

fn direct_peer_of(names: &Names, mine: u64, channel_id: &str) -> Option<Principal> {
    if let Some((a, b)) = chat_contract::dm_peers(channel_id) {
        let peer = (mine == a).then_some(b).or((mine == b).then_some(a));
        return peer.map(Principal::Account);
    }
    let (account, link, theirs) = chat_contract::foreign_dm_peers(channel_id)?;
    let afar = (account == mine).then(|| names.issued(link, theirs));
    afar.flatten().map(Principal::Account)
}

#[cfg(test)]
mod tests;
