//! A command that stays open from one turn of a talk to the next, with all it started. The turn that ends
//! leaves on the chain what the next one goes on from, and no word of what was said. Until that comes the
//! command is answered here, by a run of its own for each that waits: its agent may work on by itself, as
//! once something it started is done, but nobody hears it then, so a call of this network's tools is not
//! made and nobody is asked about a step. That run is over as soon as a turn goes on in the command, and
//! says so where the command ended by itself.
use std::collections::BTreeMap;
use std::future::{Future, pending, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use abi::role::halo::{ApprovedAsk, ApprovedSaid, MAX_PAGE, Started};
use acp::{ALLOWED, Allowed, PROGRAM, PageRequest, Query, Reply, STAYING, Stays};
use model_wire::{Class, Failure, Request, Usage};
use program::{Ctx, Error, unexpected_reply};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lines::Lines;
use crate::{hosted, mcp, run, talk};

/// Computer, agent and talk.
pub(crate) type At = (Vec<u8>, u64, String);

pub(crate) const NOBODY_HEARS: &str = "This call was not made: between your last answer and the next message none of your calls of these tools is. Make it once that message is there, if it is needed still.";

/// What the next turn goes on from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct StoodAt {
    /// How much of what the command writes was heard.
    pub(crate) read: u64,
    /// Where it said what it can, and where how the session stood as it was opened.
    pub(crate) hello: u64,
    pub(crate) opened: u64,
    pub(crate) begun_with: String,
    /// What an agent that sums its usage had summed to.
    #[serde(default)]
    pub(crate) summed: Usage,
}

impl StoodAt {
    fn of(stays: &Stays) -> Option<StoodAt> {
        serde_json::from_slice(&stays.kept).ok()
    }
}

/// What a tool takes, less the words that explain it.
fn takes(schema: &Value) -> Value {
    match schema {
        Value::Object(held) => {
            let explains = |name: &str, held: &Value| (name == "description") & held.is_string();
            let says = held.iter().filter(|(name, held)| !explains(name, held));
            let says = says.map(|(name, held)| (name.clone(), takes(held)));
            Value::Object(says.collect())
        }
        Value::Array(held) => Value::Array(held.iter().map(takes).collect()),
        other => other.clone(),
    }
}

/// A digest of what a command hears only as it begins: with another one the turn begins anew. A tool that is
/// only explained in other words is none, since programs change those often and all the command started would
/// end for it.
pub(crate) fn begun_with(ctx: &Ctx, request: &Request) -> String {
    let tools = request.tools.iter();
    let tools: BTreeMap<&str, Value> = tools
        .map(|tool| (tool.name.as_str(), takes(&tool.schema)))
        .collect();
    let with = json!([request.system, tools, request.model, request.thinking]);
    abi::hex(&ctx.sha256(with.to_string()))
}

/// A command that a turn goes on in after another.
pub(crate) struct TakenUp {
    pub(crate) command: u64,
    pub(crate) started_by: u64,
    pub(crate) stood_at: StoodAt,
}

/// The command that waits for the next turn of a talk, where that can go on in it. One it can't go on in is
/// ended first, since what begins anew opens the same session.
pub(crate) async fn taken_up(
    ctx: &Ctx,
    at: &At,
    command: &str,
    begun_with: &str,
    has_a_session: bool,
) -> Result<Option<TakenUp>, Failure> {
    let unread = |error: Error| Failure::new(Class::Provider, error.message);
    let stays = STAYING.row_of(ctx, &ctx.env().program, at);
    let Some(stays) = stays.map_err(unread)? else {
        return Ok(None);
    };
    if let Some(turn) = stays.turn {
        let why =
            format!("turn {turn} goes on in this talk still, and this one would write beside it");
        return Err(Failure::new(Class::Provider, why));
    }
    let is_the_same = (stays.command == command) & has_a_session & !stays.is_over;
    let stood_at = StoodAt::of(&stays).filter(|at| is_the_same & (at.begun_with == begun_with));
    let started_by = stays.started_by;
    let held = hosted::held(ctx, started_by).await.map_err(unread)?;
    if let Some((command, stood_at)) = held.zip(stood_at) {
        return Ok(Some(TakenUp {
            command: command.id,
            started_by,
            stood_at,
        }));
    }
    let ended = run::stops(ctx, started_by).await;
    ended.map(|()| None).map_err(unread)
}

/// Whether the command a turn was to go on in is not to go on by now.
pub(crate) fn is_let_go(ctx: &Ctx, at: &At) -> bool {
    let stays = STAYING.row_of(ctx, &ctx.env().program, at);
    stays.is_ok_and(|stays| stays.is_none_or(|stays| stays.is_over))
}

/// The command a turn goes on in on this computer: the one that stayed open for its talk, or the one it
/// started.
pub(crate) async fn of_turn(ctx: &Ctx, node: &[u8], id: u64) -> Result<Option<Started>, Error> {
    let mut stay = on(ctx, node)?.into_iter().map(|(_, stays)| stays);
    let its = stay.find(|stays| stays.turn == Some(id));
    hosted::held(ctx, its.map_or(id, |stays| stays.started_by)).await
}

/// The commands that stay open on a computer.
pub(crate) fn on(ctx: &Ctx, node: &[u8]) -> Result<Vec<(At, Stays)>, Error> {
    let here = STAYING.prefix_of(&node.to_vec());
    STAYING.rows_of(ctx, &ctx.env().program, here)
}

/// Ends the commands here that wait for a turn and whose agent may not run by them any more.
pub(crate) async fn ends_what_may_not_go_on(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    if on(ctx, node)?.is_empty() {
        return Ok(());
    }
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(u64::from(MAX_PAGE)),
        };
        let node = node.to_vec();
        let page = match hosted::asked(ctx, &Query::Open { node, page }).await? {
            Reply::Open(page) => page,
            other => return Err(unexpected_reply(PROGRAM, "Open", &other)),
        };
        for open in page.items.iter().filter_map(abi::open::Open::read) {
            if open.turn.is_none() & !open.goes_on {
                run::stops(ctx, open.started_by).await?;
            }
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

enum Heard {
    Said(Result<ApprovedSaid, Error>),
    Asked(Result<Option<ApprovedAsk>, Error>),
}

type Waits<T> = Pin<Box<dyn Future<Output = Result<T, Error>>>>;

fn waits_for_words(ctx: &Ctx, command: u64, past: u64) -> Waits<ApprovedSaid> {
    let ctx = ctx.clone();
    Box::pin(async move { hosted::read(&ctx, command, past).await })
}

fn waits_for_an_ask(ctx: &Ctx, command: u64, held: &[String]) -> Waits<Option<ApprovedAsk>> {
    let (ctx, held) = (ctx.clone(), held.to_vec());
    Box::pin(async move { hosted::next_ask(&ctx, command, held).await })
}

/// Whether the command waits for its next turn as it did when this was read.
fn waits_still(ctx: &Ctx, at: &At, stays: &Stays) -> bool {
    let now = STAYING.row_of(ctx, &ctx.env().program, at);
    now.is_ok_and(|now| now.as_ref() == Some(stays))
}

/// Answers a command from the end of one turn to the beginning of the next.
pub(crate) async fn answers(ctx: &Ctx, key: Vec<u8>) {
    let Ok(at) = STAYING.key_of(&key) else { return };
    let stays = STAYING.row_of(ctx, &ctx.env().program, &at).ok().flatten();
    let Some(stays) = stays.filter(|stays| stays.turn.is_none()) else {
        return;
    };
    let command = match hosted::held(ctx, stays.started_by).await {
        Ok(Some(command)) => command.id,
        Ok(None) => return drop(run::stops(ctx, stays.started_by).await),
        Err(_) => return,
    };
    let mut lines = Lines::past(StoodAt::of(&stays).map_or(0, |at| at.read));
    let mut left_for_the_turn = Vec::new();
    let mut said = waits_for_words(ctx, command, lines.heard());
    let mut asked = waits_for_an_ask(ctx, command, &left_for_the_turn);
    loop {
        let heard = poll_fn(|context| match said.as_mut().poll(context) {
            Poll::Ready(said) => Poll::Ready(Heard::Said(said)),
            Poll::Pending => asked.as_mut().poll(context).map(Heard::Asked),
        });
        let heard = heard.await;
        if !waits_still(ctx, &at, &stays) {
            return;
        }
        match heard {
            Heard::Said(Ok(ApprovedSaid::Output(bytes))) => {
                lines.hears(lines.heard(), bytes);
                while let Some(line) = lines.next() {
                    let allowed =
                        talk::asks_first(&line) && are_allowed(ctx, &at, &stays.command).await;
                    if let Some(answer) = talk::between_turns(&line, allowed) {
                        // it takes none once it has ended, which reading it says
                        let _ = hosted::write(ctx, command, &answer).await;
                    }
                }
                said = waits_for_words(ctx, command, lines.heard());
            }
            Heard::Said(Ok(ApprovedSaid::Ended { .. }) | Err(_)) => {
                return drop(run::stops(ctx, stays.started_by).await);
            }
            Heard::Asked(Ok(Some(ask))) => {
                let line = mcp::line_of(&ask.body);
                if line.as_deref().is_some_and(mcp::asks_for_the_tools) {
                    left_for_the_turn.push(ask.ask);
                } else {
                    let answer = answer_to(line.as_deref());
                    let _ = hosted::answer(ctx, command, ask.ask, answer).await;
                }
                asked = waits_for_an_ask(ctx, command, &left_for_the_turn);
            }
            Heard::Asked(Ok(None) | Err(_)) => asked = Box::pin(pending()),
        }
    }
}

fn answer_to(line: Option<&str>) -> Result<Value, &'static str> {
    match line.map(|line| mcp::heard(line, &[])) {
        Some(mcp::Heard::Call { id, .. }) => Ok(mcp::not_made(&id, NOBODY_HEARS)),
        Some(mcp::Heard::Answer(answer)) => Ok(answer),
        Some(mcp::Heard::Nothing) => Ok(Value::Null),
        None => Err(mcp::COMMANDS_ALONE),
    }
}

/// Whether whoever approved the command allowed its agent every step ahead, as that stands now.
async fn are_allowed(ctx: &Ctx, at: &At, command: &str) -> bool {
    let (node, agent, _) = at;
    let program = &ctx.env().program;
    let approved = halo_role::placed_commands_of(ctx, program, node).await;
    let mut approved = approved.unwrap_or_default().into_iter();
    let Some(approved) = approved.find(|approved| approved.name == command) else {
        return false;
    };
    let of_this = (*agent, node.clone(), command.to_owned());
    let allowed = ALLOWED.row_of(ctx, program, &of_this).ok().flatten();
    allowed == Some(Allowed::of(&approved))
}
