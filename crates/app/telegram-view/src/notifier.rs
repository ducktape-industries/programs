//! Telegram's notifier: a session of its own on this device's auth key, which posts a notice for
//! each new message someone else sends in a chat that is not muted, and takes it down once read.
use crate::chats::{self, Peer, PeerInfo};
use crate::history::Message;
use crate::protocol::{Connection, DcKey, Event};
use crate::updates::{Counter, Gap, Position, counter};
use crate::{
    Account, HOSTS, PROGRAM, TRANSPORT_AUTH_KEY_NOT_FOUND, auth::decode, config, random,
    retry_delay_after, transport, words,
};
use grammers_tl_types::{self as tl, Serializable};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use view::Notifier;
use view::methods::{
    ChainStatus, ClockTicks, HostLog, HostRandom, HostSession, Notification, NotifyPost,
    NotifySeen, SocketConnect, SocketItem, SocketOpen, SocketSend, SocketSendMessage, StoreChanges,
};
use view::prelude::*;

pub(crate) const CHECKPOINT: &str = "worker/updates";
const UNAUTHORIZED: i32 = 401;
const CHANNEL_EVENTS_PER_SLICE: i32 = 100;

/// The kind of chat whose notify settings an unset chat's follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    /// Private chats.
    Users,
    /// Groups and supergroups.
    Chats,
    /// Broadcast channels.
    Broadcasts,
}

const SCOPES: [Scope; 3] = [Scope::Users, Scope::Chats, Scope::Broadcasts];

/// A call the notifier waits on Telegram's answer to.
#[derive(PartialEq)]
enum Call {
    /// `updates.getState`: where a first run starts.
    State,
    /// `updates.getDifference` from the checkpoint.
    Difference,
    /// `updates.getChannelDifference` of a channel from its checkpoint.
    ChannelDifference(i64),
    /// `account.getNotifySettings` of a chat.
    PeerSettings(Peer),
    /// `account.getNotifySettings` of a kind of chat.
    ScopeSettings(Scope),
}

/// A new message to tell the person about: its chat, its id, who sent it and its gist.
struct Notice {
    chat: Peer,
    id: i32,
    sender: Peer,
    words: String,
}

/// The account the view signed in on this device: its home DC, its user and that DC's key.
struct SignedIn {
    home: u8,
    me: i64,
    key: DcKey,
}

/// The notifier's run: what it read from the view's stores, its connection and what it posted.
#[derive(Default)]
pub struct TelegramNotices {
    scope: Option<(String, String)>,
    loading: Option<Task<()>>,
    signed_in: Option<SignedIn>,
    peers: BTreeMap<Peer, PeerInfo>,
    broadcasts: BTreeSet<i64>,
    position: Option<Position>,
    queued: VecDeque<tl::enums::Updates>,
    chat_muted_until: BTreeMap<Peer, Option<i32>>,
    scope_muted_until: BTreeMap<Scope, i32>,
    read_up_to: BTreeMap<Peer, i32>,
    held: BTreeMap<Peer, Vec<Notice>>,
    posted: BTreeMap<Peer, BTreeSet<i32>>,
    connection: Option<Connection>,
    socket: u64,
    subscription: Option<Task<()>>,
    ticks: Option<Task<()>>,
    unix: i64,
    ready: bool,
    initialized: bool,
    calls: BTreeMap<u64, Call>,
    next_tag: u64,
    reconnect: Option<u32>,
    retry_delay: u32,
}

impl Notifier for TelegramNotices {
    const NAME: &'static str = words::TITLE;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Clock,
        Capability::Store,
        Capability::Socket,
        Capability::Notify,
    ];
    const HOSTS: &'static [&'static str] = HOSTS;

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| {
            let scope = session
                .ok()
                .map(|session| (session.chain_id, session.signer));
            if notices.scope != scope {
                notices.sign_out();
                notices.scope = scope;
                notices.load(cx);
            }
        })
        .detach();
        cx.follow::<StoreChanges>((), |notices, key, cx| {
            let account_moved = key.is_ok_and(|key| key == "account");
            if account_moved {
                notices.load(cx);
            }
        })
        .detach();
        Self::default()
    }
}

fn input_scope(scope: Scope) -> tl::enums::InputNotifyPeer {
    match scope {
        Scope::Users => tl::enums::InputNotifyPeer::InputNotifyUsers,
        Scope::Chats => tl::enums::InputNotifyPeer::InputNotifyChats,
        Scope::Broadcasts => tl::enums::InputNotifyPeer::InputNotifyBroadcasts,
    }
}

fn mute_until(settings: tl::enums::PeerNotifySettings) -> Option<i32> {
    let tl::enums::PeerNotifySettings::Settings(settings) = settings;
    settings.mute_until
}

impl TelegramNotices {
    fn load(&mut self, cx: &mut Context<Self>) {
        let locked = self
            .scope
            .as_ref()
            .is_none_or(|(_, signer)| signer.is_empty());
        if locked {
            return;
        }
        let host = cx.host();
        let store = cx.store();
        self.loading = Some(cx.land(
            async move {
                let seed: [u8; 32] = host
                    .ask::<HostRandom>(32)
                    .await?
                    .try_into()
                    .map_err(|_| Error::new("host_fault", words::RANDOM_LENGTH))?;
                let status = host.ask::<ChainStatus>(()).await?;
                let account = store.get::<Account>("account").await.ok().flatten();
                let keys = store
                    .secret_get::<BTreeMap<u8, DcKey>>("keys")
                    .await
                    .ok()
                    .flatten();
                let peers = store
                    .get::<BTreeMap<Peer, PeerInfo>>("peers")
                    .await
                    .ok()
                    .flatten();
                let position = store.get::<Position>(CHECKPOINT).await.ok().flatten();
                Ok::<_, Error>((seed, status.time, account, keys, peers, position))
            },
            |notices, loaded, cx| {
                notices.loading = None;
                let (seed, time, account, keys, peers, position) = match loaded {
                    Ok(loaded) => loaded,
                    Err(error) => return notices.rest(design::sentence(&error), cx),
                };
                let signed_in = account.zip(keys).and_then(|(account, mut keys)| {
                    Some(SignedIn {
                        home: account.home,
                        me: account.user?,
                        key: keys.remove(&account.home)?,
                    })
                });
                let running = notices.subscription.is_some() || notices.reconnect.is_some();
                let same_sign_in = notices
                    .signed_in
                    .as_ref()
                    .zip(signed_in.as_ref())
                    .is_some_and(|(now, read)| {
                        now.home == read.home && now.me == read.me && now.key.key == read.key.key
                    });
                let still_connected_as_read = running && same_sign_in;
                if still_connected_as_read {
                    return;
                }
                notices.sign_out();
                let Some(signed_in) = signed_in else {
                    cx.store().remove(CHECKPOINT);
                    return;
                };
                random::seed(seed);
                notices.unix = (time / 1000) as i64;
                notices.signed_in = Some(signed_in);
                notices.peers = peers.unwrap_or_default();
                notices.position = position;
                notices.connect(cx);
            },
        ));
    }

    fn sign_out(&mut self) {
        *self = Self {
            scope: self.scope.take(),
            socket: self.socket,
            ..Self::default()
        };
    }

    fn rest(&mut self, why: String, cx: &mut Context<Self>) {
        self.subscription = None;
        self.ticks = None;
        self.connection = None;
        self.ready = false;
        self.reconnect = None;
        cx.host()
            .notify::<HostLog>(format!("Telegram notices stopped: {why}"));
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let Some(home) = self.signed_in.as_ref().map(|signed_in| signed_in.home) else {
            return;
        };
        let Some(host) = home.checked_sub(1).and_then(|at| HOSTS.get(at as usize)) else {
            return self.rest(words::UNKNOWN_DC.into(), cx);
        };
        self.connection = None;
        self.ready = false;
        self.initialized = false;
        self.calls.clear();
        self.reconnect = None;
        self.socket += 1;
        let socket = self.socket;
        self.subscription = Some(cx.follow::<SocketConnect>(
            SocketOpen {
                socket,
                url: format!("wss://{host}/apiws"),
                protocols: vec!["binary".into()],
            },
            move |notices, item, cx| {
                if notices.socket != socket {
                    return;
                }
                match item {
                    Ok(SocketItem::Opened { .. }) => {
                        let key = notices
                            .signed_in
                            .as_ref()
                            .map(|signed_in| signed_in.key.clone());
                        notices.connection = Some(Connection::new(key, notices.unix));
                        notices.flush(cx);
                    }
                    Ok(SocketItem::Binary(bytes)) => notices.heard(bytes, cx),
                    Ok(SocketItem::Text(_) | SocketItem::Closed { .. }) => notices.disconnected(),
                    Err(error) => {
                        let only_the_person_can_open_it = [
                            "undeclared_host",
                            "consent_refused",
                            "needs_gesture",
                            "unknown_request",
                        ]
                        .contains(&error.code.as_str());
                        match only_the_person_can_open_it {
                            true => notices.rest(design::sentence(&error), cx),
                            false => notices.disconnected(),
                        }
                    }
                }
            },
        ));
        if self.ticks.is_none() {
            self.ticks = Some(cx.follow::<ClockTicks>(1000, |notices, tick, cx| {
                if tick.is_ok() {
                    notices.ticked(cx);
                }
            }));
        }
    }

    fn heard(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let Some(connection) = &mut self.connection else {
            return;
        };
        match connection.feed(bytes) {
            Ok(()) => self.flush(cx),
            Err(transport::Failure::Status(TRANSPORT_AUTH_KEY_NOT_FOUND)) => {
                self.rest(words::transport_status(TRANSPORT_AUTH_KEY_NOT_FOUND), cx)
            }
            Err(_) => self.disconnected(),
        }
    }

    fn disconnected(&mut self) {
        self.connection = None;
        self.ready = false;
        self.subscription = None;
        self.retry_delay = retry_delay_after(self.retry_delay);
        self.reconnect = Some(self.retry_delay);
    }

    fn ticked(&mut self, cx: &mut Context<Self>) {
        self.unix += 1;
        if let Some(wait) = &mut self.reconnect {
            *wait = wait.saturating_sub(1);
            if *wait == 0 {
                self.connect(cx);
            }
            return;
        }
        let Some(connection) = &mut self.connection else {
            return;
        };
        match connection.tick() {
            Ok(()) => self.flush(cx),
            Err(_) => self.disconnected(),
        }
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        let socket = self.socket;
        let Some(connection) = &mut self.connection else {
            return;
        };
        let outgoing = std::mem::take(&mut connection.outgoing);
        let events = std::mem::take(&mut connection.events);
        for body in outgoing {
            cx.host()
                .notify::<SocketSendMessage>(SocketSend { socket, body });
        }
        for event in events {
            let connection_moved = self.socket != socket || self.connection.is_none();
            if connection_moved {
                break;
            }
            match event {
                Event::KeyChanged(key) => {
                    if let Some(signed_in) = &mut self.signed_in {
                        signed_in.key = *key;
                    }
                }
                Event::Ready => {
                    if !self.ready {
                        self.ready = true;
                        self.sync(cx);
                        self.ask_settings_still_wanted(cx);
                    }
                }
                Event::NewSession => self.sync(cx),
                Event::Rpc(tag, answer) => self.answered(tag, answer, cx),
                Event::Update(bytes) => {
                    if let Ok(updates) = decode::<tl::enums::Updates>(&bytes) {
                        self.receive(updates, cx);
                    }
                }
                Event::Wait(_) => {}
            }
        }
    }

    fn call(&mut self, call: Call, body: Vec<u8>, cx: &mut Context<Self>) {
        let waits_for_connection = !self.ready;
        if waits_for_connection {
            return;
        }
        self.next_tag += 1;
        let tag = self.next_tag;
        let body = match self.initialized {
            true => body,
            false => config::initialize(&body),
        };
        let Some(connection) = &mut self.connection else {
            return;
        };
        connection.request(tag, body);
        self.initialized = true;
        self.calls.insert(tag, call);
        self.flush(cx);
    }

    fn asking(&self, call: &Call) -> bool {
        self.calls.values().any(|asked| asked == call)
    }

    fn syncing(&self) -> bool {
        self.calls
            .values()
            .any(|call| matches!(call, Call::State | Call::Difference))
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let waits = !self.ready || self.syncing();
        if waits {
            return;
        }
        let (call, body) = match &self.position {
            Some(position) => (
                Call::Difference,
                tl::functions::updates::GetDifference {
                    pts: position.pts,
                    date: position.date,
                    qts: position.qts,
                    pts_limit: None,
                    pts_total_limit: None,
                    qts_limit: None,
                }
                .to_bytes(),
            ),
            None => (Call::State, tl::functions::updates::GetState {}.to_bytes()),
        };
        self.call(call, body, cx);
    }

    fn channel_difference(&mut self, channel: i64, cx: &mut Context<Self>) {
        if self.asking(&Call::ChannelDifference(channel)) {
            return;
        }
        let pts = self
            .position
            .as_ref()
            .and_then(|position| position.channels.get(&channel).copied());
        let me = self.signed_in.as_ref().map(|signed_in| signed_in.me);
        let input = chats::input_peer_of(&self.peers, me, Peer::Channel(channel));
        let (Some(pts), Ok(tl::enums::InputPeer::Channel(input))) = (pts, input) else {
            return;
        };
        let body = tl::functions::updates::GetChannelDifference {
            force: true,
            channel: tl::enums::InputChannel::Channel(tl::types::InputChannel {
                channel_id: channel,
                access_hash: input.access_hash,
            }),
            filter: tl::enums::ChannelMessagesFilter::Empty,
            pts,
            limit: CHANNEL_EVENTS_PER_SLICE,
        }
        .to_bytes();
        self.call(Call::ChannelDifference(channel), body, cx);
    }

    fn answered(
        &mut self,
        tag: u64,
        answer: Result<Vec<u8>, tl::types::RpcError>,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = self.calls.remove(&tag) else {
            return;
        };
        let body = match answer {
            Ok(body) => body,
            Err(error) => return self.refused(call, error, cx),
        };
        self.retry_delay = 0;
        let read = match call {
            Call::State => {
                decode::<tl::enums::updates::State>(&body).map(|state| self.state(state, cx))
            }
            Call::Difference => decode::<tl::enums::updates::Difference>(&body)
                .map(|difference| self.difference(difference, cx)),
            Call::ChannelDifference(channel) => {
                decode::<tl::enums::updates::ChannelDifference>(&body)
                    .map(|difference| self.channel_caught_up(channel, difference, cx))
            }
            Call::PeerSettings(chat) => {
                decode::<tl::enums::PeerNotifySettings>(&body).map(|settings| {
                    self.chat_muted_until.insert(chat, mute_until(settings));
                    self.release_held(cx);
                })
            }
            Call::ScopeSettings(scope) => {
                decode::<tl::enums::PeerNotifySettings>(&body).map(|settings| {
                    self.scope_muted_until
                        .insert(scope, mute_until(settings).unwrap_or(0));
                    self.release_held(cx);
                })
            }
        };
        if read.is_err() {
            self.disconnected();
        }
    }

    fn refused(&mut self, call: Call, error: tl::types::RpcError, cx: &mut Context<Self>) {
        match call {
            Call::PeerSettings(chat) => {
                self.chat_muted_until.insert(chat, None);
                self.release_held(cx);
            }
            Call::ScopeSettings(scope) => {
                self.scope_muted_until.insert(scope, 0);
                self.release_held(cx);
            }
            Call::ChannelDifference(_) => {}
            Call::State | Call::Difference => match error.error_code == UNAUTHORIZED {
                true => self.rest(error.error_message, cx),
                false => self.disconnected(),
            },
        }
    }

    fn state(&mut self, state: tl::enums::updates::State, cx: &mut Context<Self>) {
        self.position.get_or_insert_default().set(state);
        self.caught_up(cx);
    }

    fn difference(&mut self, difference: tl::enums::updates::Difference, cx: &mut Context<Self>) {
        use tl::enums::updates::Difference;
        let (messages, changes, users, chats, state, more) = match difference {
            Difference::Empty(empty) => {
                let position = self.position.get_or_insert_default();
                position.date = empty.date;
                position.seq = empty.seq;
                return self.caught_up(cx);
            }
            Difference::TooLong(_) => {
                self.position = None;
                return self.sync(cx);
            }
            Difference::Difference(difference) => (
                difference.new_messages,
                difference.other_updates,
                difference.users,
                difference.chats,
                difference.state,
                false,
            ),
            Difference::Slice(slice) => (
                slice.new_messages,
                slice.other_updates,
                slice.users,
                slice.chats,
                slice.intermediate_state,
                true,
            ),
        };
        self.learn(&users, &chats);
        for change in changes {
            if let Some(Counter::Channel(channel, pts, _)) = counter(&change) {
                self.channel_at(channel, pts);
            }
            self.apply(change, cx);
        }
        for message in &messages {
            self.arrived(message, cx);
        }
        self.position.get_or_insert_default().set(state);
        match more {
            true => {
                self.keep_position(cx);
                self.sync(cx);
            }
            false => self.caught_up(cx),
        }
    }

    fn channel_caught_up(
        &mut self,
        channel: i64,
        difference: tl::enums::updates::ChannelDifference,
        cx: &mut Context<Self>,
    ) {
        use tl::enums::updates::ChannelDifference;
        let (messages, changes, users, chats, pts, last) = match difference {
            ChannelDifference::Empty(empty) => {
                (vec![], vec![], vec![], vec![], empty.pts, empty.r#final)
            }
            ChannelDifference::Difference(difference) => (
                difference.new_messages,
                difference.other_updates,
                difference.users,
                difference.chats,
                difference.pts,
                difference.r#final,
            ),
            ChannelDifference::TooLong(too_long) => {
                let tl::enums::Dialog::Dialog(dialog) = too_long.dialog else {
                    return;
                };
                let Some(pts) = dialog.pts else {
                    return;
                };
                self.read(Peer::Channel(channel), dialog.read_inbox_max_id, cx);
                (
                    too_long.messages,
                    vec![],
                    too_long.users,
                    too_long.chats,
                    pts,
                    too_long.r#final,
                )
            }
        };
        self.learn(&users, &chats);
        for change in changes {
            self.apply(change, cx);
        }
        for message in &messages {
            self.arrived(message, cx);
        }
        self.channel_at(channel, pts);
        self.keep_position(cx);
        if !last {
            self.channel_difference(channel, cx);
        }
    }

    fn channel_at(&mut self, channel: i64, pts: i32) {
        let position = self.position.get_or_insert_default();
        let at = position.channels.entry(channel).or_insert(pts);
        *at = (*at).max(pts);
    }

    fn caught_up(&mut self, cx: &mut Context<Self>) {
        self.keep_position(cx);
        let queued = std::mem::take(&mut self.queued);
        for updates in queued {
            self.receive(updates, cx);
        }
    }

    fn keep_position(&self, cx: &mut Context<Self>) {
        if let Some(position) = &self.position {
            cx.store().set(CHECKPOINT, position);
        }
    }

    fn receive(&mut self, updates: tl::enums::Updates, cx: &mut Context<Self>) {
        let waits = self.position.is_none() || self.syncing();
        if waits {
            self.queued.push_back(updates);
            return self.sync(cx);
        }
        match self.applied(updates, cx) {
            Ok(()) => self.keep_position(cx),
            Err(_) => self.sync(cx),
        }
    }

    fn applied(&mut self, updates: tl::enums::Updates, cx: &mut Context<Self>) -> Result<(), Gap> {
        use tl::enums::Updates;
        let mut position = self.position.clone().unwrap_or_default();
        let (changes, short) = match updates {
            Updates::TooLong => return Err(Gap::Global),
            Updates::Updates(batch) => {
                self.learn(&batch.users, &batch.chats);
                (batch.updates, None)
            }
            Updates::Combined(batch) => {
                self.learn(&batch.users, &batch.chats);
                (batch.updates, None)
            }
            Updates::UpdateShort(batch) => (vec![batch.update], None),
            Updates::UpdateShortMessage(message) => {
                let fresh = position.advance(Counter::Pts(message.pts, message.pts_count))?;
                let chat = Peer::User(message.user_id);
                let from_someone_else = fresh && !message.out;
                let notice = from_someone_else.then_some(Notice {
                    chat,
                    id: message.id,
                    sender: chat,
                    words: message.message,
                });
                (Vec::new(), notice)
            }
            Updates::UpdateShortChatMessage(message) => {
                let fresh = position.advance(Counter::Pts(message.pts, message.pts_count))?;
                let from_someone_else = fresh && !message.out;
                let notice = from_someone_else.then_some(Notice {
                    chat: Peer::Group(message.chat_id),
                    id: message.id,
                    sender: Peer::User(message.from_id),
                    words: message.message,
                });
                (Vec::new(), notice)
            }
            Updates::UpdateShortSentMessage(message) => {
                position.advance(Counter::Pts(message.pts, message.pts_count))?;
                (Vec::new(), None)
            }
        };
        let mut fresh_changes = Vec::new();
        let mut channel_gaps = BTreeSet::new();
        for change in changes {
            let fresh = match counter(&change) {
                None => true,
                Some(Counter::Channel(channel, pts, count)) => {
                    match position.advance(Counter::Channel(channel, pts, count)) {
                        Ok(fresh) => fresh,
                        Err(_) => {
                            channel_gaps.insert(channel);
                            false
                        }
                    }
                }
                Some(common) => position.advance(common)?,
            };
            if fresh {
                fresh_changes.push(change);
            }
        }
        self.position = Some(position);
        for change in fresh_changes {
            self.apply(change, cx);
        }
        if let Some(notice) = short {
            self.noticed(notice, cx);
        }
        for channel in channel_gaps {
            self.channel_difference(channel, cx);
        }
        Ok(())
    }

    fn apply(&mut self, change: tl::enums::Update, cx: &mut Context<Self>) {
        use tl::enums::{NotifyPeer, Update};
        match change {
            Update::NewMessage(change) => self.arrived(&change.message, cx),
            Update::NewChannelMessage(change) => self.arrived(&change.message, cx),
            Update::ChannelTooLong(change) => self.channel_difference(change.channel_id, cx),
            Update::ReadHistoryInbox(change) => {
                self.read(Peer::from_tl(&change.peer), change.max_id, cx)
            }
            Update::ReadChannelInbox(change) => {
                self.read(Peer::Channel(change.channel_id), change.max_id, cx)
            }
            Update::NotifySettings(change) => {
                let until = mute_until(change.notify_settings);
                match change.peer {
                    NotifyPeer::Peer(notified) => {
                        self.chat_muted_until
                            .insert(Peer::from_tl(&notified.peer), until);
                    }
                    NotifyPeer::NotifyUsers => {
                        self.scope_muted_until
                            .insert(Scope::Users, until.unwrap_or(0));
                    }
                    NotifyPeer::NotifyChats => {
                        self.scope_muted_until
                            .insert(Scope::Chats, until.unwrap_or(0));
                    }
                    NotifyPeer::NotifyBroadcasts => {
                        self.scope_muted_until
                            .insert(Scope::Broadcasts, until.unwrap_or(0));
                    }
                    NotifyPeer::NotifyForumTopic(_) | NotifyPeer::NotifyCommunity(_) => {}
                }
            }
            _ => {}
        }
    }

    fn learn(&mut self, users: &[tl::enums::User], chats: &[tl::enums::Chat]) {
        for (peer, name, hash, min) in chats::named(users, chats) {
            let info = chats::merged(self.peers.get(&peer), name, hash, min);
            self.peers.insert(peer, info);
        }
        for chat in chats {
            if let tl::enums::Chat::Channel(channel) = chat {
                match channel.broadcast {
                    true => self.broadcasts.insert(channel.id),
                    false => self.broadcasts.remove(&channel.id),
                };
            }
        }
    }

    fn scope_of(&self, chat: Peer) -> Scope {
        match chat {
            Peer::User(_) => Scope::Users,
            Peer::Group(_) => Scope::Chats,
            Peer::Channel(id) => match self.broadcasts.contains(&id) {
                true => Scope::Broadcasts,
                false => Scope::Chats,
            },
        }
    }

    fn arrived(&mut self, message: &tl::enums::Message, cx: &mut Context<Self>) {
        let tl::enums::Message::Message(sent) = message else {
            return;
        };
        if sent.out {
            return;
        }
        let me = self.signed_in.as_ref().map(|signed_in| signed_in.me);
        let chat = Peer::from_tl(&sent.peer_id);
        let shown = Message::parse(message, me, chat);
        let (_, words) = shown.gist();
        self.noticed(
            Notice {
                chat,
                id: sent.id,
                sender: shown.sender,
                words,
            },
            cx,
        );
    }

    fn muted(&self, chat: Peer) -> Option<bool> {
        let chat_until = *self.chat_muted_until.get(&chat)?;
        let until = match chat_until {
            Some(until) => until,
            None => *self.scope_muted_until.get(&self.scope_of(chat))?,
        };
        Some(i64::from(until) > self.unix)
    }

    fn noticed(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let chat = notice.chat;
        let posted_already = self
            .posted
            .get(&chat)
            .is_some_and(|ids| ids.contains(&notice.id));
        let read_already = self
            .read_up_to
            .get(&chat)
            .is_some_and(|read| *read >= notice.id);
        let told_or_read = posted_already || read_already;
        if told_or_read {
            return;
        }
        match self.muted(chat) {
            Some(true) => {}
            Some(false) => self.post(notice, cx),
            None => {
                self.held.entry(chat).or_default().push(notice);
                self.ask_settings(chat, cx);
            }
        }
    }

    fn ask_settings(&mut self, chat: Peer, cx: &mut Context<Self>) {
        let chat_unknown = !self.chat_muted_until.contains_key(&chat);
        let chat_unasked = !self.asking(&Call::PeerSettings(chat));
        let ask_chat = chat_unknown && chat_unasked;
        if ask_chat {
            let me = self.signed_in.as_ref().map(|signed_in| signed_in.me);
            match chats::input_peer_of(&self.peers, me, chat) {
                Ok(peer) => {
                    let body = tl::functions::account::GetNotifySettings {
                        peer: tl::enums::InputNotifyPeer::Peer(tl::types::InputNotifyPeer { peer }),
                    }
                    .to_bytes();
                    self.call(Call::PeerSettings(chat), body, cx);
                }
                Err(_) => {
                    self.chat_muted_until.insert(chat, None);
                    self.release_held(cx);
                }
            }
        }
        let scope = self.scope_of(chat);
        let scope_unknown = !self.scope_muted_until.contains_key(&scope);
        let scope_unasked = !self.asking(&Call::ScopeSettings(scope));
        let ask_scope = scope_unknown && scope_unasked;
        if ask_scope {
            let body = tl::functions::account::GetNotifySettings {
                peer: input_scope(scope),
            }
            .to_bytes();
            self.call(Call::ScopeSettings(scope), body, cx);
        }
    }

    fn ask_settings_still_wanted(&mut self, cx: &mut Context<Self>) {
        for scope in SCOPES {
            let unknown = !self.scope_muted_until.contains_key(&scope);
            let unasked = !self.asking(&Call::ScopeSettings(scope));
            let wanted = unknown && unasked;
            if wanted {
                let body = tl::functions::account::GetNotifySettings {
                    peer: input_scope(scope),
                }
                .to_bytes();
                self.call(Call::ScopeSettings(scope), body, cx);
            }
        }
        let waiting: Vec<Peer> = self.held.keys().copied().collect();
        for chat in waiting {
            self.ask_settings(chat, cx);
        }
    }

    fn release_held(&mut self, cx: &mut Context<Self>) {
        let held = std::mem::take(&mut self.held);
        for notice in held.into_values().flatten() {
            self.noticed(notice, cx);
        }
    }

    fn post(&mut self, notice: Notice, cx: &mut Context<Self>) {
        let chain = self
            .scope
            .as_ref()
            .map(|(chain, _)| chain.as_str())
            .unwrap_or_default();
        let chat_key = notice.chat.key();
        let message_id = notice.id.to_string();
        let link = ducklink::mint(chain, PROGRAM, &[chat_key.as_str(), message_id.as_str()]);
        let someone_in_a_group = notice.sender != notice.chat;
        let body = match someone_in_a_group {
            true => format!(
                "{}{}",
                words::speaker(&chats::name_of(&self.peers, notice.sender)),
                notice.words
            ),
            false => notice.words,
        };
        cx.host().notify::<NotifyPost>(Notification {
            title: chats::name_of(&self.peers, notice.chat),
            body,
            tag: chat_key,
            link: link.unwrap_or_default(),
            ..Notification::default()
        });
        self.posted
            .entry(notice.chat)
            .or_default()
            .insert(notice.id);
    }

    fn read(&mut self, chat: Peer, max_id: i32, cx: &mut Context<Self>) {
        let read = self.read_up_to.entry(chat).or_insert(max_id);
        *read = (*read).max(max_id);
        if let Some(held) = self.held.get_mut(&chat) {
            held.retain(|notice| notice.id > max_id);
        }
        let Some(posted) = self.posted.get_mut(&chat) else {
            return;
        };
        let read_now: Vec<i32> = posted.range(..=max_id).copied().collect();
        for id in &read_now {
            posted.remove(id);
        }
        let the_chats_last_standing_notice_was_read = !read_now.is_empty() && posted.is_empty();
        if the_chats_last_standing_notice_was_read {
            self.posted.remove(&chat);
            cx.host().notify::<NotifySeen>(chat.key());
        }
    }
}
