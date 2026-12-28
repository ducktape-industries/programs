//! An agent asked to show the network how a service is read: the question goes to it in a
//! conversation of the two, and what it teaches brings the feed's sample here.
use feeds_contract::{FeedId, PROGRAM};
use quickchat_ask::{Asked, Asking};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::{Feeds, Route, words};

/// The feed an agent was asked about, and the conversation it was asked in once that is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AskedOf {
    pub(crate) feed: FeedId,
    pub(crate) conversation: Option<u64>,
}

fn asking(view: &mut Feeds) -> Option<&mut Asking> {
    Some(&mut view.asking)
}

fn landed(view: &mut Feeds, _: &str, asked: Asked, cx: &mut Context<Feeds>) {
    match asked {
        Asked::Opened(n) => {
            if let Some(asked) = &mut view.asked {
                asked.conversation = Some(n);
            }
        }
        Asked::Refused(why) => {
            view.asked = None;
            view.refused = Some(why);
        }
        Asked::InDoubt => view.look_whether_it_was_asked(cx),
    }
    cx.notify();
}

impl Feeds {
    pub(crate) fn may_ask_an_agent(&self) -> bool {
        self.quickchat.runs() && self.account.is_some()
    }

    /// The conversation an agent was asked in about the open feed, or none where none was asked.
    pub(crate) fn asked_here(&self) -> Option<&AskedOf> {
        let feed = self.route.feed();
        let asked = self.asked.as_ref();
        asked.filter(|asked| Some(asked.feed) == feed)
    }

    pub(crate) fn ask_agent(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.close_picker(cx);
        let is_on_its_way = self.asking.question().is_some() || self.asking.sending();
        let address = self.open.address().map(|held| held.address.clone());
        let link = self.route.feed().map(Route::Feed);
        let link = link.and_then(|route| self.link_to(route));
        let known = self.route.feed().zip(address).zip(link);
        let Some(((feed, address), link)) = known.filter(|_| !is_on_its_way) else {
            return;
        };
        self.refused = None;
        self.asked = Some(AskedOf {
            feed,
            conversation: None,
        });
        let text = words::asks_an_agent(&address, feed, &link, PROGRAM);
        let runs_as = self.quickchat_runs_as.clone();
        quickchat_ask::ask(self, asking, runs_as, agent, text, landed, cx);
        cx.notify();
    }

    /// Looks whether a question left in doubt was posted.
    pub(crate) fn look_whether_it_was_asked(&mut self, cx: &mut Context<Self>) {
        let runs_as = self.quickchat_runs_as.clone();
        quickchat_ask::look(self, asking, runs_as, landed, cx);
    }

    pub(crate) fn conversation_with_it(&self, n: u64) -> Option<String> {
        let chain = self.chain.as_ref()?;
        ducklink::mint(chain, quickchat_contract::PROGRAM, &[&n.to_string()])
    }
}
