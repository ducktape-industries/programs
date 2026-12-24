//! A conversation's frames as their gists (`harness_contract::Gist`): each tool called says what it
//! does as `TurnsNow` has it, a `gather` is the calls it holds, and what an agent does to keep its
//! own affairs (its topic, its waits, its bookings) is not told.
use std::collections::BTreeMap;

use abi::open::Open;
use conversations_contract::Address;
use program::{Error, QueryCtx};
use serde_json::Value;

use crate::state::THREADS;
use crate::tools::{self, Answer, Resolved};
use crate::{
    Asked, Body, Frame, Gist, GistPart, GistTold, PageRequest, PageResponse, Place, Said, ToolKind,
};

const LINK: &str = "duck://";
const GATHER: &str = "gather";

pub(crate) fn from(
    ctx: &QueryCtx,
    thread: u64,
    from: u64,
    page: &PageRequest,
) -> Result<PageResponse<Open<Gist>>, Error> {
    let agent = THREADS.get(ctx, &thread)?.map(|row| row.agent);
    let mut toolbox = Toolbox {
        ctx,
        thread,
        agent,
        known: BTreeMap::new(),
    };
    crate::queries::frames_from(ctx, thread, from, page)?
        .try_map(|frame| Ok(Open::of(&toolbox.gist(frame))))
}

/// The tools the frames of one page name, each found once.
struct Toolbox<'a> {
    ctx: &'a QueryCtx,
    thread: u64,
    agent: Option<u64>,
    known: BTreeMap<String, Option<Resolved>>,
}

impl Toolbox<'_> {
    fn tool(&mut self, name: &str) -> Option<&Resolved> {
        let (ctx, agent) = (self.ctx, self.agent);
        let known = self.known.entry(name.to_owned());
        let found = known.or_insert_with(|| tools::resolve(ctx, agent?, name).ok().flatten());
        found.as_ref()
    }

    fn does(&mut self, name: &str, input: &Value) -> (String, Option<ToolKind>) {
        match self.tool(name) {
            Some(tool) => (tool.doing(input), tool.kind()),
            None => (tools::spelled(name), None),
        }
    }

    fn gist(&mut self, frame: Frame) -> Gist {
        let told = self.told(frame.body);
        Gist {
            seq: frame.seq,
            time: frame.time,
            told: told.iter().map(Open::of).collect(),
        }
    }

    fn told(&mut self, body: Body) -> Vec<GistTold> {
        match body {
            Body::Heard { items } => (items.into_iter())
                .map(|item| {
                    GistTold::Asked(Asked {
                        answered_at: crate::owed::answered_at(&item),
                        by: item.envelope.author,
                        name: Some(item.envelope.name),
                        at: Some(item.envelope.place),
                        text: item.envelope.text,
                    })
                })
                .collect(),
            #[allow(deprecated)]
            Body::Post { author, text } | Body::Light { author, text } => {
                vec![GistTold::Asked(Asked {
                    by: author,
                    name: None,
                    at: None,
                    text,
                    answered_at: Vec::new(),
                })]
            }
            Body::Turn { said, .. } => self.turn(said),
            Body::Refused { call, .. } => vec![GistTold::Refused {
                call,
                parts: Vec::new(),
            }],
            Body::Result {
                call,
                tool,
                text,
                failed,
            }
            | Body::Arrived {
                call,
                tool,
                text,
                failed,
            } => self.came_back(call, &tool, &text, failed),
            Body::Read {
                call, tool, blob, ..
            } => {
                let its_calls = (tool == GATHER).then(|| crate::reading::held(self.ctx, &blob));
                let its_calls = its_calls.flatten().unwrap_or_default();
                self.came_back(call, &tool, &its_calls, false)
            }
            Body::Receipt { .. }
            | Body::Notice { .. }
            | Body::Compaction { .. }
            | Body::Harness { .. } => Vec::new(),
        }
    }

    fn turn(&mut self, said: Vec<Said>) -> Vec<GistTold> {
        let mut told = Vec::new();
        let mut words = String::new();
        let mut posted = false;
        let mut answers = Vec::new();
        for said in said {
            match said {
                Said::Text(text) | Said::Cited { text, .. } => words.push_str(&text),
                Said::ToolUse { id, name, input } => {
                    let input = serde_json::from_str(&input).unwrap_or_default();
                    posted |= tools::posts(&name);
                    answers.push(self.answers(&name, &input));
                    self.calls(&id, &name, &input, &mut told);
                }
                Said::ServerToolUse { id, name, input } => {
                    let input = serde_json::from_str(&input).unwrap_or_default();
                    self.calls(&id, &name, &input, &mut told);
                    told.push(GistTold::CameBack {
                        call: id,
                        links: Vec::new(),
                    });
                }
                Said::Thinking { .. } | Said::RedactedThinking(_) | Said::ServerToolResult(_) => {}
            }
        }
        let called = !answers.is_empty();
        let brings_an_answer = answers.contains(&Answer::Result);
        let asks_at_once = tools::asks_at_once(posted, answers.into_iter());
        let ended = !called || !(brings_an_answer || asks_at_once);
        if ended {
            let words = (!called && !words.trim().is_empty()).then_some(words);
            told.push(GistTold::Ended { text: words });
        }
        told
    }

    /// What the call answers its turn: one that only starts brings an answer back where it is
    /// detached, and a gather only starts where all it holds does.
    fn answers(&mut self, name: &str, input: &Value) -> Answer {
        let answer = match name {
            GATHER => {
                let mut held = calls_of(input).peekable();
                let only_starts = held.peek().is_some()
                    && held.all(|(tool, input)| self.answers(tool, input) == Answer::Started);
                match only_starts {
                    true => Answer::Started,
                    false => Answer::Result,
                }
            }
            _ => self.tool(name).map_or(Answer::Result, Resolved::answer),
        };
        match answer {
            Answer::Started if tools::detached(input) => Answer::Result,
            answer => answer,
        }
    }

    fn calls(&mut self, id: &str, name: &str, input: &Value, told: &mut Vec<GistTold>) {
        if name != GATHER {
            told.extend(self.call(id, id, 0, name, input));
            return;
        }
        for (index, (tool, input)) in calls_of(input).enumerate() {
            let child = crate::gather::child_of(id, index);
            told.extend(self.call(id, &child, index as u32, tool, input));
        }
    }

    fn call(
        &mut self,
        id: &str,
        ran_as: &str,
        nth: u32,
        name: &str,
        input: &Value,
    ) -> Option<GistTold> {
        let part = GistPart {
            call: id.to_owned(),
            nth,
        };
        if tools::posts(name) {
            let text = input["text"].as_str()?.to_owned();
            let at = tools::posting(name, &input.to_string()).map(|(at, _)| at);
            let linked = at.as_ref().map(|at| self.threads_linked(at, &text));
            return (!text.trim().is_empty()).then(|| GistTold::Posted {
                part,
                message: tools::message_id(self.thread, ran_as),
                at,
                linked: linked.unwrap_or_default(),
                text,
            });
        }
        if self.tool(name).is_some_and(Resolved::is_own_affair) {
            return None;
        }
        let (doing, kind) = self.does(name, input);
        Some(GistTold::Called { part, doing, kind })
    }

    fn threads_linked(&self, at: &Place, text: &str) -> Vec<Place> {
        let at = at.thread_address(at.root());
        let blocks = conversations_contract::parse_message(text);
        let threads = crate::buried::linked(self.ctx, &at, &blocks);
        let place = |at: Address| {
            let thread = at.thread();
            Place::of(at, thread)
        };
        threads.into_iter().map(place).collect()
    }

    fn came_back(&mut self, call: String, tool: &str, text: &str, failed: bool) -> Vec<GistTold> {
        let parts = match tool {
            GATHER => serde_json::from_str::<Value>(text).ok(),
            _ => None,
        };
        let parts = (parts.as_ref()).and_then(|answer| answer["results"].as_array());
        let (links, refused) = match parts {
            Some(parts) => {
                let mut links = Vec::new();
                let mut refused = Vec::new();
                for (nth, part) in (0..).zip(parts) {
                    let tool = part["tool"].as_str().unwrap_or_default();
                    match part["failed"] == true {
                        true => refused.push(nth),
                        false => links
                            .extend(self.answered(tool, part["text"].as_str().unwrap_or_default())),
                    }
                }
                (links, (!refused.is_empty()).then_some(refused))
            }
            None if failed => (Vec::new(), Some(Vec::new())),
            None => (self.answered(tool, text), None),
        };
        let back = GistTold::CameBack {
            call: call.clone(),
            links,
        };
        let refused = refused.map(|parts| GistTold::Refused { call, parts });
        [back].into_iter().chain(refused).collect()
    }

    fn answered(&mut self, tool: &str, text: &str) -> Vec<String> {
        let writes = self.tool(tool).and_then(Resolved::kind) == Some(ToolKind::Writes);
        if !writes {
            return Vec::new();
        }
        let mut links: Vec<String> = Vec::new();
        for (at, _) in text.match_indices(LINK) {
            let ends = |sign: char| sign.is_whitespace() || matches!(sign, '"' | '\\' | '<' | '>');
            let run = text[at..].split(ends).next().unwrap_or_default();
            let link = &run[..ducklink::bare_end(run)];
            if !links.iter().any(|held| held == link) {
                links.push(link.to_owned());
            }
        }
        links
    }
}

/// The calls a gather holds, in order: each one's tool and what it takes.
fn calls_of(input: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let calls = input["calls"].as_array().into_iter().flatten();
    calls.map(|call| (call["tool"].as_str().unwrap_or(GATHER), &call["input"]))
}
