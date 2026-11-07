//! Inbox: the asks waiting on the reader, one stack per asking thread, answered a card at a time
//! and posted as one reply in the ask's thread. Chat's notifier, not this view, pushes each ask.
mod answered;
mod saved;
mod stacks;
mod ui;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chat::view::Names;
use chat::{AskPlace, ChannelInfo, PageRequest, Principal, SavedMessage};
use serde::{Deserialize, Serialize};
use view::methods::Change;
use view::prelude::*;

pub(crate) const PAGE: u64 = 200;
const MINUTE: u64 = 60_000;
const SIDE: f32 = 300.;
const SIDE_W: (f32, f32) = (180., 420.);

pub(crate) fn rows_shown(touch: bool) -> u32 {
    match touch {
        true => 2,
        false => 3,
    }
}

pub(crate) use crate::Faces;

/// The reader, the names, rooms and faces an ask shows, and the stacks being answered.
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
    pub(crate) places: Loadable<Vec<AskPlace>>,
    #[serde(skip)]
    pub(crate) now: u64,
    #[serde(skip)]
    pub(crate) stacks: Vec<stacks::Stack>,
    #[serde(skip)]
    pub(crate) selected: usize,
    #[serde(skip)]
    pub(crate) card: usize,
    #[serde(skip)]
    pub(crate) card_open: bool,
    #[serde(skip)]
    pub(crate) draft: TextField,
    #[serde(skip)]
    pub(crate) picks: BTreeMap<(String, u64), usize>,
    #[serde(skip)]
    pub(crate) worded: BTreeMap<(String, u64), String>,
    #[serde(skip)]
    pub(crate) later: Vec<String>,
    #[serde(skip)]
    pub(crate) sealed: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) sending: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) refused: BTreeMap<String, String>,
    #[serde(skip)]
    pub(crate) tab: saved::Tab,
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
    pub(crate) answered: Option<answered::Listing>,
    #[serde(skip)]
    pub(crate) answered_cursor: usize,
    #[serde(skip)]
    pub(crate) screenful: u64,
    #[serde(skip)]
    pub(crate) side: Option<f32>,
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
        cx.follow::<Changes<chat::Chat>>((), |desk, change, cx| match change {
            Ok(change) => desk.chat_moved(change.as_ref(), cx),
            Err(refusal) => cx.log_refused("chat's live heads", &refusal),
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
        if self.touch != window.touch() {
            self.touch = window.touch();
            self.reread(cx);
        }
        self.screenful = answered::screenful(window);
        match self.touch {
            true => ui::phone::render(self, cx).into_any_element(),
            false => ui::render(self, window, cx).into_any_element(),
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
        let side = self.inbox_side;
        let inbox = cx.new(|_| Inbox {
            side,
            ..Inbox::default()
        });
        inbox.update(cx, |inbox, cx| inbox.attach(window, cx));
        cx.observe(&inbox, |_, _, cx| cx.notify()).detach();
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
        self.inbox_side = inbox.read(|inbox| inbox.side);
    }

    pub(crate) fn waiting_stacks(&self) -> usize {
        self.inbox
            .as_ref()
            .map_or(0, |inbox| inbox.read(Inbox::threads_waiting_on_reader))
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
            self.places = Loadable::Idle;
            self.stacks.clear();
            self.picks.clear();
            self.worded.clear();
            self.later.clear();
            self.sealed.clear();
            self.sending.clear();
            self.refused.clear();
            self.card_open = false;
            self.card = 0;
            self.selected = 0;
            self.saved = Loadable::Idle;
            self.removed.clear();
            self.saved_menu = None;
            self.saved_refused = None;
            self.saved_cursor = 0;
            self.answered = None;
            self.answered_cursor = 0;
        }
        self.reread(cx);
        if self.tab == saved::Tab::Saved {
            self.read_saved(cx);
        }
        if self.tab == saved::Tab::Answered {
            self.read_answered(cx);
        }
        cx.notify();
    }

    fn chat_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(me) = self.me else {
            return;
        };
        let asks = chat::ask::Asks {
            account: me,
            rows: rows_shown(self.touch),
            page: PageRequest::every(),
        };
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&asks)) {
            self.reread(cx);
        }
        let sealing = chat::ask::Sealing {
            channel_ids: Vec::new(),
        };
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&sealing)) {
            self.read_sealed(cx);
        }
        let shown = self.tab == saved::Tab::Saved;
        let saved = chat::ask::Saved {
            account: me,
            page: PageRequest::every(),
        };
        let saved_again =
            shown && change.is_none_or(|change| change.touches::<chat::Chat, _>(&saved));
        if saved_again {
            self.read_saved(cx);
        }
        let answered = chat::ask::Answered {
            account: me,
            page: PageRequest::every(),
        };
        let answered_again = self.tab == saved::Tab::Answered
            && change.is_none_or(|change| change.touches::<chat::Chat, _>(&answered));
        if answered_again {
            self.reread_answered(cx);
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
        if names_moved {
            self.restack_shown(cx);
        } else if rooms_moved || faces_moved {
            cx.notify();
        }
    }

    fn restack_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(me) = self.me {
            self.restack(me);
        }
        cx.notify();
    }

    pub(crate) fn room_name(&self, id: &str) -> String {
        let peer = (self.me)
            .and_then(|me| direct_peer_of(me, id))
            .zip(self.names.ready())
            .map(|(peer, names)| names.member(&peer));
        let name = |name: &str| match chat::is_direct(id) {
            true => name.to_owned(),
            false => format!("#{name}"),
        };
        peer.unwrap_or_else(|| match self.rooms.get(id) {
            Some(shown) => name(shown),
            None => name(&view::design::short_hex(id)),
        })
    }

    pub(crate) fn post_in_thread(
        &mut self,
        room: String,
        root: u64,
        body: String,
        sent: stacks::Sent,
        cx: &mut Context<Self>,
    ) {
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let posted = async {
                let message_id = host.ask::<HostId>("message".into()).await?;
                let op = chat::Op::PostMessage {
                    channel_id: room,
                    message_id,
                    blocks: chat::parse_message(&body),
                    thread: Some(root),
                };
                host.ask::<Submit<chat::Chat>>(op).await
            }
            .await;
            let failure = design::failure(&posted);
            let _ = this.update(cx, |desk, cx| desk.landed(sent, failure, cx));
        })
        .detach();
    }

    pub(crate) fn open_in_chat(&mut self, room: &str, seq: u64, cx: &mut Context<Self>) {
        cx.emit(Moved::Opened {
            room: room.to_owned(),
            seq,
        });
    }

    pub(crate) fn side_width(&self, viewport: f32) -> f32 {
        let (lo, _) = SIDE_W;
        let side = self.side.unwrap_or(SIDE);
        side.clamp(lo, (viewport * 0.5).max(lo))
    }

    pub(crate) fn drag_side(&mut self, dx: f32) {
        let (lo, hi) = SIDE_W;
        self.side = Some((self.side.unwrap_or(SIDE) + dx).clamp(lo, hi));
    }
}

pub(crate) fn unnamed(peer: &Principal) -> String {
    match peer {
        Principal::Account(account) => words::account(*account),
        Principal::Foreign(foreign) => {
            format!("{}@{}", foreign.account, chat::hex(&foreign.network))
        }
        Principal::Root => "root".into(),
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

static NO_NAMES_HEARD_YET: Names = Names::empty();

impl Inbox {
    pub(crate) fn names_heard(&self) -> &Names {
        self.names.ready().unwrap_or(&NO_NAMES_HEARD_YET)
    }
}

pub(crate) fn mention_token(principal: &Principal) -> String {
    match principal {
        Principal::Account(account) => format!("<@{account}>"),
        Principal::Root | Principal::Foreign(_) => String::new(),
    }
}

fn direct_peer_of(mine: u64, channel_id: &str) -> Option<Principal> {
    if let Some((a, b)) = chat::dm_peers(channel_id) {
        let peer = (mine == a).then_some(b).or((mine == b).then_some(a));
        return peer.map(Principal::Account);
    }
    let (account, foreign) = chat::foreign_dm_peers(channel_id)?;
    (account == mine).then_some(Principal::Foreign(foreign))
}

#[cfg(test)]
mod tests;
