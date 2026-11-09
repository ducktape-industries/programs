//! A forum group's topics: the list with each topic's icon, state and last message, kept
//! current by updates, and the create, edit, pin, mute, close, reopen and delete calls.
use crate::{
    Telegram,
    auth::decode,
    chats::Peer,
    history::{History, Message, Service},
    random,
    rpc::Rpc,
};
use grammers_tl_types::{self as tl, Serializable};
use std::collections::BTreeMap;
use view::prelude::*;

pub(crate) const GENERAL: i32 = 1;
const PAGE: i32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Warning,
    Agent,
    Success,
    Danger,
}

pub(crate) const SWATCHES: [(Tone, i32); 5] = [
    (Tone::Neutral, 0x6FB9F0),
    (Tone::Warning, 0xFFD67E),
    (Tone::Agent, 0xCB86DB),
    (Tone::Success, 0x8EEE98),
    (Tone::Danger, 0xFB6F5F),
];

pub(crate) fn tone(color: i32) -> Tone {
    match color {
        0xFFD67E => Tone::Warning,
        0xCB86DB => Tone::Agent,
        0x8EEE98 => Tone::Success,
        0xFF93B2 | 0xFB6F5F => Tone::Danger,
        _ => Tone::Neutral,
    }
}

#[derive(Clone)]
pub(crate) struct Topic {
    pub(crate) id: i32,
    pub(crate) title: String,
    pub(crate) color: i32,
    pub(crate) emoji: Option<i64>,
    pub(crate) pinned: bool,
    pub(crate) closed: bool,
    pub(crate) mine: bool,
    pub(crate) unread: i32,
    pub(crate) mentions: i32,
    pub(crate) read_inbox: i32,
    pub(crate) muted_until: i32,
    pub(crate) top: i32,
    pub(crate) date: i32,
    pub(crate) last: Option<Message>,
}

impl Topic {
    fn of(topic: &tl::types::ForumTopic, last: Option<Message>) -> Self {
        let muted_until = match &topic.notify_settings {
            tl::enums::PeerNotifySettings::Settings(settings) => settings.mute_until.unwrap_or(0),
        };
        Self {
            id: topic.id,
            title: topic.title.clone(),
            color: topic.icon_color,
            emoji: topic.icon_emoji_id.filter(|id| *id != 0),
            pinned: topic.pinned,
            closed: topic.closed,
            mine: topic.my,
            unread: topic.unread_count,
            mentions: topic.unread_mentions_count,
            read_inbox: topic.read_inbox_max_id,
            muted_until,
            top: topic.top_message,
            date: last.as_ref().map_or(topic.date, |last| last.date),
            last,
        }
    }
}

pub(crate) struct Topics {
    pub(crate) peer: Peer,
    pub(crate) list: Vec<Topic>,
    pub(crate) loaded: bool,
    pub(crate) more: bool,
    after: (i32, i32, i32),
}

impl Topics {
    fn new(peer: Peer) -> Self {
        Self {
            peer,
            list: Vec::new(),
            loaded: false,
            more: false,
            after: (0, 0, 0),
        }
    }

    pub(crate) fn get(&self, id: i32) -> Option<&Topic> {
        self.list.iter().find(|topic| topic.id == id)
    }

    fn get_mut(&mut self, id: i32) -> Option<&mut Topic> {
        self.list.iter_mut().find(|topic| topic.id == id)
    }

    fn upsert(&mut self, topic: Topic) {
        match self.get_mut(topic.id) {
            Some(known) => *known = topic,
            None => self.list.push(topic),
        }
    }

    fn sort(&mut self) {
        self.list.sort_by(|a, b| match (a.pinned, b.pinned) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (false, false) => b.date.cmp(&a.date).then(b.id.cmp(&a.id)),
        });
    }
}

#[derive(Clone)]
pub(crate) struct TopicRead {
    peer: Peer,
    topic: i32,
    cleared: i32,
    mentions: i32,
    before: i32,
    sent: i32,
}

#[derive(Default)]
pub(crate) struct Icons {
    pub(crate) alts: BTreeMap<i64, String>,
    pub(crate) order: Vec<i64>,
    asked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sheet {
    New,
    Edit(i32),
}

pub(crate) struct Editing {
    pub(crate) sheet: Sheet,
    pub(crate) color: i32,
    pub(crate) emoji: Option<i64>,
    pub(crate) busy: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Menu {
    pub(crate) topic: i32,
    pub(crate) at: Option<view::Point<Pixels>>,
}

#[derive(Default)]
pub(crate) struct Forum {
    pub(crate) open: Option<Topics>,
    pub(crate) icons: Icons,
    pub(crate) editing: Option<Editing>,
    pub(crate) menu: Option<Menu>,
    pub(crate) title: TextField,
}

pub(crate) fn topic_of(message: &tl::enums::Message) -> Option<i32> {
    let header = match message {
        tl::enums::Message::Message(message) => message.reply_to.as_ref(),
        tl::enums::Message::Service(message) => {
            if let tl::enums::MessageAction::TopicCreate(_) = &message.action {
                return Some(message.id);
            }
            message.reply_to.as_ref()
        }
        tl::enums::Message::Empty(_) => None,
    };
    match header? {
        tl::enums::MessageReplyHeader::Header(header) if header.forum_topic => {
            header.reply_to_top_id.or(header.reply_to_msg_id)
        }
        _ => None,
    }
}

impl Telegram {
    pub(crate) fn is_forum(&self, peer: Peer) -> bool {
        self.chats
            .profiles
            .get(&peer)
            .is_some_and(|profile| profile.forum)
    }

    pub(crate) fn may_change_topic(&self, topic: &Topic) -> bool {
        let peer = self.forum.open.as_ref().map(|topics| topics.peer);
        let manages = peer
            .and_then(|peer| self.chats.profiles.get(&peer))
            .is_some_and(|profile| profile.manages_topics);
        manages || topic.mine
    }

    pub(crate) fn manages_topics(&self) -> bool {
        self.forum
            .open
            .as_ref()
            .and_then(|topics| self.chats.profiles.get(&topics.peer))
            .is_some_and(|profile| profile.manages_topics)
    }

    pub(crate) fn open_topic_row(&self) -> Option<&Topic> {
        let topic = self.history.as_ref()?.topic?;
        self.forum.open.as_ref()?.get(topic)
    }

    pub(crate) fn open_forum(&mut self, peer: Peer, cx: &mut Context<Self>) {
        self.forum.open = Some(Topics::new(peer));
        self.forum.menu = None;
        self.forum.editing = None;
        self.history = None;
        self.failed = None;
        self.read_topics(false, cx);
        self.read_details(peer, cx);
        cx.notify();
    }

    pub(crate) fn close_forum(&mut self, cx: &mut Context<Self>) {
        self.forum.open = None;
        self.forum.menu = None;
        self.forum.editing = None;
        self.history = None;
        cx.notify();
    }

    pub(crate) fn open_topic(&mut self, topic: i32, cx: &mut Context<Self>) {
        let Some(topics) = &self.forum.open else {
            return;
        };
        let unread_after = topics
            .get(topic)
            .filter(|row| row.unread > 0)
            .map(|row| row.read_inbox);
        self.history = Some(History::new(topics.peer, Some(topic), unread_after));
        self.forum.menu = None;
        self.failed = None;
        self.compose.reset("");
        self.read_history(false, cx);
        cx.notify();
    }

    pub(crate) fn read_topics(&mut self, older: bool, cx: &mut Context<Self>) {
        let Some(topics) = &self.forum.open else {
            return;
        };
        let peer = topics.peer;
        let topics_request_is_unavailable_or_pending = !self.live.ready
            || self
                .live
                .calls
                .values()
                .any(|call| matches!(call.kind, Rpc::Topics(asked, paging) if asked == peer && paging == older));
        if topics_request_is_unavailable_or_pending || (older && !topics.more) {
            return;
        }
        let (offset_date, offset_id, offset_topic) = match older {
            true => topics.after,
            false => (0, 0, 0),
        };
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        self.call(
            Rpc::Topics(peer, older),
            tl::functions::messages::GetForumTopics {
                peer: input,
                q: None,
                offset_date,
                offset_id,
                offset_topic,
                limit: PAGE,
            }
            .to_bytes(),
            cx,
        );
        if !self.forum.icons.asked {
            self.forum.icons.asked = true;
            self.call(
                Rpc::TopicIcons,
                tl::functions::messages::GetStickerSet {
                    stickerset: tl::enums::InputStickerSet::EmojiDefaultTopicIcons,
                    hash: 0,
                }
                .to_bytes(),
                cx,
            );
        }
    }

    pub(crate) fn topics_reply(
        &mut self,
        peer: Peer,
        older: bool,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::messages::ForumTopics::Topics(page) = decode(body)?;
        self.cache_peers(page.users, page.chats, cx);
        let me = self.live.session.user;
        let lasts: BTreeMap<i32, Message> = page
            .messages
            .iter()
            .map(|message| {
                let row = Message::parse(message, me, peer);
                (row.id, row)
            })
            .collect();
        let Some(topics) = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
        else {
            return Ok(());
        };
        let older_page_of_a_list_read_again = older && !topics.loaded;
        if older_page_of_a_list_read_again {
            return Ok(());
        }
        if !older {
            topics.list.clear();
        }
        let count = page.topics.len();
        for topic in &page.topics {
            if let tl::enums::ForumTopic::Topic(topic) = topic {
                let row = Topic::of(topic, lasts.get(&topic.top_message).cloned());
                topics.after = (row.date, row.top, row.id);
                topics.upsert(row);
            }
        }
        topics.more = count == PAGE as usize && page.count as usize > topics.list.len();
        topics.loaded = true;
        topics.sort();
        cx.notify();
        Ok(())
    }

    pub(crate) fn icons_reply(&mut self, body: &[u8]) -> Result<(), String> {
        let tl::enums::messages::StickerSet::Set(set) = decode(body)? else {
            return Ok(());
        };
        let icons = &mut self.forum.icons;
        icons.order.clear();
        for document in set.documents {
            let tl::enums::Document::Document(document) = document else {
                continue;
            };
            let alt = document
                .attributes
                .iter()
                .find_map(|attribute| match attribute {
                    tl::enums::DocumentAttribute::CustomEmoji(emoji) => Some(emoji.alt.clone()),
                    _ => None,
                });
            if let Some(alt) = alt {
                icons.alts.insert(document.id, alt);
                icons.order.push(document.id);
            }
        }
        Ok(())
    }

    pub(crate) fn topic_arrived(
        &mut self,
        peer: Peer,
        message: &tl::enums::Message,
        row: &Message,
        new: bool,
    ) {
        let Some(topics) = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
        else {
            return;
        };
        let id = row.topic.unwrap_or(GENERAL);
        if let tl::enums::Message::Service(service) = message
            && let tl::enums::MessageAction::TopicCreate(created) = &service.action
            && topics.get(id).is_none()
        {
            topics.list.push(Topic {
                id,
                title: created.title.clone(),
                color: created.icon_color,
                emoji: created.icon_emoji_id.filter(|emoji| *emoji != 0),
                pinned: false,
                closed: false,
                mine: row.out,
                unread: 0,
                mentions: 0,
                read_inbox: id,
                muted_until: 0,
                top: id,
                date: row.date,
                last: None,
            });
        }
        let Some(topic) = topics.get_mut(id) else {
            return;
        };
        if let tl::enums::Message::Service(service) = message
            && let tl::enums::MessageAction::TopicEdit(edit) = &service.action
        {
            if let Some(title) = &edit.title {
                topic.title = title.clone();
            }
            if let Some(emoji) = edit.icon_emoji_id {
                topic.emoji = (emoji != 0).then_some(emoji);
            }
            if let Some(closed) = edit.closed {
                topic.closed = closed;
            }
        }
        if row.id >= topic.top {
            topic.top = row.id;
            topic.date = row.date;
            topic.last = Some(row.clone());
        }
        let incoming = new && !row.out && row.id > topic.read_inbox;
        if incoming {
            topic.unread += 1;
        }
        topics.sort();
    }

    pub(crate) fn topic_pinned(&mut self, peer: Peer, id: i32, pinned: bool) {
        let Some(topics) = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
        else {
            return;
        };
        if let Some(topic) = topics.get_mut(id) {
            topic.pinned = pinned;
        }
        topics.sort();
    }

    pub(crate) fn topic_read(&mut self, peer: Peer, id: i32, read_max: i32) {
        let topic = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
            .and_then(|topics| topics.get_mut(id));
        if let Some(topic) = topic.filter(|topic| read_max > topic.read_inbox) {
            topic.read_inbox = read_max;
            if read_max >= topic.top {
                topic.unread = 0;
                topic.mentions = 0;
            }
        }
    }

    pub(crate) fn read_topic(&mut self, peer: Peer, id: i32, newest: i32, cx: &mut Context<Self>) {
        let topic = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
            .and_then(|topics| topics.get_mut(id));
        let Some(topic) = topic.filter(|topic| topic.unread > 0) else {
            return;
        };
        let ack = TopicRead {
            peer,
            topic: id,
            cleared: topic.unread,
            mentions: topic.mentions,
            before: topic.read_inbox,
            sent: topic.read_inbox.max(newest),
        };
        let cleared = topic.unread;
        topic.unread = 0;
        topic.mentions = 0;
        topic.read_inbox = ack.sent;
        if let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == peer)
        {
            dialog.state.unread = (dialog.state.unread - cleared).max(0);
        }
        let Ok(input) = self.input_peer(peer) else {
            return;
        };
        self.call(
            Rpc::ReadTopic(ack),
            tl::functions::messages::ReadDiscussion {
                peer: input,
                msg_id: id,
                read_max_id: newest,
            }
            .to_bytes(),
            cx,
        );
    }

    pub(crate) fn topic_read_refused(&mut self, refused: TopicRead) {
        self.failed = Some(crate::words::READ_REFUSED.into());
        let topic = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == refused.peer)
            .and_then(|topics| topics.get_mut(refused.topic))
            .filter(|topic| topic.read_inbox == refused.sent);
        let Some(topic) = topic else {
            return;
        };
        topic.unread += refused.cleared;
        topic.mentions += refused.mentions;
        topic.read_inbox = refused.before;
        if let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == refused.peer)
        {
            dialog.state.unread += refused.cleared;
        }
    }
}

pub(crate) fn reply_to(
    topic: Option<i32>,
    forum: bool,
    message: Option<i32>,
) -> Option<tl::enums::InputReplyTo> {
    let topic = topic.filter(|topic| !forum || *topic != GENERAL);
    Some(tl::enums::InputReplyTo::Message(
        tl::types::InputReplyToMessage {
            reply_to_msg_id: message.or(topic)?,
            top_msg_id: topic.filter(|_| forum),
            reply_to_peer_id: None,
            quote_text: None,
            quote_entities: None,
            quote_offset: None,
            monoforum_peer_id: None,
            todo_item_id: None,
            poll_option: None,
        },
    ))
}

impl Telegram {
    fn change_topic(
        &mut self,
        body: impl FnOnce(tl::enums::InputPeer) -> Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let Some(peer) = self.forum.open.as_ref().map(|topics| topics.peer) else {
            return;
        };
        self.forum.menu = None;
        match self.input_peer(peer) {
            Ok(input) => self.call(Rpc::TopicChange, body(input), cx),
            Err(why) => self.failed = Some(why),
        }
        cx.notify();
    }

    pub(crate) fn pin_topic(&mut self, topic: i32, pinned: bool, cx: &mut Context<Self>) {
        self.change_topic(
            |peer| {
                tl::functions::messages::UpdatePinnedForumTopic {
                    peer,
                    topic_id: topic,
                    pinned,
                }
                .to_bytes()
            },
            cx,
        );
    }

    pub(crate) fn close_topic(&mut self, topic: i32, closed: bool, cx: &mut Context<Self>) {
        self.change_topic(
            |peer| {
                tl::functions::messages::EditForumTopic {
                    peer,
                    topic_id: topic,
                    title: None,
                    icon_emoji_id: None,
                    closed: Some(closed),
                    hidden: None,
                }
                .to_bytes()
            },
            cx,
        );
    }

    pub(crate) fn mute_topic(&mut self, topic: i32, mute: bool, cx: &mut Context<Self>) {
        let Some(peer) = self.forum.open.as_ref().map(|topics| topics.peer) else {
            return;
        };
        self.forum.menu = None;
        let until = match mute {
            true => i32::MAX,
            false => 0,
        };
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let body = tl::functions::account::UpdateNotifySettings {
            peer: tl::enums::InputNotifyPeer::InputNotifyForumTopic(
                tl::types::InputNotifyForumTopic {
                    peer: input,
                    top_msg_id: topic,
                },
            ),
            settings: tl::enums::InputPeerNotifySettings::Settings(
                tl::types::InputPeerNotifySettings {
                    show_previews: None,
                    silent: None,
                    mute_until: Some(until),
                    sound: None,
                    stories_muted: None,
                    stories_hide_sender: None,
                    stories_sound: None,
                },
            ),
        }
        .to_bytes();
        self.call(Rpc::TopicMuted(peer, topic, until), body, cx);
    }

    pub(crate) fn topic_muted(&mut self, peer: Peer, id: i32, until: i32) {
        let topic = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
            .and_then(|topics| topics.get_mut(id));
        if let Some(topic) = topic {
            topic.muted_until = until;
        }
    }

    pub(crate) fn delete_topic(&mut self, topic: i32, cx: &mut Context<Self>) {
        let Some(peer) = self.forum.open.as_ref().map(|topics| topics.peer) else {
            return;
        };
        self.forum.menu = None;
        self.delete_topic_in(peer, topic, cx);
    }

    fn delete_topic_in(&mut self, peer: Peer, topic: i32, cx: &mut Context<Self>) {
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let body = tl::functions::messages::DeleteTopicHistory {
            peer: input,
            top_msg_id: topic,
        }
        .to_bytes();
        self.call(Rpc::TopicDeleted(peer, topic), body, cx);
    }

    pub(crate) fn topic_deleted(
        &mut self,
        peer: Peer,
        id: i32,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::messages::AffectedHistory::History(affected) = decode(body)?;
        if affected.offset > 0 {
            self.delete_topic_in(peer, id, cx);
            return Ok(());
        }
        if let Some(topics) = self
            .forum
            .open
            .as_mut()
            .filter(|topics| topics.peer == peer)
        {
            topics.list.retain(|topic| topic.id != id);
        }
        let deleted_topic_is_open = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == peer && history.topic == Some(id));
        if deleted_topic_is_open {
            self.history = None;
        }
        cx.notify();
        Ok(())
    }

    pub(crate) fn topic_changed(
        &mut self,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let updates = decode::<tl::enums::Updates>(body)?;
        self.forum.editing = None;
        self.receive_updates(updates, cx);
        self.read_topics(false, cx);
        cx.notify();
        Ok(())
    }

    pub(crate) fn topic_refused(&mut self, why: String, cx: &mut Context<Self>) {
        if let Some(editing) = &mut self.forum.editing {
            editing.busy = false;
        }
        self.failed = Some(why);
        cx.notify();
    }

    pub(crate) fn menu_for_topic(
        &mut self,
        topic: i32,
        at: Option<view::Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        self.forum.menu = Some(Menu { topic, at });
        cx.notify();
    }

    pub(crate) fn close_topic_menu(&mut self, cx: &mut Context<Self>) {
        self.forum.menu = None;
        cx.notify();
    }

    pub(crate) fn start_topic_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        let editing = match sheet {
            Sheet::New => Some((String::new(), SWATCHES[0].1, None)),
            Sheet::Edit(id) => self
                .forum
                .open
                .as_ref()
                .and_then(|topics| topics.get(id))
                .map(|topic| (topic.title.clone(), topic.color, topic.emoji)),
        };
        let Some((title, color, emoji)) = editing else {
            return;
        };
        self.forum.menu = None;
        self.forum.title.reset(&title);
        self.forum.editing = Some(Editing {
            sheet,
            color,
            emoji,
            busy: false,
        });
        cx.notify();
    }

    pub(crate) fn cancel_topic_sheet(&mut self, cx: &mut Context<Self>) {
        self.forum.editing = None;
        cx.notify();
    }

    pub(crate) fn pick_topic_color(&mut self, color: i32, cx: &mut Context<Self>) {
        if let Some(editing) = &mut self.forum.editing {
            editing.color = color;
            editing.emoji = None;
        }
        cx.notify();
    }

    pub(crate) fn pick_topic_emoji(&mut self, emoji: Option<i64>, cx: &mut Context<Self>) {
        if let Some(editing) = &mut self.forum.editing {
            editing.emoji = emoji;
        }
        cx.notify();
    }

    pub(crate) fn save_topic_sheet(&mut self, cx: &mut Context<Self>) {
        let title = self.forum.title.text().trim().to_owned();
        let Some(editing) = self.forum.editing.as_mut().filter(|editing| !editing.busy) else {
            return;
        };
        if title.is_empty() {
            return;
        }
        editing.busy = true;
        let (sheet, color, emoji) = (editing.sheet, editing.color, editing.emoji);
        self.failed = None;
        self.change_topic(
            |peer| match sheet {
                Sheet::New => tl::functions::messages::CreateForumTopic {
                    title_missing: false,
                    peer,
                    title,
                    icon_color: Some(color),
                    icon_emoji_id: emoji,
                    random_id: i64::from_le_bytes(random::bytes()),
                    send_as: None,
                }
                .to_bytes(),
                Sheet::Edit(topic) => tl::functions::messages::EditForumTopic {
                    peer,
                    topic_id: topic,
                    title: Some(title),
                    icon_emoji_id: Some(emoji.unwrap_or(0)),
                    closed: None,
                    hidden: None,
                }
                .to_bytes(),
            },
            cx,
        );
    }
}

pub(crate) fn service(action: &tl::enums::MessageAction) -> Option<Service> {
    match action {
        tl::enums::MessageAction::TopicCreate(created) => {
            Some(Service::Created(created.title.clone()))
        }
        tl::enums::MessageAction::TopicEdit(edit) => Some(match (&edit.title, edit.closed) {
            (_, Some(true)) => Service::TopicClosed,
            (_, Some(false)) => Service::TopicReopened,
            (Some(title), None) => Service::TopicRenamed(title.clone()),
            (None, None) => Service::TopicIcon,
        }),
        _ => None,
    }
}
