//! The encrypted reply an agent is writing in the open conversation, heard beside the chain. Whoever runs the
//! agent names where it is said to the two of the conversation alone (`sealed_talk_trait::SealedTalk`), the
//! embedder opens its key (`frame::HEARD_KEY`), and the text it ends on becomes the next message there. What
//! an agent says in the clear `working_view::Heard` hears.
use std::collections::BTreeSet;

use agents_trait::{LiveFeed, LiveReply};
use conversations_contract::Address;
use conversations_contract::frame::{decode, encode};
use conversations_sealed::frame::{HEARD_KEY, HeardKey};
use model_wire::Block;
use sealed_words::feed::{self, Begun, Frames, Key};
use view::accounts::Holder;
use view::as_is;
use view::methods::{
    FollowLane, FrameAsk, FrameAsking, HostMethods, LaneFollow, LaneHeard, Method, refusal,
};
use view::prelude::*;
use view::{AskAgain, Whence};
use working_view::Doing;

use crate::Conversation;
use crate::forming::Post;
use crate::room::room_of;

/// What is heard of the reply under way to the reader of the open conversation, which goes with it.
#[derive(Default)]
pub(crate) struct SealedReply {
    agent: Option<u64>,
    /// Where the agent stands there, read for as long as the conversation is open.
    stands: Option<Task<()>>,
    hearing: Option<Hearing>,
}

/// What is heard of one feed, which says the same bytes to whoever opens it, from the first: `heard` of them
/// were taken in, and `came` came on the stream open now. What comes before its key does waits.
struct Hearing {
    feed: LiveFeed,
    at: Address,
    frames: Frames,
    begun: Option<Begun>,
    waiting: Vec<Vec<u8>>,
    key: Option<Task<()>>,
    words: Option<Words>,
    heard: usize,
    came: usize,
    /// Whether the computer that says it can't be reached now.
    is_away: bool,
    /// None once the feed is named no more. The reply stays, for the chain to settle.
    stream: Option<Task<()>>,
}

/// What was opened of a feed, and the message its text becomes.
struct Words {
    hears: feed::Hearing,
    reply: LiveReply,
    message: String,
    text: String,
}

/// The text a reply ends on, as far as it is said: what it wrote last, whichever tool its provider ran before
/// that.
fn ends_on(said: &[Block]) -> String {
    let mut ends = String::new();
    let mut is_parted = false;
    for block in said {
        match block {
            Block::Text { text, .. } => {
                let is_next = is_parted & !text.trim().is_empty();
                if is_next {
                    ends.clear();
                    is_parted = false;
                }
                if !is_parted {
                    ends.push_str(text);
                }
            }
            Block::ServerToolUse { .. } | Block::ServerToolResult { .. } => is_parted = true,
            _ => {}
        }
    }
    ends
}

impl Words {
    /// None where the feed's key goes by no call: `begun` names it by the agent, the conversation and the
    /// call that posts the text.
    fn of(feed: &LiveFeed, begun: &Begun, key: Key) -> Option<Words> {
        let call = begun.item.split('/').nth(2)?;
        Some(Words {
            hears: feed::Hearing::by(key),
            reply: LiveReply::of(feed),
            message: format!("{}{call}", feed.posts_as),
            text: String::new(),
        })
    }

    fn reads(&mut self, frames: Vec<Vec<u8>>) -> bool {
        let mut went_on = false;
        for frame in frames {
            if let Some(words) = self.hears.read(&frame) {
                self.reply.hear(&words);
                went_on = true;
            }
        }
        self.text = ends_on(self.reply.said());
        went_on
    }

    fn writes(&self) -> bool {
        let is_forming = self.reply.forming().is_some();
        let writes_text =
            is_forming && matches!(self.reply.said().last(), Some(Block::Text { .. }));
        writes_text || self.reply.posts().any(|post| !post.is_over)
    }
}

impl Hearing {
    fn of(feed: LiveFeed, at: Address) -> Hearing {
        Hearing {
            feed,
            at,
            frames: Frames::default(),
            begun: None,
            waiting: Vec::new(),
            key: None,
            words: None,
            heard: 0,
            came: 0,
            is_away: false,
            stream: None,
        }
    }

    /// Takes in more of the feed, cut anywhere, and says whether its words went on.
    fn take(&mut self, bytes: &[u8]) -> bool {
        let again = (self.heard - self.came).min(bytes.len());
        let new = &bytes[again..];
        self.came += bytes.len();
        self.heard += new.len();
        for frame in self.frames.read(new) {
            match self.begun {
                Some(_) => self.waiting.push(frame),
                None => self.begun = Begun::read(&frame),
            }
        }
        self.reads()
    }

    fn reads(&mut self) -> bool {
        match &mut self.words {
            Some(words) => words.reads(std::mem::take(&mut self.waiting)),
            None => false,
        }
    }

    /// Whether its words went on by its key.
    fn opened(&mut self, key: Key) -> bool {
        let begun = self.begun.as_ref();
        self.words = begun.and_then(|begun| Words::of(&self.feed, begun, key));
        self.reads()
    }

    /// The posts written in it so far, the text it ends on last.
    fn posts(&self) -> Vec<Post<'_>> {
        let Some(words) = &self.words else {
            return Vec::new();
        };
        let ends = (!words.text.is_empty()).then(|| Post {
            message: words.message.clone(),
            at: self.at.clone(),
            text: &words.text,
            may_give_way: true,
        });
        words.reply.posts().map(Post::from).chain(ends).collect()
    }
}

impl SealedReply {
    /// The reply of `conversation`, where it is heard or was: its feed and the posts written in it so far.
    pub(crate) fn of(&self, conversation: u64) -> Option<(&LiveFeed, Vec<Post<'_>>)> {
        let hearing = self.hearing.as_ref();
        let hearing = hearing.filter(|hearing| hearing.feed.conversation == conversation)?;
        Some((&hearing.feed, hearing.posts()))
    }

    pub(crate) fn feed(&self, conversation: u64) -> Option<&LiveFeed> {
        let feed = self.hearing.as_ref().map(|hearing| &hearing.feed);
        feed.filter(|feed| feed.conversation == conversation)
    }

    /// The conversation whose reply is being said, some of it heard.
    pub(crate) fn being_said(&self) -> Option<u64> {
        let hearing = self.hearing.as_ref();
        let said = hearing.filter(|hearing| hearing.stream.is_some() && hearing.heard > 0);
        said.map(|hearing| hearing.feed.conversation)
    }

    /// Lets go of a reply that is named no more, once its conversation is none of those `at_work`.
    pub(crate) fn rests(&mut self, at_work: &BTreeSet<u64>) {
        self.hearing.take_if(|hearing| {
            hearing.stream.is_none() && !at_work.contains(&hearing.feed.conversation)
        });
    }
}

impl Conversation {
    /// What the agent does by what is heard of its encrypted reply. Only an app of the person's brings a
    /// computer their encrypted words, so while this one can't reach it, nobody answers them.
    pub(crate) fn sealed_reply_doing(&self) -> Option<(u64, Doing)> {
        let hearing = self.room.as_ref()?.reply.hearing.as_ref();
        let hearing = hearing.filter(|hearing| hearing.stream.is_some())?;
        let doing = match (hearing.is_away, hearing.heard, &hearing.words) {
            (true, _, _) => Doing::Reaching {
                computer: self.computer_named(&hearing.feed.node),
            },
            (false, 0, _) => return None,
            (false, _, Some(words)) if words.writes() => Doing::Writing,
            (false, _, _) => Doing::Thinking,
        };
        Some((hearing.feed.conversation, doing))
    }

    fn computer_named(&self, node: &[u8]) -> Option<String> {
        let names = self.accounts.names();
        let named = match names.holder(node) {
            Holder::Account(account) => {
                names.name(&conversations_contract::Principal::Account(account))
            }
            Holder::Coming | Holder::Nobody => None,
        };
        named.map(str::to_owned)
    }

    /// Hears the agent that what is written here is encrypted for, for as long as the place is open and the
    /// host follows lanes.
    pub(crate) fn follow_sealed_reply(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &self.room else { return };
        let agent = self.sealed_to(&room.id);
        if room.reply.agent == agent {
            return;
        }
        let stands = agent.map(|agent| {
            let hosted = cx.host().ask::<HostMethods>(());
            cx.land(hosted, move |chat: &mut Self, hosted, cx| {
                let follows = hosted.is_ok_and(|hosted| hosted.has(FollowLane::KIND));
                if follows {
                    chat.follow_where_it_is_said(agent, cx);
                }
            })
        });
        room_of(self).reply = SealedReply {
            agent,
            stands,
            hearing: None,
        };
    }

    /// A place the view only remembers is of a reply long over, so a node's word alone is heard at.
    fn follow_where_it_is_said(&mut self, agent: u64, cx: &mut Context<Self>) {
        let resource = crate::place::resource(&room_of(self).id);
        let stands = cx.keep_with_whence(
            move |_: &mut Self, reading| {
                let host = reading.host();
                let asked = sealed_talk_trait::ask::SealedTalk {
                    agent,
                    resource: Some(resource.clone()),
                };
                async move { host.query(asked).await }
            },
            |chat, talk, whence, cx| match (talk, whence) {
                (Ok(talk), Whence::Node) => {
                    let talk = talk.and_then(|talk| talk.read());
                    chat.reply_is_said_at(talk.and_then(|talk| talk.feed), cx);
                }
                (Ok(_), Whence::Memory) => {}
                (Err(refused), _) => {
                    cx.log_refused("where the agent's reply is heard", &refused);
                }
            },
        );
        room_of(self).reply.stands = Some(stands);
    }

    fn reply_is_said_at(&mut self, feed: Option<LiveFeed>, cx: &mut Context<Self>) {
        let room = room_of(self);
        let held = room.reply.hearing.take();
        let Some(feed) = feed else {
            room.reply.hearing = held.map(|held| Hearing {
                stream: None,
                ..held
            });
            return self.tell_heard(cx);
        };
        let conversation = feed.conversation;
        let known = held.filter(|held| held.feed == feed);
        let is_open = known.as_ref().is_some_and(|held| held.stream.is_some());
        let mut hearing =
            known.unwrap_or_else(|| Hearing::of(feed, crate::place::address(&room.id)));
        if !is_open {
            hearing.stream = Some(opens(&hearing.feed, cx));
        }
        room.reply.hearing = Some(hearing);
        if !is_open {
            self.reply_went_on(conversation, cx);
        }
    }

    fn reply_said(&mut self, item: Result<LaneHeard, Error>, cx: &mut Context<Self>) {
        let Some(hearing) = &mut room_of(self).reply.hearing else {
            return;
        };
        let conversation = hearing.feed.conversation;
        match item {
            Ok(LaneHeard::Opened) => {
                hearing.came = 0;
                let was_away = std::mem::take(&mut hearing.is_away);
                if was_away {
                    self.tell_heard(cx);
                }
            }
            Ok(LaneHeard::Bytes(bytes)) => {
                let went_on = hearing.take(&bytes);
                let unasked = hearing.begun.as_ref().filter(|_| hearing.key.is_none());
                if let Some(begun) = unasked {
                    hearing.key = Some(asks_key(hearing.at.clone(), begun, cx));
                }
                if went_on {
                    self.reply_went_on(conversation, cx);
                }
            }
            Ok(LaneHeard::Finished) => {}
            Err(refused) => self.reply_broke_off(&refused, cx),
        }
    }

    /// A computer that is away may be there at any later block, and a round that broke off with its stream may
    /// be answered at the same place again, so the feed is opened anew for as long as its place is named.
    fn reply_broke_off(&mut self, refused: &Error, cx: &mut Context<Self>) {
        let is_away = refused.code == abi::reason::WRONG_STATE;
        let may_be_said = is_away | (refused.code == refusal::LANE_BROKEN);
        let Some(hearing) = &mut room_of(self).reply.hearing else {
            return;
        };
        let was_away = std::mem::replace(&mut hearing.is_away, is_away);
        if may_be_said {
            hearing.stream = Some(opens_later(cx));
        }
        if is_away & was_away {
            return;
        }
        cx.log_refused("an encrypted reply being written", refused);
        if is_away != was_away {
            self.tell_heard(cx);
        }
    }

    fn reply_opened(&mut self, key: Result<Key, Error>, cx: &mut Context<Self>) {
        let hearing = room_of(self).reply.hearing.as_mut();
        match (key, hearing) {
            (Ok(key), Some(hearing)) => {
                let conversation = hearing.feed.conversation;
                let went_on = hearing.opened(key);
                if went_on {
                    self.reply_went_on(conversation, cx);
                }
            }
            (Err(refused), _) => cx.log_refused("the key of a reply being written", &refused),
            (Ok(_), None) => {}
        }
    }
}

fn opens(feed: &LiveFeed, cx: &mut Context<Conversation>) -> Task<()> {
    let asked = LaneFollow {
        lane: feed.lane.clone(),
        node: feed.node.clone(),
        ask: feed.ask.clone(),
    };
    cx.follow::<FollowLane>(asked, Conversation::reply_said)
}

/// Opens the feed again at the next block.
fn opens_later(cx: &mut Context<Conversation>) -> Task<()> {
    let mut again = AskAgain::new(cx.host());
    cx.spawn(async move |chat, cx| {
        let is_due = again.due().await;
        let _ = chat.update(cx, |chat, cx| {
            let hearing = room_of(chat).reply.hearing.as_mut().filter(|_| is_due);
            if let Some(hearing) = hearing {
                hearing.stream = Some(opens(&hearing.feed, cx));
            }
        });
    })
}

fn asks_key(at: Address, begun: &Begun, cx: &mut Context<Conversation>) -> Task<()> {
    let ask = HeardKey {
        at,
        begun: encode(begun),
    };
    let asked = cx.host().ask::<FrameAsk>(FrameAsking {
        kind: HEARD_KEY.to_owned(),
        body: encode(&ask),
    });
    cx.land(asked, |chat: &mut Conversation, answered, cx| {
        let unread = || view::host::malformed(as_is!("the embedder opens no key of it").to_owned());
        let key = answered.and_then(|body| {
            let key = decode::<Option<Key>>(&body);
            key.flatten().ok_or_else(unread)
        });
        chat.reply_opened(key, cx);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Block {
        Block::Text {
            text: text.to_owned(),
            citations: Vec::new(),
        }
    }

    #[test]
    fn a_reply_ends_on_what_it_wrote_after_the_last_search() {
        let searched = Block::ServerToolUse {
            id: "s".into(),
            name: "web_search".into(),
            input: String::new(),
        };
        let said = [text("I look it up."), searched.clone()];
        assert_eq!(ends_on(&said), "I look it up.");
        let said = [&said[..], &[text("\n")]].concat();
        assert_eq!(
            ends_on(&said),
            "I look it up.",
            "a blank takes no words away"
        );
        let said = [&said[..], &[text("Friday, "), text("at nine.")]].concat();
        assert_eq!(ends_on(&said), "Friday, at nine.");
    }
}
