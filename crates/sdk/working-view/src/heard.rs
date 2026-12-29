//! The replies agents are writing, heard beside the chain (`harness_contract::LiveReply`). Harness
//! says where each is said (`LiveFeeds`), in one question that stands for all the conversations a view
//! follows, and the view hears it there (`lane.follow`) for as long as harness names that place. A
//! host that follows no lane hears none, and every reply is then seen as the chain comes to have it.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use harness_contract::{LiveFeed, LiveReply};
use view::Whence;
use view::methods::{FollowLane, HostMethods, LaneFollow, LaneHeard, Method};
use view::prelude::*;

use crate::Doing;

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
    /// None once harness names the place no more. The reply stays, for the chain to settle.
    stream: Option<Task<()>>,
}

/// What hears replies, a view or an entity it draws, and where it keeps them.
pub trait Hears: Sized + 'static {
    fn replies_heard(&mut self) -> &mut Heard;
    /// The reply of `conversation` began anew or went on.
    fn went_on(&mut self, conversation: u64, cx: &mut Context<Self>);
    /// Harness names the place of a reply no more: it landed, or broke off.
    fn went_silent(&mut self, _: &mut Context<Self>) {}
}

impl Hearing {
    fn of(feed: LiveFeed) -> Hearing {
        Hearing {
            reply: LiveReply::new(feed.conversation, feed.reply),
            feed,
            heard: 0,
            came: 0,
            stream: None,
        }
    }

    fn take(&mut self, bytes: &[u8]) -> bool {
        let again = (self.heard - self.came).min(bytes.len());
        let new = &bytes[again..];
        self.came += bytes.len();
        self.heard += new.len();
        self.reply.hear(new);
        !new.is_empty()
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

    /// The conversations whose reply is being said, some of it heard, and what their agents do by it.
    pub fn being_said(&self) -> BTreeMap<u64, Doing> {
        let hearings = self.hearings.iter();
        let said = hearings.filter(|(_, hearing)| hearing.stream.is_some() && hearing.heard > 0);
        said.map(|(conversation, hearing)| (*conversation, hearing.doing()))
            .collect()
    }
}

/// The number of the reply `conversation` is forming on chain, whoever may read its words.
pub async fn reply_forming(host: &Host, conversation: u64) -> Result<Option<u64>, Error> {
    let asked = harness_contract::ask::ReplyForming {
        thread: conversation,
    };
    host.query(asked).await
}

/// Whether the chain is past the `reply` of `conversation` that is heard, so that what it landed is all it
/// lands. A harness from before it told which reply forms never says so.
pub async fn is_settled(host: &Host, conversation: u64, reply: u64) -> Result<bool, Error> {
    let asked = harness_contract::ask::ReplyForming {
        thread: conversation,
    };
    let forming = host.query_where_known(asked).await?;
    Ok(forming.is_some_and(|forming| forming.is_none_or(|now| now > reply)))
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
                let asked = harness_contract::ask::LiveFeeds {
                    conversations: conversations.clone(),
                };
                async move { host.query_where_known(asked).await }
            },
            |view, feeds, whence, cx| match (feeds, whence) {
                (Ok(feeds), Whence::Node) => {
                    let feeds = feeds.unwrap_or_default();
                    placed(view, feeds.iter().filter_map(Open::read).collect(), cx);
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
        let asked = LaneFollow {
            lane: hearing.feed.lane.clone(),
            node: hearing.feed.node.clone(),
            ask: hearing.feed.ask.clone(),
        };
        let stream = cx.follow::<FollowLane>(asked, move |view, item, cx| {
            take(view, conversation, item, cx);
        });
        hearing.stream = Some(stream);
    }
    hearings.insert(conversation, hearing);
    if replaces {
        view.went_on(conversation, cx);
    }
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
        Ok(LaneHeard::Opened) => hearing.came = 0,
        Ok(LaneHeard::Bytes(bytes)) => {
            if hearing.take(&bytes) {
                view.went_on(conversation, cx);
            }
        }
        Ok(LaneHeard::Finished) => {}
        Err(refused) => log_refused(&cx.host(), "a reply being written", &refused),
    }
}

fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{what} refused: {refusal}"));
}
