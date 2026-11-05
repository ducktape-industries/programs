//! Desk: the asks waiting on the reader, one stack per asking thread, answered a card at a time
//! and posted as one reply in the ask's thread. Chat's notifier, not this view, pushes each ask.
mod answered;
mod saved;
mod stacks;
mod ui;
mod words;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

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

/// Each account's picture by its card's blob, and the pictures read so far.
#[derive(Clone, Default)]
pub(crate) struct Faces {
    pub(crate) avatars: Rc<BTreeMap<u64, abi::BlobId>>,
    pub(crate) pictures: Option<Entity<view::pictures::Pictures>>,
}

impl Faces {
    pub(crate) fn of(
        &self,
        account: u64,
        cx: &mut impl view::AppContext,
    ) -> Option<Arc<view::Image>> {
        let blob = self.avatars.get(&account)?;
        let pictures = self.pictures.as_ref()?;
        pictures.update(cx, |pictures, cx| pictures.get(blob, cx))
    }
}

/// The reader, the names, rooms and faces an ask shows, and the stacks being answered.
#[derive(Default, Serialize, Deserialize)]
pub struct Desk {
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
    pub(crate) rooms: BTreeMap<String, ChannelInfo>,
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
    #[serde(default)]
    pub(crate) side: Option<f32>,
}

impl View for Desk {
    const NAME: &'static str = "Desk";
    const DESCRIPTION: &'static str = "The asks waiting on you, a thread at a time: pick an answer, answer in your own words or ask back; the asks you answered; and the messages you saved.";
    const ICON: &'static str = "icons/inbox.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Blob,
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.faces.pictures.is_none() {
            self.faces.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        }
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
        cx.follow::<Changes<identity::Identity>>((), |desk, change, cx| match change {
            Ok(_) => {
                desk.read_names(cx);
                desk.read_faces(cx);
            }
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |desk, head, cx| match head {
            Ok(head) => desk.ticked(head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
    }
}

impl Render for Desk {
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

impl Desk {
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
        self.read_names(cx);
        self.read_rooms(cx);
        self.read_faces(cx);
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
        let rooms = chat::ask::Channels {
            page: PageRequest::every(),
        };
        let met = chat::ask::Foreigners {
            page: PageRequest::every(),
        };
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&asks)) {
            self.reread(cx);
        }
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&rooms)) {
            self.read_rooms(cx);
        }
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&met)) {
            self.read_names(cx);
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

    fn read_names(&mut self, cx: &mut Context<Self>) {
        let (host, foreigners) = (cx.host(), cx.host());
        let roster =
            chat::view::roster(move |ask| host.query(ask), move |ask| foreigners.query(ask));
        cx.land(roster, |desk, names, cx| match names {
            Ok(names) => {
                desk.names = Loadable::Ready(names);
                desk.restack_shown(cx);
            }
            Err(refusal) => cx.log_refused("the names", &refusal),
        })
        .detach();
    }

    fn read_rooms(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let rooms = async move {
            let every = |after| chat::ask::Channels {
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            };
            host.query_all(every).await
        };
        cx.land(rooms, |desk, rooms, cx| match rooms {
            Ok(rooms) => {
                let by_id = rooms
                    .into_iter()
                    .map(|info| (info.channel.id.clone(), info));
                desk.rooms = by_id.collect();
                desk.restack_shown(cx);
            }
            Err(refusal) => cx.log_refused("the rooms", &refusal),
        })
        .detach();
    }

    fn read_faces(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = identity::view::avatars(move |ask| host.query(ask));
        cx.land(read, |desk, read, cx| match read {
            Ok(avatars) => {
                if *desk.faces.avatars != avatars {
                    desk.faces.avatars = Rc::new(avatars);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the pictures", &refusal),
        })
        .detach();
    }

    fn restack_shown(&mut self, cx: &mut Context<Self>) {
        if let Some(me) = self.me {
            self.restack(me);
        }
        cx.notify();
    }

    pub(crate) fn reader_name(&self) -> String {
        let reader = self.me.zip(self.names.ready());
        reader
            .map(|(me, names)| names.member(&Principal::Account(me)))
            .unwrap_or_default()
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
            Some(info) => name(&info.channel.name),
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
        let seq = seq.to_string();
        if let Some(link) = ducklink::mint(&self.chain, chat::PROGRAM, &[room, &seq]) {
            cx.host().open_link(&link);
        }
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

impl Desk {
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

export_view!(Desk);

#[cfg(test)]
mod tests;
