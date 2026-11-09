use crate::{
    Telegram,
    auth::decode,
    chats::{LOCAL_FIRST_PAGE_SIZE, Peer, input_channel, message_peer},
    rpc::Rpc,
    words,
};
use grammers_tl_types::{self as tl, Serializable};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use view::prelude::*;

/// One message as the chat draws it: who sent it, its words, and what rides with them.
#[derive(Clone)]
pub(crate) struct Message {
    pub(crate) id: i32,
    pub(crate) sender: Peer,
    pub(crate) author: Option<String>,
    pub(crate) date: i32,
    pub(crate) text: String,
    pub(crate) out: bool,
    pub(crate) edited: bool,
    pub(crate) reply_to: Option<Reply>,
    pub(crate) reactions: Vec<Reaction>,
    pub(crate) media: Option<Media>,
    pub(crate) service: Option<Service>,
    pub(crate) topic: Option<i32>,
    pub(crate) thread: Option<i32>,
    pub(crate) comments: Option<Comments>,
    pub(crate) forward: Option<Forward>,
}

#[derive(Clone)]
pub(crate) struct Forward {
    pub(crate) from: Option<Peer>,
    pub(crate) name: Option<String>,
}

/// The message a reply quotes: its id, and the quoted words when Telegram sends them.
#[derive(Clone)]
pub(crate) struct Reply {
    pub(crate) id: i32,
    pub(crate) quote: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Comments {
    pub(crate) count: i32,
    pub(crate) repliers: Vec<Peer>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Post {
    pub(crate) channel: Peer,
    pub(crate) id: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Latest,
    Older(i32),
    Around(i32),
    Newer(i32),
}

/// One reaction under a message: the emoji, how many chose it, and whether you did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reaction {
    pub(crate) emoji: String,
    pub(crate) count: i32,
    pub(crate) mine: bool,
}

/// What a message carries besides its words.
#[derive(Clone)]
pub(crate) enum Media {
    Photo(Picture),
    File {
        name: String,
        size: i64,
    },
    Voice {
        seconds: i32,
        wave: Vec<u8>,
        unplayed: bool,
    },
    Link {
        site: String,
        title: String,
        description: String,
    },
    Sticker(crate::stickers::Sticker),
    Other(&'static str),
}

/// A mark-read Telegram has not answered yet: the chat, how far it reads, and what it cleared on this device.
#[derive(Clone)]
pub(crate) struct ReadAck {
    peer: Peer,
    read_inbox_sent: i32,
    read_inbox_before: i32,
    unread_cleared: i32,
    mentions_cleared: i32,
}

/// A photo message's picture: where to read it and its shape.
#[derive(Clone)]
pub(crate) struct Picture {
    pub(crate) id: i64,
    pub(crate) access_hash: i64,
    pub(crate) file_reference: Vec<u8>,
    pub(crate) size: String,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// A service line: who did what to the chat.
#[derive(Clone)]
pub(crate) enum Service {
    Added(Vec<Peer>),
    Removed(Peer),
    Joined,
    Created(String),
    Renamed(String),
    Pinned,
    TopicRenamed(String),
    TopicClosed,
    TopicReopened,
    TopicIcon,
    Other,
}

pub(crate) struct History {
    pub(crate) peer: Peer,
    pub(crate) topic: Option<i32>,
    pub(crate) messages: BTreeMap<i32, Message>,
    pub(crate) before: Option<i32>,
    pub(crate) more: bool,
    pub(crate) loaded: bool,
    pub(crate) unread_after: Option<i32>,
    pub(crate) enlarged: Option<Picture>,
    pub(crate) picking: bool,
    pub(crate) comments: Option<Post>,
    pub(crate) newer: bool,
    pub(crate) replying: Option<i32>,
    rows: ListState,
    drawn: RefCell<Vec<i32>>,
    follow: Cell<bool>,
    reveal: Cell<Option<i32>>,
}

const OVERDRAW: f32 = 600.;

impl History {
    pub(crate) fn new(peer: Peer, topic: Option<i32>, unread_after: Option<i32>) -> Self {
        let rows = ListState::new(0, ListAlignment::Bottom, px(OVERDRAW));
        rows.set_follow_mode(FollowMode::Tail);
        Self {
            peer,
            topic,
            messages: BTreeMap::new(),
            before: None,
            more: false,
            loaded: false,
            unread_after,
            enlarged: None,
            picking: false,
            comments: None,
            newer: false,
            replying: None,
            rows,
            drawn: RefCell::default(),
            follow: Cell::new(false),
            reveal: Cell::new(None),
        }
    }

    pub(crate) fn to_end(&self) {
        self.follow.set(true);
    }

    pub(crate) fn shows(&self, message: &Message) -> bool {
        match (self.comments, self.topic) {
            (Some(_), Some(root)) => message.id == root || message.thread == Some(root),
            (_, topic) => {
                topic.is_none_or(|topic| message.topic.unwrap_or(crate::topics::GENERAL) == topic)
            }
        }
    }

    pub(crate) fn takes(&self, message: &Message) -> bool {
        let past_the_window = self.newer
            && self
                .messages
                .keys()
                .next_back()
                .is_some_and(|newest| message.id > *newest);
        self.shows(message) && !past_the_window
    }

    pub(crate) fn reveal(&self, id: i32) {
        self.reveal.set(Some(id));
    }

    pub(crate) fn drawn(&self, keys: Vec<i32>) -> ListState {
        let mut drawn = self.drawn.borrow_mut();
        if *drawn != keys {
            let start = drawn
                .iter()
                .zip(&keys)
                .take_while(|(old, new)| old == new)
                .count();
            let end = drawn[start..]
                .iter()
                .rev()
                .zip(keys[start..].iter().rev())
                .take_while(|(old, new)| old == new)
                .count();
            self.rows
                .splice(start..drawn.len() - end, keys.len() - start - end);
            *drawn = keys;
        }
        if self.follow.take() {
            self.rows.scroll_to_end();
        }
        let revealed = self
            .reveal
            .get()
            .and_then(|id| drawn.iter().position(|key| *key == id));
        if let Some(index) = revealed {
            self.reveal.set(None);
            self.rows.scroll_to_reveal_item(index);
        }
        self.rows.clone()
    }
}

const PICTURE_SIZES: [&str; 4] = ["x", "m", "y", "s"];

impl Message {
    pub(crate) fn parse(message: &tl::enums::Message, me: Option<i64>, chat: Peer) -> Self {
        let mine = me.map(Peer::User);
        let topic = crate::topics::topic_of(message);
        match message {
            tl::enums::Message::Message(message) => {
                let sender = message
                    .from_id
                    .as_ref()
                    .map(Peer::from_tl)
                    .unwrap_or_else(|| match message.out {
                        true => mine.unwrap_or(chat),
                        false => chat,
                    });
                let shown_edit = message.edit_date.is_some() && !message.edit_hide;
                Self {
                    id: message.id,
                    sender,
                    author: message.post_author.clone(),
                    date: message.date,
                    text: message.message.clone(),
                    out: message.out,
                    edited: shown_edit,
                    reply_to: message.reply_to.as_ref().and_then(reply),
                    reactions: message
                        .reactions
                        .as_ref()
                        .map(reactions)
                        .unwrap_or_default(),
                    media: message
                        .media
                        .as_ref()
                        .and_then(|media| self::media(media, message.media_unread)),
                    service: None,
                    topic,
                    thread: message.reply_to.as_ref().and_then(thread),
                    comments: message.replies.as_ref().and_then(comments),
                    forward: message.fwd_from.as_ref().map(forward),
                }
            }
            tl::enums::Message::Service(message) => Self {
                id: message.id,
                sender: message.from_id.as_ref().map_or(chat, Peer::from_tl),
                author: None,
                date: message.date,
                text: String::new(),
                out: message.out,
                edited: false,
                reply_to: None,
                reactions: message
                    .reactions
                    .as_ref()
                    .map(reactions)
                    .unwrap_or_default(),
                media: None,
                service: Some(service(&message.action)),
                topic,
                thread: message.reply_to.as_ref().and_then(thread),
                comments: None,
                forward: None,
            },
            tl::enums::Message::Empty(message) => Self {
                id: message.id,
                sender: chat,
                author: None,
                date: 0,
                text: words::UNAVAILABLE.into(),
                out: false,
                edited: false,
                reply_to: None,
                reactions: Vec::new(),
                media: None,
                service: None,
                topic,
                thread: None,
                comments: None,
                forward: None,
            },
        }
    }

    pub(crate) fn gist(&self) -> (Option<&'static str>, String) {
        let caption = (!self.text.is_empty()).then(|| self.text.replace('\n', " "));
        match &self.media {
            Some(Media::Voice { .. }) => (Some("mic"), words::VOICE.into()),
            Some(Media::Photo(_)) => (Some("image"), caption.unwrap_or(words::PHOTO_WORD.into())),
            Some(Media::File { name, .. }) => (Some("file-text"), caption.unwrap_or(name.clone())),
            Some(Media::Sticker(sticker)) => (
                None,
                caption.unwrap_or(format!(
                    "{} {}",
                    sticker.alt,
                    words::capitalised(words::STICKER)
                )),
            ),
            Some(Media::Other(kind)) => (None, caption.unwrap_or(words::capitalised(kind))),
            Some(Media::Link { .. }) | None => (None, caption.unwrap_or_default()),
        }
    }

    pub(crate) fn plain(id: i32, sender: Peer, date: i32, text: String, out: bool) -> Self {
        Self {
            id,
            sender,
            author: None,
            date,
            text,
            out,
            edited: false,
            reply_to: None,
            reactions: Vec::new(),
            media: None,
            service: None,
            topic: None,
            thread: None,
            comments: None,
            forward: None,
        }
    }
}

pub(crate) fn reply(header: &tl::enums::MessageReplyHeader) -> Option<Reply> {
    let tl::enums::MessageReplyHeader::Header(header) = header else {
        return None;
    };
    let only_names_its_topic = header.forum_topic && header.reply_to_top_id.is_none();
    if only_names_its_topic {
        return None;
    }
    Some(Reply {
        id: header.reply_to_msg_id?,
        quote: header.quote_text.clone(),
    })
}

fn thread(header: &tl::enums::MessageReplyHeader) -> Option<i32> {
    let tl::enums::MessageReplyHeader::Header(header) = header else {
        return None;
    };
    header.reply_to_top_id.or(header.reply_to_msg_id)
}

fn forward(header: &tl::enums::MessageFwdHeader) -> Forward {
    let tl::enums::MessageFwdHeader::Header(header) = header;
    Forward {
        from: header.from_id.as_ref().map(Peer::from_tl),
        name: header.from_name.clone(),
    }
}

fn comments(replies: &tl::enums::MessageReplies) -> Option<Comments> {
    let tl::enums::MessageReplies::Replies(replies) = replies;
    replies.comments.then(|| Comments {
        count: replies.replies,
        repliers: replies
            .recent_repliers
            .iter()
            .flatten()
            .map(Peer::from_tl)
            .collect(),
    })
}

pub(crate) fn reactions(reactions: &tl::enums::MessageReactions) -> Vec<Reaction> {
    let tl::enums::MessageReactions::Reactions(reactions) = reactions;
    reactions
        .results
        .iter()
        .filter_map(|result| {
            let tl::enums::ReactionCount::Count(result) = result;
            let tl::enums::Reaction::Emoji(emoji) = &result.reaction else {
                return None;
            };
            Some(Reaction {
                emoji: emoji.emoticon.clone(),
                count: result.count,
                mine: result.chosen_order.is_some(),
            })
        })
        .collect()
}

pub(crate) fn media(media: &tl::enums::MessageMedia, unplayed: bool) -> Option<Media> {
    use tl::enums::MessageMedia as Kind;
    Some(match media {
        Kind::Empty => return None,
        Kind::Photo(photo) => match &photo.photo {
            Some(tl::enums::Photo::Photo(photo)) => match picture(photo) {
                Some(picture) => Media::Photo(picture),
                None => Media::Other(words::PHOTO),
            },
            _ => Media::Other(words::PHOTO),
        },
        Kind::Document(media) => {
            let Some(tl::enums::Document::Document(document)) = &media.document else {
                return Some(Media::Other(words::FILE));
            };
            let voice = document
                .attributes
                .iter()
                .find_map(|attribute| match attribute {
                    tl::enums::DocumentAttribute::Audio(audio) if audio.voice => {
                        Some(Media::Voice {
                            seconds: audio.duration,
                            wave: audio.waveform.clone().unwrap_or_default(),
                            unplayed,
                        })
                    }
                    _ => None,
                });
            if let Some(voice) = voice {
                return Some(voice);
            }
            if let Some(sticker) = crate::stickers::sticker(document) {
                return Some(Media::Sticker(sticker));
            }
            let moving_picture = media.video || media.round;
            if moving_picture {
                return Some(Media::Other(words::VIDEO));
            }
            document
                .attributes
                .iter()
                .find_map(|attribute| match attribute {
                    tl::enums::DocumentAttribute::Filename(file) => Some(Media::File {
                        name: file.file_name.clone(),
                        size: document.size,
                    }),
                    _ => None,
                })
                .unwrap_or(Media::Other(words::FILE))
        }
        Kind::WebPage(page) => match &page.webpage {
            tl::enums::WebPage::Page(page) => Media::Link {
                site: page
                    .site_name
                    .clone()
                    .unwrap_or_else(|| page.display_url.clone()),
                title: page.title.clone().unwrap_or_default(),
                description: page.description.clone().unwrap_or_default(),
            },
            _ => return None,
        },
        Kind::Geo(_) | Kind::GeoLive(_) | Kind::Venue(_) => Media::Other(words::LOCATION),
        Kind::Contact(_) => Media::Other(words::CONTACT),
        Kind::Poll(_) => Media::Other(words::POLL),
        Kind::Story(_) => Media::Other(words::STORY),
        Kind::Dice(_) => Media::Other(words::DICE),
        _ => Media::Other(words::MEDIA),
    })
}

fn picture(photo: &tl::types::Photo) -> Option<Picture> {
    let sizes: Vec<(&str, i32, i32)> = photo
        .sizes
        .iter()
        .filter_map(|size| match size {
            tl::enums::PhotoSize::Size(size) => Some((size.r#type.as_str(), size.w, size.h)),
            tl::enums::PhotoSize::Progressive(size) => Some((size.r#type.as_str(), size.w, size.h)),
            _ => None,
        })
        .collect();
    let (size, width, height) = PICTURE_SIZES
        .iter()
        .find_map(|wanted| sizes.iter().find(|(kind, _, _)| kind == wanted))
        .copied()?;
    Some(Picture {
        id: photo.id,
        access_hash: photo.access_hash,
        file_reference: photo.file_reference.clone(),
        size: size.to_owned(),
        width,
        height,
    })
}

fn service(action: &tl::enums::MessageAction) -> Service {
    use tl::enums::MessageAction as Action;
    if let Some(topic) = crate::topics::service(action) {
        return topic;
    }
    match action {
        Action::ChatAddUser(added) => {
            Service::Added(added.users.iter().map(|id| Peer::User(*id)).collect())
        }
        Action::ChatDeleteUser(removed) => Service::Removed(Peer::User(removed.user_id)),
        Action::ChatJoinedByLink(_) | Action::ChatJoinedByRequest => Service::Joined,
        Action::ChatCreate(created) => Service::Created(created.title.clone()),
        Action::ChannelCreate(created) => Service::Created(created.title.clone()),
        Action::ChatEditTitle(renamed) => Service::Renamed(renamed.title.clone()),
        Action::PinMessage => Service::Pinned,
        _ => Service::Other,
    }
}

impl Telegram {
    pub(crate) fn close_chat(&mut self, cx: &mut Context<Self>) {
        let post = self.history.take().and_then(|history| history.comments);
        if let Some(post) = post {
            self.open_chat(post.channel, cx);
            self.jump_to(post.id, cx);
        }
        cx.notify();
    }

    pub(crate) fn back_to_latest(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.messages.clear();
            history.newer = false;
            history.more = false;
            history.before = None;
            history.loaded = false;
        }
        self.read_history(false, cx);
    }

    pub(crate) fn open_comments(&mut self, post: i32, cx: &mut Context<Self>) {
        let Some(channel) = self.history.as_ref().map(|history| history.peer) else {
            return;
        };
        let input = match self.input_peer(channel) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let body = tl::functions::messages::GetDiscussionMessage {
            peer: input,
            msg_id: post,
        }
        .to_bytes();
        self.call(Rpc::Discussion(Post { channel, id: post }), body, cx);
    }

    pub(crate) fn discussion_reply(
        &mut self,
        post: Post,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::messages::DiscussionMessage::Message(thread) = decode(body)?;
        self.cache_peers(thread.users, thread.chats, cx);
        let still_on_the_post = self
            .history
            .as_ref()
            .is_some_and(|history| history.peer == post.channel && history.comments.is_none());
        let root = thread.messages.iter().min_by_key(|message| message.id());
        let group = root.and_then(|root| message_peer(root, self.live.session.user));
        let (Some(root), Some(group), true) =
            (root.map(tl::enums::Message::id), group, still_on_the_post)
        else {
            return Ok(());
        };
        let unread_after = thread.read_inbox_max_id.filter(|_| thread.unread_count > 0);
        let mut history = History::new(group, Some(root), unread_after);
        history.comments = Some(post);
        self.history = Some(history);
        self.failed = None;
        self.compose.reset("");
        for message in thread.messages {
            self.cache_message(message, cx);
        }
        self.read_history(false, cx);
        cx.notify();
        Ok(())
    }

    pub(crate) fn enlarge(&mut self, picture: Picture, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.enlarged = Some(picture);
        }
        cx.notify();
    }

    pub(crate) fn shrink(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            history.enlarged = None;
        }
        cx.notify();
    }

    pub(crate) fn shown_photo(&self) -> Option<&Picture> {
        self.history.as_ref()?.enlarged.as_ref()
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = self
            .history
            .as_mut()
            .filter(|history| history.enlarged.is_some())
        {
            history.enlarged = None;
        } else if let Some(history) = self.history.as_mut().filter(|history| history.picking) {
            history.picking = false;
        } else if self.account_menu.is_some() {
            self.account_menu = None;
        } else if self.forum.editing.is_some() {
            self.forum.editing = None;
        } else if self.forum.menu.is_some() {
            self.forum.menu = None;
        } else if self.history.is_some() {
            return self.close_chat(cx);
        } else {
            self.forum.open = None;
        }
        cx.notify();
    }

    pub(crate) fn open_chat(&mut self, peer: Peer, cx: &mut Context<Self>) {
        if self.is_forum(peer) {
            return self.open_forum(peer, cx);
        }
        self.forum.open = None;
        let unread_after = self
            .chats
            .dialogs
            .iter()
            .find(|dialog| dialog.peer == peer)
            .filter(|dialog| dialog.state.unread > 0)
            .map(|dialog| dialog.state.read_inbox);
        self.history = Some(History::new(peer, None, unread_after));
        self.failed = None;
        self.compose.reset("");
        self.read_history(false, cx);
        self.read_details(peer, cx);
        cx.notify();
    }

    pub(crate) fn read_history(&mut self, older: bool, cx: &mut Context<Self>) {
        let Some(history) = &self.history else {
            return;
        };
        let older_history_is_exhausted = older && !history.more;
        if older_history_is_exhausted {
            return;
        }
        let page = match older {
            true => Page::Older(history.before.unwrap_or(0)),
            false => Page::Latest,
        };
        self.read_page(page, cx);
    }

    pub(crate) fn read_newer(&mut self, cx: &mut Context<Self>) {
        let newest = self
            .history
            .as_ref()
            .filter(|history| history.newer)
            .and_then(|history| history.messages.keys().next_back().copied());
        if let Some(newest) = newest {
            self.read_page(Page::Newer(newest), cx);
        }
    }

    pub(crate) fn jump_to(&mut self, id: i32, cx: &mut Context<Self>) {
        let Some(history) = &self.history else {
            return;
        };
        match history.messages.contains_key(&id) {
            true => {
                history.reveal(id);
                cx.notify();
            }
            false => self.read_page(Page::Around(id), cx),
        }
    }

    fn read_page(&mut self, page: Page, cx: &mut Context<Self>) {
        let Some(history) = &self.history else {
            return;
        };
        let pending = !matches!(page, Page::Around(_))
            && self.live.calls.values().any(|call| {
                matches!(call.kind, Rpc::History(peer, topic, _) if peer == history.peer && topic == history.topic)
            });
        if !self.live.ready || pending {
            return;
        }
        let (peer, topic) = (history.peer, history.topic);
        let (offset_id, add_offset) = match page {
            Page::Latest => (0, 0),
            Page::Older(before) => (before, 0),
            Page::Around(id) => (id, -(LOCAL_FIRST_PAGE_SIZE / 2)),
            Page::Newer(newest) => (newest, -LOCAL_FIRST_PAGE_SIZE),
        };
        let input = match self.input_peer(peer) {
            Ok(input) => input,
            Err(why) => {
                self.failed = Some(why);
                cx.notify();
                return;
            }
        };
        let body = match topic {
            Some(topic) => tl::functions::messages::GetReplies {
                peer: input,
                msg_id: topic,
                offset_id,
                offset_date: 0,
                add_offset,
                limit: LOCAL_FIRST_PAGE_SIZE,
                max_id: 0,
                min_id: 0,
                hash: 0,
            }
            .to_bytes(),
            None => tl::functions::messages::GetHistory {
                peer: input,
                offset_id,
                offset_date: 0,
                add_offset,
                limit: LOCAL_FIRST_PAGE_SIZE,
                max_id: 0,
                min_id: 0,
                hash: 0,
            }
            .to_bytes(),
        };
        self.call(Rpc::History(peer, topic, page), body, cx);
    }

    pub(crate) fn history_reply(
        &mut self,
        peer: Peer,
        topic: Option<i32>,
        page: Page,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (messages, chats, users, total) = match decode::<tl::enums::messages::Messages>(body)? {
            tl::enums::messages::Messages::Messages(page) => {
                (page.messages, page.chats, page.users, None)
            }
            tl::enums::messages::Messages::Slice(page) => {
                (page.messages, page.chats, page.users, Some(page.count))
            }
            tl::enums::messages::Messages::ChannelMessages(page) => {
                if let Peer::Channel(id) = peer {
                    self.channel_position(id, page.pts, cx);
                }
                (page.messages, page.chats, page.users, Some(page.count))
            }
            tl::enums::messages::Messages::NotModified(_) => return Ok(()),
        };
        self.cache_peers(users, chats, cx);
        let Some(history) = self
            .history
            .as_mut()
            .filter(|history| history.peer == peer && history.topic == topic)
        else {
            return Ok(());
        };
        let stale = match page {
            Page::Latest => history.newer,
            Page::Older(before) => history.before.unwrap_or(0) != before,
            Page::Around(_) => false,
            Page::Newer(newest) => {
                !history.newer || history.messages.keys().next_back() != Some(&newest)
            }
        };
        if stale {
            if !history.loaded {
                self.read_history(false, cx);
            }
            return Ok(());
        }
        let count = messages.len();
        let ids: Vec<i32> = messages.iter().map(tl::enums::Message::id).collect();
        let before = ids.iter().min().copied();
        let newest = ids.iter().max().copied();
        let half = (LOCAL_FIRST_PAGE_SIZE / 2) as usize;
        let beyond = |mark: i32| ids.iter().filter(|id| **id > mark).count();
        let short_of = |mark: i32| ids.iter().filter(|id| **id < mark).count();
        let newer = match page {
            Page::Around(target) => {
                let joins = history.loaded
                    && !history.newer
                    && newest
                        .zip(history.before)
                        .is_some_and(|(newest, oldest)| newest >= oldest);
                if !joins {
                    history.messages.clear();
                }
                !joins && beyond(target) + 1 >= half
            }
            Page::Newer(newest) => beyond(newest) + 1 >= LOCAL_FIRST_PAGE_SIZE as usize,
            Page::Latest | Page::Older(_) => history.newer,
        };
        history.newer = false;
        for message in messages {
            self.cache_message(message, cx);
        }
        let history = self.history.as_mut().unwrap();
        history.newer = newer;
        let more = before.is_some()
            && (count == LOCAL_FIRST_PAGE_SIZE as usize
                || total.is_some_and(|total| total > history.messages.len() as i32));
        history.more = match page {
            Page::Latest => more || history.more,
            Page::Older(_) => more && before != history.before,
            Page::Around(target) => short_of(target) + 1 >= half,
            Page::Newer(_) => history.more,
        };
        history.before = history.messages.keys().next().copied();
        let first_page = !history.loaded;
        match page {
            Page::Around(target) => history.reveal(target),
            _ if first_page => history.to_end(),
            _ => {}
        }
        history.loaded = true;
        let reads_the_end = first_page && !history.newer;
        if let (true, Some(newest)) = (reads_the_end, newest) {
            self.mark_read(peer, newest, cx);
        }
        cx.notify();
        Ok(())
    }

    pub(crate) fn cache_message(&mut self, message: tl::enums::Message, cx: &mut Context<Self>) {
        let Some(history) = &mut self.history else {
            return;
        };
        if message_peer(&message, self.live.session.user) != Some(history.peer) {
            return;
        }
        let row = Message::parse(&message, self.live.session.user, history.peer);
        if !history.takes(&row) {
            return;
        }
        let wanted = row.media.clone();
        history.messages.insert(row.id, row);
        match wanted {
            Some(Media::Photo(picture)) => self.want_picture(picture, cx),
            Some(Media::Sticker(sticker)) => {
                if let Some(size) = sticker.whole() {
                    let size = size.to_owned();
                    self.want_sticker(&sticker, &size, cx);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn mark_read(&mut self, peer: Peer, newest: i32, cx: &mut Context<Self>) {
        let open_topic = self
            .history
            .as_ref()
            .filter(|history| history.peer == peer)
            .and_then(|history| history.topic);
        if let Some(topic) = open_topic {
            return self.read_topic(peer, topic, newest, cx);
        }
        let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == peer)
        else {
            return;
        };
        let nothing_unread = dialog.state.unread == 0;
        if nothing_unread {
            return;
        }
        let ack = ReadAck {
            peer,
            read_inbox_sent: dialog.state.read_inbox.max(newest),
            read_inbox_before: dialog.state.read_inbox,
            unread_cleared: dialog.state.unread,
            mentions_cleared: dialog.state.mentions,
        };
        let body = match self.input_peer(peer) {
            Ok(tl::enums::InputPeer::Channel(channel)) => tl::functions::channels::ReadHistory {
                channel: input_channel(&channel),
                max_id: newest,
            }
            .to_bytes(),
            Ok(input) => tl::functions::messages::ReadHistory {
                peer: input,
                max_id: newest,
            }
            .to_bytes(),
            Err(_) => return,
        };
        let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == peer)
        else {
            return;
        };
        dialog.state.unread = 0;
        dialog.state.mentions = 0;
        dialog.state.read_inbox = ack.read_inbox_sent;
        self.call(Rpc::Read(ack), body, cx);
    }

    pub(crate) fn read_refused(&mut self, refused: ReadAck) {
        let newer_pending_read = self
            .live
            .calls
            .values_mut()
            .filter_map(|call| match &mut call.kind {
                Rpc::Read(pending) => Some(pending),
                _ => None,
            })
            .filter(|pending| {
                pending.peer == refused.peer && pending.read_inbox_sent >= refused.read_inbox_sent
            })
            .min_by_key(|pending| pending.read_inbox_sent);
        if let Some(newer) = newer_pending_read {
            newer.unread_cleared += refused.unread_cleared;
            newer.mentions_cleared += refused.mentions_cleared;
            newer.read_inbox_before = newer.read_inbox_before.min(refused.read_inbox_before);
            return;
        }
        let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == refused.peer)
        else {
            return;
        };
        let read_mark_is_still_this_reads = dialog.state.read_inbox == refused.read_inbox_sent;
        if read_mark_is_still_this_reads {
            dialog.state.unread += refused.unread_cleared;
            dialog.state.mentions += refused.mentions_cleared;
            dialog.state.read_inbox = refused.read_inbox_before;
            self.failed = Some(words::READ_REFUSED.into());
        }
    }

    pub(crate) fn read_accepted(
        &mut self,
        accepted: ReadAck,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.settle_pending_reads(accepted.peer, accepted.read_inbox_sent);
        let channel_reads_answer_with_a_bool = matches!(accepted.peer, Peer::Channel(_));
        if channel_reads_answer_with_a_bool {
            return Ok(());
        }
        let tl::enums::messages::AffectedMessages::Messages(affected) = decode(body)?;
        self.advance_past_my_own_change(affected.pts, affected.pts_count, cx);
        Ok(())
    }

    pub(crate) fn telegram_reported_read_state(
        &mut self,
        peer: Peer,
        read_inbox: i32,
        unread: i32,
        mentions: Option<i32>,
    ) {
        self.settle_pending_reads(peer, read_inbox);
        let Some(dialog) = self
            .chats
            .dialogs
            .iter_mut()
            .find(|dialog| dialog.peer == peer)
        else {
            return;
        };
        let reported_state_counts_every_read_shown = read_inbox >= dialog.state.read_inbox;
        if reported_state_counts_every_read_shown {
            dialog.state.read_inbox = read_inbox;
            dialog.state.unread = unread;
            if let Some(mentions) = mentions {
                dialog.state.mentions = mentions;
            }
            return;
        }
        let shown_unread = dialog.state.unread;
        let shown_mentions = dialog.state.mentions;
        let mut pending_reads_telegram_had_not_taken: Vec<&mut ReadAck> = self
            .live
            .calls
            .values_mut()
            .filter_map(|call| match &mut call.kind {
                Rpc::Read(pending) => Some(pending),
                _ => None,
            })
            .filter(|pending| pending.peer == peer && pending.read_inbox_sent > read_inbox)
            .collect();
        pending_reads_telegram_had_not_taken.sort_by_key(|pending| pending.read_inbox_sent);
        let Some((lowest, higher)) = pending_reads_telegram_had_not_taken.split_first_mut() else {
            return;
        };
        let unread_cleared_higher: i32 = higher.iter().map(|pending| pending.unread_cleared).sum();
        lowest.unread_cleared = (unread - shown_unread - unread_cleared_higher).max(0);
        if let Some(mentions) = mentions {
            let mentions_cleared_higher: i32 =
                higher.iter().map(|pending| pending.mentions_cleared).sum();
            lowest.mentions_cleared = (mentions - shown_mentions - mentions_cleared_higher).max(0);
        }
    }

    fn settle_pending_reads(&mut self, peer: Peer, read_inbox_telegram_holds: i32) {
        for call in self.live.calls.values_mut() {
            let Rpc::Read(pending) = &mut call.kind else {
                continue;
            };
            if pending.peer != peer {
                continue;
            }
            let telegram_already_holds_this_read =
                pending.read_inbox_sent <= read_inbox_telegram_holds;
            if telegram_already_holds_this_read {
                pending.unread_cleared = 0;
                pending.mentions_cleared = 0;
            }
            pending.read_inbox_before = pending.read_inbox_before.max(read_inbox_telegram_holds);
        }
    }
}
