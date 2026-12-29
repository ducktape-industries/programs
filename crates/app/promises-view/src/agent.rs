//! An agent asked to find a measure for a sentence and propose it: the question goes to it in a
//! conversation of the two, and what it proposes joins the list.
use harness_contract::AskableAgent;
use promises_contract::PromiseId;
use quickchat_ask::{Asked, Asking};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::{Promises, Route, words};

/// Whom a sentence went to, and the conversation it went in once that is known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AskedOf {
    pub(crate) sentence: String,
    /// The promise it was said of, or none for a new one.
    over: Option<PromiseId>,
    pub(crate) agent: u64,
    #[serde(default)]
    pub(crate) name_as_it_was_asked: String,
    pub(crate) conversation: Option<u64>,
}

fn asking(view: &mut Promises) -> Option<&mut Asking> {
    Some(&mut view.asking)
}

fn landed(view: &mut Promises, _: &str, asked: Asked, cx: &mut Context<Promises>) {
    match asked {
        Asked::Opened(n) => {
            if let Some(asked) = &mut view.asked {
                asked.conversation = Some(n);
            }
            view.typed.reset("");
        }
        Asked::Refused(why) => {
            view.asked = None;
            view.refused = Some(why);
        }
        Asked::InDoubt => view.look_whether_it_was_asked(cx),
    }
    cx.notify();
}

impl Promises {
    /// A page to say something on opens empty, unless what was said there last is still on its way.
    pub(crate) fn asks_anew(&mut self, route: Route) {
        self.asked.take_if(|asked| asked.conversation.is_some());
        let is_another = self.route.promise() != route.promise();
        let opens_empty = is_another & self.asked.is_none();
        if opens_empty {
            self.typed.reset("");
        }
    }

    /// Who was asked about what the open page asks for, or none where nobody was.
    pub(crate) fn asked_here(&self) -> Option<&AskedOf> {
        let over = self.route.promise();
        let asked = self.asked.as_ref();
        asked.filter(|asked| self.route.asks() && asked.over == over)
    }

    /// Whom to ask unless somebody else is picked: who knows the promise, else who proposed the last
    /// one, else the first who may be asked.
    pub(crate) fn whom(&self) -> Option<&AskableAgent> {
        let offered = self.offered.ready()?;
        let changed = self.route.promise().and(self.open.promise());
        let last = self.listed().first().map(|card| &card.promise);
        let known = changed.or(last).into_iter().flat_map(|promise| {
            let takers = promise.terms.takers.iter().copied();
            std::iter::once(promise.proposed.by).chain(takers)
        });
        let mut known = known.filter_map(|one| offered.iter().find(|agent| agent.agent == one));
        known.next().or(offered.first())
    }

    pub(crate) fn ask_agent(&mut self, agent: u64, cx: &mut Context<Self>) {
        let offered = self.offered.ready().into_iter().flatten();
        let mut listed = self.agents_offered().iter().chain(offered);
        let asked = listed.find(|listed| listed.agent == agent);
        let name_as_it_was_asked = asked.map(|asked| asked.name.clone()).unwrap_or_default();
        self.close_picker(cx);
        let sentence = self.typed.text().trim().to_owned();
        let is_on_its_way = self.asking.question().is_some() | self.asking.sending();
        let has_nothing_to_send = sentence.is_empty() | is_on_its_way;
        if has_nothing_to_send {
            return;
        }
        let over = self.route.promise();
        let text = match over {
            None => words::asks_for_one(&sentence),
            Some(over) => {
                let Some(link) = self.link_to(Route::Promise(over)) else {
                    return;
                };
                words::asks_for_another(&sentence, over, &link)
            }
        };
        self.refused = None;
        self.asked = Some(AskedOf {
            sentence,
            over,
            agent,
            name_as_it_was_asked,
            conversation: None,
        });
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
