//! A conversation's frames as their gists (`harness_contract::Gist`): each tool called says what it
//! does as `TurnsNow` has it, a `gather` is the calls it holds, and what an agent does to keep its
//! own affairs (its topic, its waits, its bookings) is not told.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use abi::open::{Later, Open};
use borsh_json::discover;
use messaging_trait::Address;
use program::{Error, QueryCtx, invalid};
use serde_json::Value;

use crate::gathered::{GATHER, calls_of};
use crate::public_activity::Does;
use crate::sight::{Seen, Sight};
use crate::state::{CALL_ENDS, CALL_POSITIONS, CALLS, FRAMES, POST_ORIGINS, THREADS};
use crate::threads::lasting;
use crate::tools::turn_end::{self, After, ENDS_TURN, ends_turn};
use crate::tools::{self, Answer, Known, file};
use crate::{
    Asked, Body, CallSaid, CallState, Envelope, Frame, Gist, GistPart, GistTold, HarnessNotice,
    HeardAs, PageRequest, PageResponse, PageRows, Place, RefusedCall, Said, Since, Stretch,
    ThreadRow, ToolKind, Via,
};
use crate::{moments, post_input};

const LINK: &str = "duck://";

pub(crate) fn from(
    ctx: &QueryCtx,
    sight: &Sight,
    thread: u64,
    from: u64,
    page: &PageRequest,
) -> Result<PageResponse<Open<Gist>>, Error> {
    let mut toolbox = Toolbox::of(ctx, sight, thread)?;
    crate::queries::frames_from(ctx, sight, thread, from, page)?
        .try_map(|frame| Ok(Open::of(&toolbox.gist(frame)?)))
}

/// Where a stretch's newest frame lies, and where it begins.
struct Ends {
    row: ThreadRow,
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
    let Some(row) = THREADS.get(ctx, &stretch.thread)? else {
        return Ok(None);
    };
    let held = row.frames;
    let newest = match &stretch.to {
        Some(message) => made(ctx, message)?
            .filter(|(thread, _)| *thread == stretch.thread)
            .map(|(_, frame)| frame.min(held)),
        None => Some(held),
    };
    let oldest = match &stretch.since {
        Since::Time(time) => Some(Oldest::Time(*time)),
        Since::Frame(frame) => Some(Oldest::Frame((*frame).max(1))),
        Since::Post(message) => match made(ctx, message)? {
            Some((thread, frame)) if thread == stretch.thread => Some(Oldest::Frame(frame)),
            Some(elsewhere) => (FRAMES.get(ctx, &elsewhere)?).map(|frame| Oldest::Time(frame.time)),
            None => None,
        },
    };
    let ends = newest.zip(oldest);
    Ok(ends.map(|(newest, oldest)| Ends {
        row,
        newest,
        oldest,
    }))
}

pub(crate) fn steps(ctx: &QueryCtx, stretch: &Stretch) -> Result<Option<u64>, Error> {
    let Some(Ends {
        row,
        newest,
        oldest,
    }) = ends(ctx, stretch)?
    else {
        return Ok(None);
    };
    if !moments::are_noted(ctx, &row)? {
        return Ok(None);
    }
    let from = match oldest {
        Oldest::Time(time) => moments::before_time(ctx, row.id, time)?,
        Oldest::Frame(seq) if seq > newest => return Ok(Some(0)),
        Oldest::Frame(seq) => {
            let post = match &stretch.since {
                Since::Post(message) => Some(message.as_str()),
                _ => None,
            };
            let Some(before) = moments::before(ctx, &row, seq, post)? else {
                return Ok(None);
            };
            before + u64::from(post.is_some())
        }
    };
    let until = match stretch.to.as_deref() {
        Some(message) => moments::before(ctx, &row, newest, Some(message))?,
        None => Some(moments::total(ctx, row.id)?),
    };
    Ok(until.map(|until| until.saturating_sub(from)))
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
    writes: BTreeMap<String, Option<Box<file::FileTool>>>,
    runs_as: BTreeMap<(String, String), Option<String>>,
    streaming: BTreeSet<String>,
}

impl<'a> Toolbox<'a> {
    pub(crate) fn of(
        ctx: &'a QueryCtx,
        sight: &'a Sight<'a>,
        thread: u64,
    ) -> Result<Toolbox<'a>, Error> {
        let streams = crate::threads::streams(ctx, thread)?;
        Ok(Toolbox {
            ctx,
            seen: Some(sight.of_conversation(thread)),
            thread,
            agent: lasting(ctx, thread)?.map(|one| one.agent),
            kept: OnceCell::new(),
            known: BTreeMap::new(),
            writes: BTreeMap::new(),
            runs_as: BTreeMap::new(),
            streaming: streams.into_iter().map(|stream| stream.call).collect(),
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
            writes: BTreeMap::new(),
            runs_as: BTreeMap::new(),
            streaming: BTreeSet::new(),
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

    fn gist(&mut self, frame: Frame) -> Result<Gist, Error> {
        let (seq, time) = (frame.seq, frame.time);
        let told = self.told_to_date(frame)?;
        Ok(Gist {
            seq,
            time,
            told: told.iter().map(Open::of).collect(),
        })
    }

    /// The gist of a frame with how each call it made ended, where no frame up to `newest` says it.
    fn gist_to_date(&mut self, frame: Frame, newest: u64) -> Result<Gist, Error> {
        let made: Vec<String> = match &frame.body {
            Body::Turn { said, .. } => said.iter().filter_map(called).collect(),
            _ => Vec::new(),
        };
        let mut gist = self.gist(frame)?;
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
                end.map_or_else(|| Ok(Vec::new()), |end| self.told(end.body))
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
        if self.streaming.contains(&call.1) {
            return Ok(Vec::new());
        }
        let parts = crate::gather::failed_parts(self.ctx, &call)?;
        let call = call.1;
        let back = GistTold::CameBack {
            call: call.clone(),
            links: Vec::new(),
            ended_badly: Later::default(),
        };
        let refused = failed.then_some(GistTold::Refused { call, parts });
        Ok([back].into_iter().chain(refused).collect())
    }

    pub(crate) fn told_to_date(&mut self, frame: Frame) -> Result<Vec<GistTold>, Error> {
        let mut told = self.told(frame.body)?;
        for entry in &mut told {
            let GistTold::Asked(asked) = entry else {
                continue;
            };
            let (Some(heard), Some(at)) = (&mut asked.heard.0, &asked.at) else {
                continue;
            };
            let Some(id) = heard.owed else { continue };
            if self
                .seen
                .as_ref()
                .is_some_and(|seen| seen.sees(&at.resource))
            {
                heard.settled.0 = crate::owed::SETTLED.get(self.ctx, &id)?;
            }
        }
        let posted = told.iter().filter_map(|told| match told {
            GistTold::Posted { part, .. } | GistTold::Nodded { part, .. } => Some(&part.call),
            _ => None,
        });
        let mut refused = BTreeMap::new();
        for made in posted.collect::<BTreeSet<_>>() {
            let ends = self.ended_after(made.clone(), frame.seq)?;
            for end in ends {
                if let GistTold::Refused { call, parts } = end {
                    refused.insert(call, parts);
                }
            }
        }
        if refused.is_empty() {
            return Ok(told);
        }
        let failed = |part: &GistPart| {
            let parts = refused.get(&part.call);
            parts.is_some_and(|parts| parts.is_empty() || parts.contains(&part.nth))
        };
        let mut current = Vec::new();
        for one in told {
            match one {
                GistTold::Posted { part, .. } if failed(&part) => {
                    use tools::{Tool, post::Post};
                    current.push(GistTold::Called {
                        part: part.clone(),
                        doing: Post::DOING.to_owned(),
                        kind: Post::KIND,
                    });
                    current.push(GistTold::Unsent { part });
                }
                GistTold::Nodded { part, .. } if failed(&part) => {
                    current.push(GistTold::Unsent { part });
                }
                other => current.push(other),
            }
        }
        Ok(current)
    }

    pub(crate) fn told(&mut self, body: Body) -> Result<Vec<GistTold>, Error> {
        Ok(match body {
            Body::Heard { items } => (items.into_iter())
                .map(|item| {
                    let answered_at = crate::owed::answered_at(&item);
                    let Envelope {
                        author,
                        name,
                        why,
                        place,
                        seq,
                        thread,
                        text,
                        names,
                        ..
                    } = item.envelope;
                    let owed = match item.via {
                        Via::Owed { owed, .. } => Some(owed),
                        _ => None,
                    };
                    let heard = Box::new(HeardAs {
                        why,
                        seq,
                        thread,
                        names,
                        owed,
                        settled: Later(None),
                    });
                    GistTold::Asked(Asked {
                        by: author,
                        name: Some(name),
                        at: Some(place),
                        text,
                        answered_at,
                        heard: Later(Some(heard)),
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
                    heard: Later(None),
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
            } => self.came_back(call, &tool, &text, failed)?,
            Body::Read {
                call, tool, blob, ..
            } => {
                let its_calls = (tool == GATHER).then(|| crate::reading::held(self.ctx, &blob));
                let its_calls = its_calls.flatten().unwrap_or_default();
                self.came_back(call, &tool, &its_calls, false)?
            }
            Body::Harness {
                notice:
                    HarnessNotice::Call {
                        call,
                        said: CallSaid::Ended { said },
                        ..
                    },
            } => {
                let why = crate::stream_ends::why(self.ctx, self.thread, &call, 0, || {
                    crate::stream_ends::older(&said)
                })?;
                let badly = why.map(|why| (0, why));
                vec![GistTold::CameBack {
                    call,
                    links: Vec::new(),
                    ended_badly: Later(badly.into_iter().collect()),
                }]
            }
            Body::Harness { mut notice } => {
                match &mut notice {
                    HarnessNotice::WorkEnded { outcome, .. } => outcome.data = None,
                    HarnessNotice::Call {
                        said: CallSaid::EndedUnsaid { status, body },
                        ..
                    } => {
                        *body = format!("HTTP {status}");
                    }
                    _ => {}
                }
                let end = match &notice {
                    HarnessNotice::Call { call, said, .. }
                        if !matches!(said, CallSaid::Notes { .. }) =>
                    {
                        Some(GistTold::CameBack {
                            call: call.clone(),
                            links: Vec::new(),
                            ended_badly: Later::default(),
                        })
                    }
                    _ => None,
                };
                let is_told = !notice.guides() && !notice.is_of_its_call();
                let told = is_told.then_some(GistTold::Noticed { notice });
                end.into_iter().chain(told).collect()
            }
            Body::Notice { text } => vec![GistTold::Noted { text }],
            Body::Compaction { .. } => vec![GistTold::SummedUp],
            Body::Receipt { .. } => Vec::new(),
        })
    }

    fn turn(&mut self, said: Vec<Said>) -> Vec<GistTold> {
        let end = self.ends(&said).then(|| GistTold::end_of(&said));
        let mut told = Vec::new();
        for said in said {
            match said {
                Said::Text(_) | Said::Cited { .. } => {}
                Said::ToolUse { id, name, input } => {
                    let input = serde_json::from_str(&input).unwrap_or_default();
                    self.calls(&id, &name, &input, &mut told);
                }
                Said::ServerToolUse { id, name, input } => {
                    let input = serde_json::from_str(&input).unwrap_or_default();
                    self.calls(&id, &name, &input, &mut told);
                    told.push(GistTold::CameBack {
                        call: id,
                        links: Vec::new(),
                        ended_badly: Later::default(),
                    });
                }
                Said::Thinking { .. } | Said::RedactedThinking(_) | Said::ServerToolResult(_) => {}
            }
        }
        told.extend(end);
        told
    }

    /// Whether a turn that said this ends its agent's work. A post that says neither is from when each
    /// ended its turn.
    pub(crate) fn ends(&mut self, said: &[Said]) -> bool {
        let calls = said.iter().filter_map(|said| match said {
            Said::ToolUse { name, input, .. } => {
                let mut input: Value = serde_json::from_str(input).unwrap_or_default();
                let ended_unsaid = post_input::posts(name) && ends_turn(name, &input).is_none();
                if let Some(fields) = input.as_object_mut().filter(|_| ended_unsaid) {
                    fields.insert(ENDS_TURN.to_owned(), Value::Bool(true));
                }
                Some((name.as_str(), input))
            }
            _ => None,
        });
        let calls: Vec<(&str, Value)> = calls.collect();
        let calls = calls.iter().map(|(name, input)| (*name, input));
        let answer = &mut |name: &str| self.tool(name).map_or(Answer::Result, Known::answer);
        turn_end::after(calls, answer) == After::Ended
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
    ) -> Vec<GistTold> {
        let part = GistPart {
            call: id.to_owned(),
            nth,
        };
        if post_input::posts(name) {
            let text = input["text"].as_str().unwrap_or_default().to_owned();
            let with = crate::PostedWith::of(input);
            let empty = text.trim().is_empty() && with.files.is_empty();
            if empty {
                return Vec::new();
            }
            let at = post_input::posting(name, &input.to_string());
            let at = at.and_then(|(at, _)| crate::place_names::place_named(self.ctx, at).ok());
            let linked = at.as_ref().map(|at| self.threads_linked(at, &text));
            return vec![GistTold::Posted {
                part,
                message: post_input::message_id(self.thread, ran_as),
                at,
                linked: linked.unwrap_or_default(),
                text,
                with: Later(with),
            }];
        }
        if self.tool(name).is_some_and(Known::is_own_affair) {
            return Vec::new();
        }
        let Does {
            words: doing, kind, ..
        } = self.does(name, input);
        let nodded = self.nodded(part.clone(), name, input);
        let called = GistTold::Called { part, doing, kind };
        [called].into_iter().chain(nodded).collect()
    }

    fn nodded(&mut self, part: GistPart, name: &str, input: &Value) -> Option<GistTold> {
        let written;
        let (program, op) = if name == discover::CALL {
            (input["program"].as_str()?, input.get("op")?)
        } else {
            input.get("emoji")?.as_str()?;
            let (ctx, agent) = (self.ctx, self.agent?);
            let tool = self
                .writes
                .entry(name.to_owned())
                .or_insert_with(|| match tools::resolve(ctx, agent, name).ok()?? {
                    tools::Resolved::File(tool) => Some(tool),
                    tools::Resolved::Native(_) => None,
                });
            let (program, op) = tool.as_ref()?.written(input)?;
            written = op;
            (program, &written)
        };
        if op["answered"].is_object() {
            let here = self
                .ctx
                .same_program(program, &self.ctx.env().program)
                .ok()?;
            return here.then_some(GistTold::Nodded { part, emoji: None });
        }
        let reaction = op.get("react")?;
        let seat = messaging_trait::seated(self.ctx)?;
        if !self.ctx.same_program(&seat, program).ok()? {
            return None;
        }
        let at = &reaction["resource"];
        for field in ["program", "kind", "id"] {
            at[field].as_str()?;
        }
        reaction["seq"].as_u64()?;
        let emoji = Some(reaction["emoji"].as_str()?.to_owned());
        (reaction["on"] == true).then_some(GistTold::Nodded { part, emoji })
    }

    fn threads_linked(&self, at: &Place, text: &str) -> Vec<Place> {
        let at = at.thread_address(at.root());
        let links = crate::messages::links_said(text);
        let threads = crate::buried::linked(self.ctx, &at, &links);
        let place = |at: Address| {
            let thread = at.thread();
            Place::of(at, thread)
        };
        threads.into_iter().map(place).collect()
    }

    /// What each call did that a frame says went wrong, and why: refused, or ended badly.
    pub(crate) fn went_wrong(
        &mut self,
        body: &Body,
        told: &[GistTold],
    ) -> Result<Vec<RefusedCall>, Error> {
        let mut parts = BTreeMap::new();
        let mut whole = false;
        for one in told {
            match one {
                GistTold::Refused { parts: refused, .. } => {
                    whole = refused.is_empty();
                    for &nth in refused {
                        parts.entry(nth).or_insert(None);
                    }
                }
                GistTold::CameBack { ended_badly, .. } => {
                    for (nth, why) in &ended_badly.0 {
                        parts.insert(*nth, Some(why.clone()));
                    }
                }
                _ => {}
            }
        }
        let (call, tool, answer) = match body {
            Body::Refused {
                call,
                tool,
                problem,
            } => (call, tool, problem.clone()),
            Body::Result {
                call, tool, text, ..
            }
            | Body::Arrived {
                call, tool, text, ..
            } => (call, tool, text.clone()),
            Body::Read {
                call, tool, blob, ..
            } => (
                call,
                tool,
                crate::reading::held(self.ctx, blob).unwrap_or_default(),
            ),
            Body::Harness {
                notice: HarnessNotice::Call { call, tool, .. },
            } => (call, tool, String::new()),
            _ => return Ok(Vec::new()),
        };
        let input = self.took(call)?;
        let one_call = whole || tool != GATHER;
        if one_call {
            let part = GistPart {
                call: call.clone(),
                nth: 0,
            };
            let why = parts.remove(&0).flatten().unwrap_or(answer);
            return Ok(vec![self.went(part, tool, &input, why)]);
        }
        let results = results_of(&answer).unwrap_or_default();
        let mut calls = calls_of(&input);
        let each = (0..).zip(results).filter_map(|(nth, result)| {
            let input = calls.next().map_or(&Value::Null, |(_, input)| input);
            let why = parts
                .remove(&nth)?
                .unwrap_or_else(|| result["text"].as_str().unwrap_or_default().to_owned());
            let tool = result["tool"].as_str().unwrap_or_default();
            let part = GistPart {
                call: call.clone(),
                nth,
            };
            Some(self.went(part, tool, input, why))
        });
        Ok(each.collect())
    }

    fn took(&self, call: &str) -> Result<Value, Error> {
        let made = CALLS.get(self.ctx, &(self.thread, call.to_owned()))?;
        let made = match (&self.seen, made) {
            (Some(seen), Some(made)) => Some(seen.call(made)?),
            (_, made) => made,
        };
        let input = made.and_then(|made| serde_json::from_str(&made.input).ok());
        Ok(input.unwrap_or_default())
    }

    fn went(&mut self, part: GistPart, tool: &str, input: &Value, why: String) -> RefusedCall {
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

    fn came_back(
        &mut self,
        call: String,
        tool: &str,
        text: &str,
        failed: bool,
    ) -> Result<Vec<GistTold>, Error> {
        if self.streaming.contains(&call) {
            return Ok(Vec::new());
        }
        let parts = match tool {
            GATHER => results_of(text),
            _ => None,
        };
        let mut badly = Vec::new();
        let (links, refused) = match parts {
            Some(parts) => {
                let mut links = Vec::new();
                let mut refused = Vec::new();
                for (nth, part) in (0..).zip(&parts) {
                    let tool = part["tool"].as_str().unwrap_or_default();
                    let text = part["text"].as_str().unwrap_or_default();
                    let was_refused = part["failed"] == true;
                    let why = crate::stream_ends::why(self.ctx, self.thread, &call, nth, || {
                        let kind = self.tool(tool).and_then(Known::kind);
                        if kind != Some(ToolKind::Runs) {
                            return None;
                        }
                        crate::stream_ends::older(text)
                    })?;
                    badly.extend(why.map(|why| (nth, why)));
                    if was_refused {
                        refused.push(nth);
                    } else {
                        links.extend(self.answered(tool, text));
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
            ended_badly: Later(badly),
        };
        let refused = refused.map(|parts| GistTold::Refused { call, parts });
        Ok([back].into_iter().chain(refused).collect())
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
    match answer.get_mut("results")?.take() {
        Value::Array(results) => Some(results),
        _ => None,
    }
}
