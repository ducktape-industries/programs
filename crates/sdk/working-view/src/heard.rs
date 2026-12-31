//! The replies agents are writing, heard beside the chain (`agents_trait::LiveReply`). `agents`
//! says where each is said (`Now`), in one question that stands for all the conversations a view
//! follows, and the view hears it there (`lane.follow`) for as long as it names that place. A
//! host that follows no lane hears none, and every reply is then seen as the chain comes to have it.
//! An encrypted one is heard by a view that shows the place it is written in and has its key opened there.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use agents_trait::{Address, Followed, LiveFeed, LiveReply, Now};
use futures::future::LocalBoxFuture;
use sealed_words::feed::{self, Begun, Key};
use view::host::is_away;
use view::methods::{FollowLane, HostMethods, LaneFollow, LaneHeard, Method, refusal};
use view::prelude::*;
use view::{AskAgain, Whence};

use crate::Doing;

mod encrypted;
use encrypted::Encrypted;

/// The key of an encrypted reply, as whoever has the key of its place opens it.
pub type Opening = LocalBoxFuture<'static, Result<Key, Error>>;

#[derive(Default)]
pub struct Heard {
    host: Hosts,
    conversations: BTreeSet<u64>,
    places: Option<Task<()>>,
    hearings: BTreeMap<u64, Hearing>,
}

#[derive(Default)]
enum Hosts {
    #[default]
    Unasked,
    Asked(#[allow(dead_code)] Task<()>),
    Follows,
    FollowsNone,
}

/// What is heard of one feed, which says the same bytes to whoever opens it, from the first: `heard`
/// of them are in the reply, and `came` came on the stream open now.
struct Hearing {
    feed: LiveFeed,
    reply: LiveReply,
    heard: usize,
    came: usize,
    says: Says,
    /// Whether the computer that says it can't be reached now.
    is_away: bool,
    /// None once the place is named no more. The reply stays, for the chain to settle.
    stream: Option<Task<()>>,
}

/// How a feed says its words, which its first bytes tell.
enum Says {
    Unknown(Vec<u8>),
    Openly,
    Encrypted(Encrypted),
}

/// What hears replies, a view or an entity it draws, and where it keeps them.
pub trait Hears: Sized + 'static {
    fn replies_heard(&mut self) -> &mut Heard;
    /// The reply of `conversation` began anew or went on.
    fn went_on(&mut self, conversation: u64, cx: &mut Context<Self>);
    /// The place of a reply is named no more: it landed, or broke off.
    fn went_silent(&mut self, _: &mut Context<Self>) {}
    /// The computer that says a reply can't be reached now (`Heard::away`), or is again.
    fn reach_moved(&mut self, _: &mut Context<Self>) {}
    /// The place an encrypted reply is written in, and its key. None for a view that does not show that
    /// place, which hears that the agent is at work and none of its words.
    fn opens(&mut self, _: &Begun, _: &mut Context<Self>) -> Option<(Address, Opening)> {
        None
    }
}

impl Hearing {
    fn of(feed: LiveFeed) -> Hearing {
        Hearing {
            reply: LiveReply::of(&feed),
            feed,
            heard: 0,
            came: 0,
            says: Says::Unknown(Vec::new()),
            is_away: false,
            stream: None,
        }
    }

    /// The stream begins from the first byte again. What an encrypted one said until now may have been
    /// said by a computer that was told the words before, so it is read anew, and what was heard stands
    /// until it is.
    fn begins_again(&mut self) {
        self.came = 0;
        if let Says::Encrypted(_) = self.says {
            self.says = Says::Unknown(Vec::new());
            self.heard = 0;
        }
    }

    fn take(&mut self, bytes: &[u8]) -> bool {
        let again = (self.heard - self.came).min(bytes.len());
        let new = &bytes[again..];
        self.came += bytes.len();
        self.heard += new.len();
        if let Says::Unknown(begun) = &mut self.says {
            begun.extend_from_slice(new);
            let begun = std::mem::take(begun);
            return match feed::is_encrypted(&begun) {
                None => {
                    self.says = Says::Unknown(begun);
                    false
                }
                Some(true) => {
                    self.says = Says::Encrypted(Encrypted::default());
                    self.reads(&begun)
                }
                Some(false) => {
                    self.says = Says::Openly;
                    self.reads(&begun)
                }
            };
        }
        self.reads(new)
    }

    /// Whether its words went on by the bytes.
    fn reads(&mut self, new: &[u8]) -> bool {
        match &mut self.says {
            Says::Unknown(_) => false,
            Says::Openly => {
                self.reply.hear(new);
                !new.is_empty()
            }
            Says::Encrypted(encrypted) => {
                let words = encrypted.take(new);
                words.iter().for_each(|words| self.reply.hear(words));
                !words.is_empty()
            }
        }
    }

    fn opened(&mut self, key: &Key, call: String, at: Address) {
        let Says::Encrypted(encrypted) = &mut self.says else {
            return;
        };
        self.reply = LiveReply::answering(&self.feed, call, at);
        for words in encrypted.opened(key) {
            self.reply.hear(&words);
        }
    }

    fn unasked(&self) -> Option<Begun> {
        match &self.says {
            Says::Encrypted(encrypted) => encrypted.unasked().cloned(),
            Says::Unknown(_) | Says::Openly => None,
        }
    }

    fn doing(&self) -> Doing {
        match self.reply.posts().any(|post| !post.is_over) {
            true => Doing::Writing,
            false => Doing::Thinking,
        }
    }
}

impl Heard {
    pub fn reply(&self, conversation: u64) -> Option<&LiveReply> {
        let hearing = self.hearings.get(&conversation)?;
        Some(&hearing.reply)
    }

    /// Where the `reply` of `conversation` is heard, or was.
    pub fn feed(&self, conversation: u64) -> Option<&LiveFeed> {
        let hearing = self.hearings.get(&conversation)?;
        Some(&hearing.feed)
    }

    /// The conversations whose reply is to be said by a computer that can't be reached now, and where.
    pub fn away(&self) -> impl Iterator<Item = (u64, &LiveFeed)> {
        let named = self.hearings.iter().filter(|(_, one)| one.stream.is_some());
        let away = named.filter(|(_, one)| one.is_away);
        away.map(|(conversation, one)| (*conversation, &one.feed))
    }

    /// The conversations whose reply is being said, some of it heard, and what their agents do by it.
    pub fn being_said(&self) -> BTreeMap<u64, Doing> {
        let hearings = self.hearings.iter();
        let said = hearings.filter(|(_, hearing)| hearing.stream.is_some() && hearing.heard > 0);
        said.map(|(conversation, hearing)| (*conversation, hearing.doing()))
            .collect()
    }
}

/// Hears the replies of `conversations`, and lets go of every other.
pub fn hear<V: Hears>(view: &mut V, conversations: BTreeSet<u64>, cx: &mut Context<V>) {
    let heard = view.replies_heard();
    if heard.conversations == conversations {
        return;
    }
    heard
        .hearings
        .retain(|conversation, _| conversations.contains(conversation));
    heard.conversations = conversations;
    match heard.host {
        Hosts::Unasked => ask_host(view, cx),
        Hosts::Follows => ask_places(view, cx),
        Hosts::Asked(_) | Hosts::FollowsNone => {}
    }
}

fn ask_host<V: Hears>(view: &mut V, cx: &mut Context<V>) {
    let asked = cx.host().ask::<HostMethods>(());
    let asked = cx.land(asked, |view: &mut V, host, cx| {
        let follows = host.is_ok_and(|host| host.has(FollowLane::KIND));
        view.replies_heard().host = match follows {
            true => Hosts::Follows,
            false => Hosts::FollowsNone,
        };
        if follows {
            ask_places(view, cx);
        }
    });
    view.replies_heard().host = Hosts::Asked(asked);
}

/// A place the view only remembers is of a reply long over, so a node's word alone is heard at.
fn ask_places<V: Hears>(view: &mut V, cx: &mut Context<V>) {
    let conversations: Vec<u64> = view.replies_heard().conversations.iter().copied().collect();
    let places = (!conversations.is_empty()).then(|| {
        cx.keep_with_whence(
            move |_: &mut V, reading| {
                let host = reading.host();
                let of = conversations.iter().copied().map(Followed::heard).collect();
                async move { host.query(agents_trait::ask::Now { of }).await }
            },
            |view, now, whence, cx| match (now, whence) {
                (Ok(now), Whence::Node) => {
                    let now = now.iter().filter_map(Open::<Now>::read);
                    placed(view, now.filter_map(|now| now.feed).collect(), cx);
                }
                (Ok(_), Whence::Memory) => {}
                (Err(refused), _) => {
                    log_refused(&cx.host(), "where agents' replies are heard", &refused);
                }
            },
        )
    });
    view.replies_heard().places = places;
}

fn placed<V: Hears>(view: &mut V, feeds: Vec<LiveFeed>, cx: &mut Context<V>) {
    let mut is_one_silent = false;
    for (conversation, hearing) in &mut view.replies_heard().hearings {
        let is_named = feeds.iter().any(|feed| feed.conversation == *conversation);
        if !is_named {
            is_one_silent |= hearing.stream.take().is_some();
        }
    }
    if is_one_silent {
        view.went_silent(cx);
    }
    for feed in feeds {
        follow(view, feed, cx);
    }
}

fn follow<V: Hears>(view: &mut V, feed: LiveFeed, cx: &mut Context<V>) {
    let conversation = feed.conversation;
    let hearings = &mut view.replies_heard().hearings;
    let held = hearings.remove(&conversation);
    let is_known = held.as_ref().is_some_and(|held| held.feed == feed);
    let replaces = held.is_some() && !is_known;
    let mut hearing = match held.filter(|_| is_known) {
        Some(held) => held,
        None => Hearing::of(feed),
    };
    if hearing.stream.is_none() {
        hearing.stream = Some(opens(&hearing.feed, cx));
    }
    hearings.insert(conversation, hearing);
    if replaces {
        view.went_on(conversation, cx);
    }
}

fn opens<V: Hears>(feed: &LiveFeed, cx: &mut Context<V>) -> Task<()> {
    let conversation = feed.conversation;
    let asked = LaneFollow {
        lane: feed.lane.clone(),
        node: feed.node.clone(),
        ask: feed.ask.clone(),
    };
    cx.follow::<FollowLane>(asked, move |view, item, cx| {
        take(view, conversation, item, cx);
    })
}

/// Opens a feed again at the next block.
fn opens_later<V: Hears>(conversation: u64, cx: &mut Context<V>) -> Task<()> {
    let mut again = AskAgain::new(cx.host());
    cx.spawn(async move |view, cx| {
        let is_due = again.due().await;
        let _ = view.update(cx, |view: &mut V, cx| {
            let hearings = &mut view.replies_heard().hearings;
            let hearing = hearings.get_mut(&conversation).filter(|_| is_due);
            if let Some(hearing) = hearing {
                hearing.stream = Some(opens(&hearing.feed, cx));
            }
        });
    })
}

fn take<V: Hears>(
    view: &mut V,
    conversation: u64,
    item: Result<LaneHeard, Error>,
    cx: &mut Context<V>,
) {
    let Some(hearing) = view.replies_heard().hearings.get_mut(&conversation) else {
        return;
    };
    match item {
        Ok(LaneHeard::Opened) => {
            hearing.begins_again();
            let was_away = std::mem::take(&mut hearing.is_away);
            if was_away {
                view.reach_moved(cx);
            }
        }
        Ok(LaneHeard::Bytes(bytes)) => {
            let went_on = hearing.take(&bytes);
            let unasked = hearing.unasked();
            if went_on {
                view.went_on(conversation, cx);
            }
            if let Some(begun) = unasked {
                ask_key(view, conversation, &begun, cx);
            }
        }
        Ok(LaneHeard::Finished) => {}
        Err(refused) => broke_off(view, conversation, &refused, cx),
    }
}

/// A computer that is away may be there at any later block, and a round that broke off with its stream may
/// be answered at the same place again, so the feed is opened anew for as long as its place is named.
fn broke_off<V: Hears>(view: &mut V, conversation: u64, refused: &Error, cx: &mut Context<V>) {
    let is_away = is_away(refused);
    let may_be_said = is_away | (refused.code == refusal::LANE_BROKEN);
    let hearings = &mut view.replies_heard().hearings;
    let Some(hearing) = hearings.get_mut(&conversation) else {
        return;
    };
    let was_away = std::mem::replace(&mut hearing.is_away, is_away);
    if may_be_said {
        hearing.stream = Some(opens_later(conversation, cx));
    }
    if is_away & was_away {
        return;
    }
    log_refused(&cx.host(), "a reply being written", refused);
    if is_away != was_away {
        view.reach_moved(cx);
    }
}

fn ask_key<V: Hears>(view: &mut V, conversation: u64, begun: &Begun, cx: &mut Context<V>) {
    let Some(call) = encrypted::call_of(begun) else {
        return;
    };
    let Some((at, key)) = view.opens(begun, cx) else {
        return;
    };
    let asked = cx.land(key, move |view: &mut V, key, cx| {
        let key = match key {
            Ok(key) => key,
            Err(refused) => {
                return log_refused(&cx.host(), "the key of a reply being written", &refused);
            }
        };
        let hearings = &mut view.replies_heard().hearings;
        if let Some(hearing) = hearings.get_mut(&conversation) {
            hearing.opened(&key, call, at);
            view.went_on(conversation, cx);
        }
    });
    let hearings = &mut view.replies_heard().hearings;
    let hearing = hearings.get_mut(&conversation);
    if let Some(Says::Encrypted(encrypted)) = hearing.map(|hearing| &mut hearing.says) {
        encrypted.asked = Some(asked);
    }
}

pub(crate) fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{what} refused: {refusal}"));
}
