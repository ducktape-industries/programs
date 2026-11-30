//! Inbox: the messages the reader saved, newest saved first, each opening in its room; one taken
//! back out shows Undo in its place while the list stays open.
mod saved;
mod ui;
mod words;

use std::collections::BTreeMap;
use std::rc::Rc;

use chat::Principal;
use conversations::view::Names;
use conversations::{PageRequest, SavedMessage};
use serde::{Deserialize, Serialize};
use view::methods::Change;
use view::prelude::*;

use crate::ChannelInfo;

pub(crate) const PAGE: u64 = 200;
const MINUTE: u64 = 60_000;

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
        cx.follow::<Changes<::conversations::Conversations>>((), |desk, change, cx| match change {
            Ok(change) => desk.saved_moved(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("conversations' live heads", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |desk, head, cx| match head {
            Ok(head) => desk.ticked(head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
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
        cx.observe(&inbox, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&inbox, |chat, _, moved, cx| {
            chat.inbox_open = false;
            if let Moved::Opened { room, seq } = moved {
                chat.search_clear();
                chat.trail.clear();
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
        cx.notify();
    }

    pub(crate) fn settle_inbox(&mut self, cx: &mut Context<crate::Chat>) {
        let Some(inbox) = self.inbox.clone() else {
            return;
        };
        let channels = self.channels.ready().map(Vec::as_slice).unwrap_or_default();
        let names = self.names.ready();
        let faces = self.faces.clone();
        inbox.update(cx, |inbox, cx| {
            inbox.take_from_chat(channels, names, faces, cx)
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
            self.saved_cursor = 0;
        }
        self.read_saved(cx);
        cx.notify();
    }

    fn saved_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(me) = self.me else {
            return;
        };
        let saved = conversations::ask::Saved {
            account: me,
            page: PageRequest::every(),
        };
        let moved = |change: &Change| change.touches::<::conversations::Conversations, _>(&saved);
        if change.is_none_or(moved) {
            self.read_saved(cx);
        }
    }

    fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let turned = (self.chain_now).is_none_or(|now| now / MINUTE != time / MINUTE);
        self.chain_now = Some(time);
        if turned {
            cx.notify();
        }
    }

    pub(crate) fn take_from_chat(
        &mut self,
        channels: &[ChannelInfo],
        names: Option<&Names>,
        faces: Faces,
        cx: &mut Context<Self>,
    ) {
        let named =
            |info: &ChannelInfo| self.rooms.get(&info.channel.id) == Some(&info.channel.name);
        let rooms_moved = self.rooms.len() != channels.len() || !channels.iter().all(named);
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
        let name = |name: &str| match chat::is_direct(id) {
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
        Some(chat::Kind::Program {
            category: chat::Category::Agent,
            ..
        })
    )
}

pub(crate) fn unnamed(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => words::account(*account),
        Principal::Root => "root".into(),
    }
}

static NO_NAMES_HEARD_YET: Names = Names::empty();

impl Inbox {
    pub(crate) fn names_heard(&self) -> &Names {
        self.names.ready().unwrap_or(&NO_NAMES_HEARD_YET)
    }
}

fn direct_peer_of(names: &Names, mine: u64, channel_id: &str) -> Option<Principal> {
    if let Some((a, b)) = chat::dm_peers(channel_id) {
        let peer = (mine == a).then_some(b).or((mine == b).then_some(a));
        return peer.map(Principal::Account);
    }
    let (account, link, theirs) = chat::foreign_dm_peers(channel_id)?;
    let afar = (account == mine).then(|| names.issued(link, theirs));
    afar.flatten().map(Principal::Account)
}

#[cfg(test)]
mod tests;
