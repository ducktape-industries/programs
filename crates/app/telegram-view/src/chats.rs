use crate::history::Message;
use crate::words;
use crate::{Telegram, auth::decode, rpc::Rpc};
use grammers_tl_types::{self as tl, Serializable};
use std::collections::{BTreeMap, BTreeSet};
use view::prelude::*;

pub(crate) const LOCAL_FIRST_PAGE_SIZE: i32 = 50;
pub(crate) const ARCHIVE_FOLDER: i32 = 1;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    borsh::BorshDeserialize,
    borsh::BorshSerialize,
)]
pub(crate) enum Peer {
    User(i64),
    Group(i64),
    Channel(i64),
}
impl Peer {
    pub(crate) fn from_tl(peer: &tl::enums::Peer) -> Self {
        match peer {
            tl::enums::Peer::User(p) => Self::User(p.user_id),
            tl::enums::Peer::Chat(p) => Self::Group(p.chat_id),
            tl::enums::Peer::Channel(p) => Self::Channel(p.channel_id),
        }
    }
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        let (kind, id) = key.split_at_checked(1)?;
        let id = id.parse().ok()?;
        match kind {
            "u" => Some(Self::User(id)),
            "g" => Some(Self::Group(id)),
            "c" => Some(Self::Channel(id)),
            _ => None,
        }
    }
    pub(crate) fn key(self) -> String {
        match self {
            Self::User(id) => format!("u{id}"),
            Self::Group(id) => format!("g{id}"),
            Self::Channel(id) => format!("c{id}"),
        }
    }
}

#[derive(Clone, borsh::BorshDeserialize, borsh::BorshSerialize)]
pub(crate) struct PeerInfo {
    pub(crate) name: String,
    hash: Option<i64>,
}

/// A chat in the list: its last message and what the row shows beside it.
pub(crate) struct Dialog {
    pub(crate) peer: Peer,
    pub(crate) id: i32,
    pub(crate) date: i32,
    pub(crate) last: Option<Message>,
    pub(crate) state: DialogState,
}

/// What Telegram keeps per chat for this account: pinned, unread, muted, the draft, how far each side read.
#[derive(Clone, Default)]
pub(crate) struct DialogState {
    pub(crate) pinned: bool,
    pub(crate) unread: i32,
    pub(crate) mentions: i32,
    pub(crate) muted_until: i32,
    pub(crate) draft: Option<String>,
    pub(crate) read_inbox: i32,
    pub(crate) read_outbox: i32,
    pub(crate) archived: bool,
}

/// What the view knows of a person or chat beyond its name: photo, presence, members.
#[derive(Clone, Default)]
pub(crate) struct Profile {
    pub(crate) photo: Option<i64>,
    pub(crate) seen: Option<Seen>,
    pub(crate) verified: bool,
    pub(crate) bot: bool,
    pub(crate) members: Option<i32>,
    pub(crate) online: Option<i32>,
    pub(crate) pinned_message: Option<Message>,
    pub(crate) forum: bool,
    pub(crate) manages_topics: bool,
}

/// When a person was last online, as Telegram tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    OnlineUntil(i32),
    At(i32),
    Recently,
    LastWeek,
    LastMonth,
}

impl Dialog {
    pub(crate) fn of(peer: Peer, last: Message) -> Self {
        Self {
            peer,
            id: last.id,
            date: last.date,
            last: Some(last),
            state: DialogState::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cursor {
    pub(crate) peer: Peer,
    pub(crate) id: i32,
    pub(crate) date: i32,
}

#[derive(Default)]
pub(crate) struct Chats {
    pub(crate) peers: BTreeMap<Peer, PeerInfo>,
    pub(crate) dialogs: Vec<Dialog>,
    pub(crate) after: Option<Cursor>,
    pub(crate) more: bool,
    pub(crate) loaded: bool,
    pub(crate) profiles: BTreeMap<Peer, Profile>,
    pub(crate) typing: BTreeMap<Peer, BTreeSet<Peer>>,
    pub(crate) revealed: Option<Peer>,
    pub(crate) deleting: Option<Peer>,
}

impl Telegram {
    pub(crate) fn peer_name(&self, peer: Peer) -> String {
        name_of(&self.chats.peers, peer)
    }

    pub(crate) fn input_peer(&self, peer: Peer) -> Result<tl::enums::InputPeer, String> {
        input_peer_of(&self.chats.peers, self.live.session.user, peer)
    }

    pub(crate) fn cache_peers(
        &mut self,
        users: Vec<tl::enums::User>,
        chats: Vec<tl::enums::Chat>,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for user in users {
            if let tl::enums::User::User(user) = user {
                let (peer, name, hash, min) = user_named(&user);
                changed |= self.cache_peer(peer, name, hash, min);
                let photo = match &user.photo {
                    Some(tl::enums::UserProfilePhoto::Photo(photo)) => Some(photo.photo_id),
                    _ => None,
                };
                let profile = self.chats.profiles.entry(peer).or_default();
                if !user.min {
                    profile.photo = photo;
                    profile.verified = user.verified;
                    profile.bot = user.bot;
                }
                if let Some(status) = &user.status {
                    profile.seen = seen(status);
                }
                if let Some(photo) = profile.photo {
                    self.want_face(peer, photo, cx);
                }
            }
        }
        for chat in chats {
            let (photo, verified, members) = match &chat {
                tl::enums::Chat::Chat(chat) => (
                    chat_photo(&chat.photo),
                    false,
                    Some(chat.participants_count),
                ),
                tl::enums::Chat::Channel(chat) => (
                    chat_photo(&chat.photo),
                    chat.verified,
                    chat.participants_count,
                ),
                _ => (None, false, None),
            };
            let (forum, manages_topics) = match &chat {
                tl::enums::Chat::Channel(chat) => (
                    chat.forum,
                    chat.creator
                        || matches!(
                            &chat.admin_rights,
                            Some(tl::enums::ChatAdminRights::Rights(rights)) if rights.manage_topics
                        ),
                ),
                _ => (false, false),
            };
            let Some((peer, name, hash, min)) = chat_named(&chat) else {
                continue;
            };
            changed |= self.cache_peer(peer, name, hash, min);
            let profile = self.chats.profiles.entry(peer).or_default();
            profile.forum = forum;
            if !min {
                profile.photo = photo;
                profile.verified = verified;
                profile.manages_topics = manages_topics;
                profile.members = members.or(profile.members);
            }
            if let Some(photo) = profile.photo {
                self.want_face(peer, photo, cx);
            }
        }
        if changed {
            cx.store().set("peers", &self.chats.peers);
        }
    }

    fn cache_peer(&mut self, peer: Peer, name: String, hash: Option<i64>, min: bool) -> bool {
        let previous = self.chats.peers.get(&peer);
        let info = merged(previous, name, hash, min);
        let changed =
            previous.is_none_or(|known| known.hash != info.hash || known.name != info.name);
        self.chats.peers.insert(peer, info);
        changed
    }

    pub(crate) fn read_dialogs(&mut self, older: bool, cx: &mut Context<Self>) {
        let dialogs_request_is_unavailable_or_pending = !self.live.ready
            || self.live.session.user.is_none()
            || self
                .live
                .calls
                .values()
                .any(|call| matches!(call.kind, Rpc::Dialogs));
        if dialogs_request_is_unavailable_or_pending {
            return;
        }
        let after = if older {
            self.chats.after.clone()
        } else {
            None
        };
        let (offset_date, offset_id, offset_peer) = match &after {
            Some(after) => match self.input_peer(after.peer) {
                Ok(peer) => (after.date, after.id, peer),
                Err(why) => {
                    self.failed = Some(why);
                    cx.notify();
                    return;
                }
            },
            None => (0, 0, tl::enums::InputPeer::Empty),
        };
        self.call(
            Rpc::Dialogs,
            tl::functions::messages::GetDialogs {
                exclude_pinned: older,
                folder_id: None,
                offset_date,
                offset_id,
                offset_peer,
                limit: LOCAL_FIRST_PAGE_SIZE,
                hash: 0,
            }
            .to_bytes(),
            cx,
        );
    }

    pub(crate) fn dialogs_reply(
        &mut self,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (dialogs, messages, chats, users, total) =
            match decode::<tl::enums::messages::Dialogs>(body)? {
                tl::enums::messages::Dialogs::Dialogs(page) => {
                    (page.dialogs, page.messages, page.chats, page.users, None)
                }
                tl::enums::messages::Dialogs::Slice(page) => (
                    page.dialogs,
                    page.messages,
                    page.chats,
                    page.users,
                    Some(page.count),
                ),
                tl::enums::messages::Dialogs::NotModified(_) => {
                    self.chats.loaded = true;
                    return Ok(());
                }
            };
        self.cache_peers(users, chats, cx);
        let mut after = None;
        let mut pinned = false;
        for dialog in dialogs {
            let tl::enums::Dialog::Dialog(dialog) = dialog else {
                continue;
            };
            let peer = Peer::from_tl(&dialog.peer);
            if let Peer::Channel(id) = peer {
                let dialog_channel_position = dialog.pts;
                if let Some(pts) = dialog_channel_position {
                    self.channel_position(id, pts, cx);
                }
            }
            let message = messages.iter().find(|message| {
                message.id() == dialog.top_message
                    && message_peer(message, self.live.session.user) == Some(peer)
            });
            let last = message.map(|message| Message::parse(message, self.live.session.user, peer));
            let date = last.as_ref().map_or(0, |last| last.date);
            pinned |= dialog.pinned;
            if !dialog.pinned {
                after = Some(Cursor {
                    peer,
                    id: dialog.top_message,
                    date,
                });
            }
            let tl::enums::PeerNotifySettings::Settings(notify) = &dialog.notify_settings;
            let draft = match &dialog.draft {
                Some(tl::enums::DraftMessage::Message(draft)) => {
                    Some(draft.message.clone()).filter(|text| !text.is_empty())
                }
                _ => None,
            };
            let state = DialogState {
                pinned: dialog.pinned,
                unread: dialog.unread_count,
                mentions: dialog.unread_mentions_count,
                muted_until: notify.mute_until.unwrap_or(0),
                draft,
                read_inbox: dialog.read_inbox_max_id,
                read_outbox: dialog.read_outbox_max_id,
                archived: dialog.folder_id == Some(ARCHIVE_FOLDER),
            };
            self.upsert_dialog(Dialog {
                peer,
                id: dialog.top_message,
                date,
                last,
                state: state.clone(),
            });
            let (read_inbox, unread, mentions) = (state.read_inbox, state.unread, state.mentions);
            if let Some(listed) = self
                .chats
                .dialogs
                .iter_mut()
                .find(|listed| listed.peer == peer)
            {
                listed.state = DialogState {
                    read_inbox: listed.state.read_inbox,
                    unread: listed.state.unread,
                    mentions: listed.state.mentions,
                    ..state
                };
            }
            self.telegram_reported_read_state(peer, read_inbox, unread, Some(mentions));
        }
        self.sort_dialogs();
        self.chats.more = total.is_some_and(|total| (self.chats.dialogs.len() as i32) < total)
            && ((after.is_some() && after != self.chats.after) || (pinned && after.is_none()));
        self.chats.after = after;
        self.chats.loaded = true;
        cx.notify();
        Ok(())
    }

    pub(crate) fn upsert_dialog(&mut self, dialog: Dialog) {
        if let Some(old) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|old| old.peer == dialog.peer)
        {
            if (dialog.date, dialog.id) >= (old.date, old.id) {
                old.id = dialog.id;
                old.date = dialog.date;
                old.last = dialog.last;
            }
        } else {
            self.chats.dialogs.push(dialog);
        }
        self.sort_dialogs();
    }

    fn sort_dialogs(&mut self) {
        self.chats.dialogs.sort_by(|a, b| {
            b.state
                .pinned
                .cmp(&a.state.pinned)
                .then_with(|| b.date.cmp(&a.date))
                .then_with(|| b.id.cmp(&a.id))
                .then_with(|| a.peer.cmp(&b.peer))
        });
    }
}

pub(crate) fn name_of(peers: &BTreeMap<Peer, PeerInfo>, peer: Peer) -> String {
    peers
        .get(&peer)
        .map(|info| info.name.clone())
        .unwrap_or_else(|| match peer {
            Peer::User(id) => words::user(id),
            Peer::Group(id) => words::group(id),
            Peer::Channel(id) => words::channel(id),
        })
}

pub(crate) fn input_peer_of(
    peers: &BTreeMap<Peer, PeerInfo>,
    me: Option<i64>,
    peer: Peer,
) -> Result<tl::enums::InputPeer, String> {
    if matches!(peer, Peer::User(id) if me == Some(id)) {
        return Ok(tl::enums::InputPeer::PeerSelf);
    }
    let hash = || {
        peers
            .get(&peer)
            .and_then(|info| info.hash)
            .ok_or_else(|| words::NO_CHAT_HASH.to_owned())
    };
    Ok(match peer {
        Peer::User(user_id) => tl::enums::InputPeer::User(tl::types::InputPeerUser {
            user_id,
            access_hash: hash()?,
        }),
        Peer::Group(chat_id) => tl::enums::InputPeer::Chat(tl::types::InputPeerChat { chat_id }),
        Peer::Channel(channel_id) => tl::enums::InputPeer::Channel(tl::types::InputPeerChannel {
            channel_id,
            access_hash: hash()?,
        }),
    })
}

pub(crate) fn user_named(user: &tl::types::User) -> (Peer, String, Option<i64>, bool) {
    let name = [
        user.first_name.as_deref().unwrap_or(""),
        user.last_name.as_deref().unwrap_or(""),
    ]
    .join(" ")
    .trim()
    .to_owned();
    let name = match name.is_empty() {
        true => user
            .username
            .clone()
            .unwrap_or_else(|| words::user(user.id)),
        false => name,
    };
    let hash = match user.min {
        true => None,
        false => user.access_hash,
    };
    (Peer::User(user.id), name, hash, user.min)
}

pub(crate) fn chat_named(chat: &tl::enums::Chat) -> Option<(Peer, String, Option<i64>, bool)> {
    Some(match chat {
        tl::enums::Chat::Chat(chat) => (Peer::Group(chat.id), chat.title.clone(), None, false),
        tl::enums::Chat::Forbidden(chat) => (Peer::Group(chat.id), chat.title.clone(), None, false),
        tl::enums::Chat::Channel(chat) => (
            Peer::Channel(chat.id),
            chat.title.clone(),
            match chat.min {
                true => None,
                false => chat.access_hash,
            },
            chat.min,
        ),
        tl::enums::Chat::ChannelForbidden(chat) => (
            Peer::Channel(chat.id),
            chat.title.clone(),
            Some(chat.access_hash),
            false,
        ),
        _ => return None,
    })
}

pub(crate) fn named(
    users: &[tl::enums::User],
    chats: &[tl::enums::Chat],
) -> Vec<(Peer, String, Option<i64>, bool)> {
    let users = users.iter().filter_map(|user| match user {
        tl::enums::User::User(user) => Some(user_named(user)),
        tl::enums::User::Empty(_) => None,
    });
    users.chain(chats.iter().filter_map(chat_named)).collect()
}

pub(crate) fn merged(
    previous: Option<&PeerInfo>,
    name: String,
    hash: Option<i64>,
    min: bool,
) -> PeerInfo {
    let hash = hash.or(previous.and_then(|info| info.hash));
    let name_preserving_previous_for_min_object = match previous {
        Some(info) if min => info.name.clone(),
        _ => name,
    };
    PeerInfo {
        name: name_preserving_previous_for_min_object,
        hash,
    }
}

fn chat_photo(photo: &tl::enums::ChatPhoto) -> Option<i64> {
    match photo {
        tl::enums::ChatPhoto::Photo(photo) => Some(photo.photo_id),
        tl::enums::ChatPhoto::Empty => None,
    }
}

pub(crate) fn seen(status: &tl::enums::UserStatus) -> Option<Seen> {
    use tl::enums::UserStatus as Status;
    Some(match status {
        Status::Empty => return None,
        Status::Online(online) => Seen::OnlineUntil(online.expires),
        Status::Offline(offline) => Seen::At(offline.was_online),
        Status::Recently(_) => Seen::Recently,
        Status::LastWeek(_) => Seen::LastWeek,
        Status::LastMonth(_) => Seen::LastMonth,
    })
}

pub(crate) fn message_peer(message: &tl::enums::Message, me: Option<i64>) -> Option<Peer> {
    let (peer, from) = match message {
        tl::enums::Message::Message(message) => (
            Some(Peer::from_tl(&message.peer_id)),
            message.from_id.as_ref(),
        ),
        tl::enums::Message::Service(message) => (
            Some(Peer::from_tl(&message.peer_id)),
            message.from_id.as_ref(),
        ),
        tl::enums::Message::Empty(message) => (message.peer_id.as_ref().map(Peer::from_tl), None),
    };
    if peer == me.map(Peer::User) {
        from.map(Peer::from_tl).or(peer)
    } else {
        peer
    }
}

impl Telegram {
    pub(crate) fn read_details(&mut self, peer: Peer, cx: &mut Context<Self>) {
        let body = match (peer, self.input_peer(peer)) {
            (Peer::User(_), _) => return,
            (Peer::Group(chat_id), _) => {
                tl::functions::messages::GetFullChat { chat_id }.to_bytes()
            }
            (Peer::Channel(_), Ok(tl::enums::InputPeer::Channel(channel))) => {
                tl::functions::channels::GetFullChannel {
                    channel: input_channel(&channel),
                }
                .to_bytes()
            }
            (Peer::Channel(_), _) => return,
        };
        self.call(Rpc::Details(peer), body, cx);
        if let Ok(input) = self.input_peer(peer) {
            self.call(
                Rpc::Onlines(peer),
                tl::functions::messages::GetOnlines { peer: input }.to_bytes(),
                cx,
            );
        }
    }

    pub(crate) fn details_reply(
        &mut self,
        peer: Peer,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::messages::ChatFull::Full(full) =
            decode::<tl::enums::messages::ChatFull>(body)?;
        self.cache_peers(full.users, full.chats, cx);
        let (members, pinned) = match full.full_chat {
            tl::enums::ChatFull::Full(chat) => {
                let members = match chat.participants {
                    tl::enums::ChatParticipants::Participants(list) => {
                        Some(list.participants.len() as i32)
                    }
                    _ => None,
                };
                (members, chat.pinned_msg_id)
            }
            tl::enums::ChatFull::ChannelFull(channel) => {
                (channel.participants_count, channel.pinned_msg_id)
            }
            tl::enums::ChatFull::CommunityFull(_) => (None, None),
        };
        let profile = self.chats.profiles.entry(peer).or_default();
        profile.members = members.or(profile.members);
        let Some(pinned) = pinned else {
            profile.pinned_message = None;
            return Ok(());
        };
        let id = vec![tl::enums::InputMessage::Id(tl::types::InputMessageId {
            id: pinned,
        })];
        let body = match self.input_peer(peer) {
            Ok(tl::enums::InputPeer::Channel(channel)) => tl::functions::channels::GetMessages {
                channel: input_channel(&channel),
                id,
            }
            .to_bytes(),
            _ => tl::functions::messages::GetMessages { id }.to_bytes(),
        };
        self.call(Rpc::Pinned(peer), body, cx);
        Ok(())
    }

    pub(crate) fn onlines_reply(&mut self, peer: Peer, body: &[u8]) -> Result<(), String> {
        let tl::enums::ChatOnlines::Onlines(onlines) = decode::<tl::enums::ChatOnlines>(body)?;
        self.chats.profiles.entry(peer).or_default().online = Some(onlines.onlines);
        Ok(())
    }

    pub(crate) fn pinned_reply(
        &mut self,
        peer: Peer,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (messages, chats, users) = match decode::<tl::enums::messages::Messages>(body)? {
            tl::enums::messages::Messages::Messages(page) => {
                (page.messages, page.chats, page.users)
            }
            tl::enums::messages::Messages::Slice(page) => (page.messages, page.chats, page.users),
            tl::enums::messages::Messages::ChannelMessages(page) => {
                (page.messages, page.chats, page.users)
            }
            tl::enums::messages::Messages::NotModified(_) => return Ok(()),
        };
        self.cache_peers(users, chats, cx);
        let me = self.live.session.user;
        let pinned = messages
            .iter()
            .find(|message| !matches!(message, tl::enums::Message::Empty(_)))
            .map(|message| Message::parse(message, me, peer));
        self.chats.profiles.entry(peer).or_default().pinned_message = pinned;
        Ok(())
    }
}

pub(crate) fn input_channel(channel: &tl::types::InputPeerChannel) -> tl::enums::InputChannel {
    tl::enums::InputChannel::Channel(tl::types::InputChannel {
        channel_id: channel.channel_id,
        access_hash: channel.access_hash,
    })
}
