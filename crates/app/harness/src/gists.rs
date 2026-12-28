//! A conversation's frames as their gists (`harness_contract::Gist`): each tool called says what it
//! does as `TurnsNow` has it, a `gather` is the calls it holds, and what an agent does to keep its
//! own affairs (its topic, its waits, its bookings) is not told.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use conversations_contract::Address;
use program::{Error, QueryCtx, invalid};
use serde_json::Value;

use crate::post_input;
use crate::public_activity::Does;
use crate::sight::{Seen, Sight};
use crate::state::{CALL_ENDS, CALL_POSITIONS, CALLS, FRAMES, POST_ORIGINS, THREADS};
use crate::tools::{self, Answer, Known, file};
use crate::{
    Asked, Body, CallState, Frame, Gist, GistPart, GistTold, PageRequest, PageResponse, PageRows,
    Place, RefusedCall, Said, Since, Stretch, ThreadRow, ToolKind,
};

const LINK: &str = "duck://";
pub(crate) const GATHER: &str = "gather";

pub(crate) fn from(
    ctx: &QueryCtx,
    sight: &Sight,
    thread: u64,
    from: u64,
    page: &PageRequest,
) -> Result<PageResponse<Open<Gist>>, Error> {
    let mut toolbox = Toolbox::of(ctx, sight, thread)?;
    crate::queries::frames_from(ctx, sight, thread, from, page)?
        .try_map(|frame| Ok(Open::of(&toolbox.gist(frame))))
}

/// Where a stretch's newest frame lies, and where it begins.
struct Ends {
    newest: u64,
    oldest: Oldest,
}

enum Oldest {
    Frame(u64),
    Time(u64),
}

/// The conversation and frame that made the post of this message id.
fn made(ctx: &QueryCtx, message: &String) -> Result<Option<(u64, u64)>, Error> {
    let Some(call) = POST_ORIGINS.get(ctx, message)? else {
        return Ok(None);
    };
    let at = CALL_POSITIONS.get(ctx, &call)?;
    Ok(at.map(|(frame, _)| (call.0, frame)))
}

fn ends(ctx: &QueryCtx, stretch: &Stretch) -> Result<Option<Ends>, Error> {
    let Some(held) = THREADS.get(ctx, &stretch.thread)?.map(|row| row.frames) else {
        return Ok(None);
    };
    let newest = match &stretch.to {
        Some(message) => made(ctx, message)?
            .filter(|(thread, _)| *thread == stretch.thread)
            .map(|(_, frame)| frame.min(held)),
        None => Some(held),
    };
    let oldest = match &stretch.since {
        Since::Time(time) => Some(Oldest::Time(*time)),
        Since::Post(message) => match made(ctx, message)? {
            Some((thread, frame)) if thread == stretch.thread => Some(Oldest::Frame(frame)),
            Some(elsewhere) => (FRAMES.get(ctx, &elsewhere)?).map(|frame| Oldest::Time(frame.time)),
            None => None,
        },
    };
    let ends = newest.zip(oldest);
    Ok(ends.map(|(newest, oldest)| Ends { newest, oldest }))
}

pub(crate) fn between(
    ctx: &QueryCtx,
    sight: &Sight,
    stretches: &[Stretch],
    page: &PageRequest,
) -> Result<PageRows<(u32, Open<Gist>)>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&stretches))?;
    let resumed: Option<(u32, u64)> = (listing.after().map(abi::decode).transpose())
        .map_err(|_| invalid("a page cursor of GistsBetween names a stretch and a frame"))?;
    let mut items = Vec::new();
    let mut told = None;
    for (nth, stretch) in (0u32..).zip(stretches) {
        let before = match resumed {
            Some((through, _)) if nth < through => continue,
            Some((through, frame)) if nth == through => frame,
            _ => u64::MAX,
        };
        let Some(ends) = ends(ctx, stretch)? else {
            continue;
        };
        let mut toolbox = Toolbox::of(ctx, sight, stretch.thread)?;
        let oldest = match ends.oldest {
            Oldest::Frame(seq) => seq,
            Oldest::Time(_) => 1,
        };
        let newest = ends.newest.min(before.saturating_sub(1));
        let mut back = FRAMES.back_from(stretch.thread, newest);
        for seq in (oldest..=newest).rev() {
            let Some(frame) = back.next(ctx)? else {
                break;
            };
            if matches!(ends.oldest, Oldest::Time(since) if frame.time < since) {
                break;
            }
            if items.len() as u64 == listing.limit() {
                let last: Option<(u32, u64)> = told;
                return Ok(listing.page(items, last.map(|at| abi::encode(&at))).into());
            }
            let frame = toolbox.seen(frame)?;
            items.push((nth, Open::of(&toolbox.gist_to_date(frame, ends.newest)?)));
            told = Some((nth, seq));
        }
    }
    Ok(listing.page(items, None).into())
}

/// Whether a turn that said this called this tool, alone or in a gather.
pub(crate) fn calls(said: &[Said], tool: &str) -> bool {
    said.iter().any(|said| match said {
        Said::ToolUse { name, input, .. } if name == GATHER => {
            let input = serde_json::from_str(input).unwrap_or_default();
            calls_of(&input).any(|(name, _)| name == tool)
        }
        Said::ToolUse { name, .. } => name == tool,
        _ => false,
    })
}

fn called(said: &Said) -> Option<String> {
    match said {
        Said::ToolUse { id, .. } => Some(id.clone()),
        Said::Text(_)
        | Said::Cited { .. }
        | Said::Thinking { .. }
        | Said::RedactedThinking(_)
        | Said::ServerToolUse { .. }
        | Said::ServerToolResult(_) => None,
    }
}

/// The tools the frames of one page name, each found once, and what the reader of that page sees.
pub(crate) struct Toolbox<'a> {
    ctx: &'a QueryCtx,
    seen: Option<Seen<'a>>,
    pub(crate) thread: u64,
    agent: Option<u64>,
    kept: OnceCell<file::Kept>,
    known: BTreeMap<String, Option<Known>>,
    runs_as: BTreeMap<(String, String), Option<String>>,
}

impl<'a> Toolbox<'a> {
    pub(crate) fn of(
        ctx: &'a QueryCtx,
        sight: &'a Sight<'a>,
        thread: u64,
    ) -> Result<Toolbox<'a>, Error> {
        Ok(Toolbox {
            ctx,
            seen: Some(sight.of_conversation(thread)),
            thread,
            agent: THREADS.get(ctx, &thread)?.map(|row| row.agent),
            kept: OnceCell::new(),
            known: BTreeMap::new(),
            runs_as: BTreeMap::new(),
        })
    }

    pub(crate) fn of_agent(ctx: &'a QueryCtx, owner: &ThreadRow) -> Toolbox<'a> {
        Toolbox {
            ctx,
            seen: None,
            thread: owner.id,
            agent: Some(owner.agent),
            kept: OnceCell::new(),
            known: BTreeMap::new(),
            runs_as: BTreeMap::new(),
        }
    }

    pub(crate) fn seen(&self, frame: Frame) -> Result<Frame, Error> {
        match &self.seen {
            Some(seen) => seen.frame(frame),
            None => Ok(frame),
        }
    }

    fn tool(&mut self, name: &str) -> Option<&Known> {
        let (ctx, agent, kept) = (self.ctx, self.agent, &self.kept);
        let known = self.known.entry(name.to_owned());
        let known = known.or_insert_with(|| {
            let agent = agent?;
            let kept = || kept.get_or_init(|| file::Kept::of(ctx, agent));
            tools::known(ctx, agent, kept, name)
        });
        known.as_ref()
    }

    fn does(&mut self, name: &str, input: &Value) -> Does {
        match self.tool(name) {
            Some(tool) => tool.does(input),
            None => tools::unresolved(name),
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

    /// The gist of a frame with how each call it made ended, where no frame up to `newest` says it.
    fn gist_to_date(&mut self, frame: Frame, newest: u64) -> Result<Gist, Error> {
        let made: Vec<String> = match &frame.body {
            Body::Turn { said, .. } => said.iter().filter_map(called).collect(),
            _ => Vec::new(),
        };
        let mut gist = self.gist(frame);
        for call in made {
            let ended = self.ended_after(call, newest)?;
            gist.told.extend(ended.iter().map(Open::of));
        }
        Ok(gist)
    }

    fn ended_after(&mut self, call: String, newest: u64) -> Result<Vec<GistTold>, Error> {
        let call = (self.thread, call);
        match CALL_ENDS.get(self.ctx, &call)? {
            Some(said) if said <= newest => Ok(Vec::new()),
            Some(said) => {
                let end = FRAMES.get(self.ctx, &(self.thread, said))?;
                let end = end.map(|end| self.seen(end)).transpose()?;
                Ok(end.map_or_else(Vec::new, |end| self.told(end.body)))
            }
            None => self.ended_unsaid(call),
        }
    }

    /// How a call ended that names no frame saying it: a good end kept quiet, or one from before
    /// harness kept which frame says it.
    fn ended_unsaid(&self, call: (u64, String)) -> Result<Vec<GistTold>, Error> {
        let state = CALLS.get(self.ctx, &call)?.map(|row| row.state);
        let Some(CallState::Done { failed, .. }) = state else {
            return Ok(Vec::new());
        };
        let parts = crate::gather::failed_parts(self.ctx, &call)?;
        let call = call.1;
        let back = GistTold::CameBack {
            call: call.clone(),
            links: Vec::new(),
        };
        let refused = failed.then_some(GistTold::Refused { call, parts });
        Ok([back].into_iter().chain(refused).collect())
    }

    pub(crate) fn told_to_date(&mut self, frame: Frame) -> Result<Vec<GistTold>, Error> {
        let mut told = self.told(frame.body);
        let posted = told.iter().filter_map(|told| match told {
            GistTold::Posted { part, .. } => Some(part.call.clone()),
            _ => None,
        });
        for made in posted.collect::<BTreeSet<String>>() {
            let ends = self.ended_after(made.clone(), frame.seq)?;
            let refused = ends.into_iter().find_map(|end| match end {
                GistTold::Refused { parts, .. } => Some(parts),
                _ => None,
            });
            let Some(refused) = refused else {
                continue;
            };
            let is_refused = |part: &GistPart| {
                part.call == made && (refused.is_empty() || refused.contains(&part.nth))
            };
            told.retain(|told| !matches!(told, GistTold::Posted { part, .. } if is_refused(part)));
        }
        Ok(told)
    }

    pub(crate) fn told(&mut self, body: Body) -> Vec<GistTold> {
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
        let ends = self.ends(&said);
        let mut told = Vec::new();
        let mut words = String::new();
        let mut called = false;
        for said in said {
            match said {
                Said::Text(text) | Said::Cited { text, .. } => words.push_str(&text),
                Said::ToolUse { id, name, input } => {
                    let input = serde_json::from_str(&input).unwrap_or_default();
                    called = true;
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
        if ends {
            let words = (!called && !words.trim().is_empty()).then_some(words);
            told.push(GistTold::Ended { text: words });
        }
        told
    }

    /// Whether a turn that said this ends its agent's work: it calls nothing that brings an answer.
    pub(crate) fn ends(&mut self, said: &[Said]) -> bool {
        let mut posted = false;
        let mut answers = Vec::new();
        for said in said {
            if let Said::ToolUse { name, input, .. } = said {
                let input = serde_json::from_str(input).unwrap_or_default();
                posted |= post_input::posts(name);
                answers.push(self.answers(name, &input));
            }
        }
        if answers.is_empty() {
            return true;
        }
        let brings_an_answer = answers.contains(&Answer::Result);
        !(brings_an_answer || tools::asks_at_once(posted, answers.into_iter()))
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
            _ => self.tool(name).map_or(Answer::Result, Known::answer),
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
        if post_input::posts(name) {
            let text = input["text"].as_str()?.to_owned();
            let at = post_input::posting(name, &input.to_string()).map(|(at, _)| at);
            let linked = at.as_ref().map(|at| self.threads_linked(at, &text));
            return (!text.trim().is_empty()).then(|| GistTold::Posted {
                part,
                message: post_input::message_id(self.thread, ran_as),
                at,
                linked: linked.unwrap_or_default(),
                text,
            });
        }
        if self.tool(name).is_some_and(Known::is_own_affair) {
            return None;
        }
        let Does {
            words: doing, kind, ..
        } = self.does(name, input);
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

    pub(crate) fn refused(&mut self, body: &Body) -> Result<Vec<RefusedCall>, Error> {
        let mut told = self.told(body.clone()).into_iter();
        let refused = told.find_map(|told| match told {
            GistTold::Refused { call, parts } => Some((call, parts)),
            _ => None,
        });
        let Some((call, parts)) = refused else {
            return Ok(Vec::new());
        };
        let (tool, why) = match body {
            Body::Refused { tool, problem, .. } => (tool, problem.clone()),
            Body::Result { tool, text, .. } | Body::Arrived { tool, text, .. } => {
                (tool, text.clone())
            }
            Body::Read { tool, blob, .. } => {
                let held = crate::reading::held(self.ctx, blob);
                (tool, held.unwrap_or_default())
            }
            _ => return Ok(Vec::new()),
        };
        let made = CALLS.get(self.ctx, &(self.thread, call.clone()))?;
        let made = match (&self.seen, made) {
            (Some(seen), Some(made)) => Some(seen.call(made)?),
            (_, made) => made,
        };
        let input = made.and_then(|made| serde_json::from_str::<Value>(&made.input).ok());
        let input = input.unwrap_or_default();
        if parts.is_empty() {
            return Ok(vec![self.refusal(
                GistPart { call, nth: 0 },
                tool,
                &input,
                why,
            )]);
        }
        let results = results_of(&why).unwrap_or_default();
        let each = parts.into_iter().filter_map(|nth| {
            let result = results.get(nth as usize)?;
            let tool = result["tool"].as_str().unwrap_or_default();
            let why = result["text"].as_str().unwrap_or_default().to_owned();
            let input = calls_of(&input).nth(nth as usize);
            let input = input.map_or(&Value::Null, |(_, input)| input);
            let call = call.clone();
            Some(self.refusal(GistPart { call, nth }, tool, input, why))
        });
        Ok(each.collect())
    }

    fn refusal(&mut self, part: GistPart, tool: &str, input: &Value, why: String) -> RefusedCall {
        let Does {
            words: doing, kind, ..
        } = self.does(tool, input);
        RefusedCall {
            part,
            tool: tool.to_owned(),
            doing,
            kind,
            why,
        }
    }

    fn came_back(&mut self, call: String, tool: &str, text: &str, failed: bool) -> Vec<GistTold> {
        let parts = match tool {
            GATHER => results_of(text),
            _ => None,
        };
        let (links, refused) = match parts {
            Some(parts) => {
                let mut links = Vec::new();
                let mut refused = Vec::new();
                for (nth, part) in (0..).zip(&parts) {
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
        if !text.contains(LINK) {
            return Vec::new();
        }
        let writes = self.tool(tool).and_then(Known::kind) == Some(ToolKind::Writes);
        if !writes {
            return Vec::new();
        }
        let mut links: Vec<String> = Vec::new();
        for (at, _) in text.match_indices(LINK) {
            let ends = |sign: char| sign.is_whitespace() || matches!(sign, '"' | '\\' | '<' | '>');
            let run = text[at..].split(ends).next().unwrap_or_default();
            let link = &run[..ducklink::bare_end(run)];
            let link = self.as_it_runs(link).unwrap_or_else(|| link.to_owned());
            if !links.contains(&link) {
                links.push(link);
            }
        }
        links
    }

    fn as_it_runs(&mut self, link: &str) -> Option<String> {
        let link = ducklink::Link::parse(link).ok()?;
        let ctx = self.ctx;
        let named = (link.chain.authority(), link.program.clone());
        let now = self.runs_as.entry(named);
        let now = now.or_insert_with_key(|(network, program)| renamed_here(ctx, network, program));
        let program = now.clone()?;
        Some(ducklink::Link { program, ..link }.to_string())
    }
}

fn renamed_here(ctx: &QueryCtx, network: &str, program: &str) -> Option<String> {
    let now = ctx.runs_as(program).ok()?;
    let is_here = now != program && crate::agents::network(ctx).ok()? == network;
    is_here.then_some(now)
}

fn results_of(text: &str) -> Option<Vec<Value>> {
    let mut answer: Value = serde_json::from_str(text).ok()?;
    match answer["results"].take() {
        Value::Array(results) => Some(results),
        _ => None,
    }
}

/// The calls a gather holds, in order: each one's tool and what it takes.
pub(crate) fn calls_of(input: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let calls = input["calls"].as_array().into_iter().flatten();
    calls.map(|call| (call["tool"].as_str().unwrap_or(GATHER), &call["input"]))
}
