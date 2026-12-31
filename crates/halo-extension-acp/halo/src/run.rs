//! A turn on this computer. It goes on in the command that stayed open after the turn before it (`staying`),
//! or else in one it starts, which is told what `talk` says and heard until the turn is over. That command
//! stays open for the next turn. One whose turn broke off is stopped before the end is said, so a session is
//! never open in two at once, and a turn that can't begin in the one that stayed open stops it and begins
//! anew. What is used of its person's plan is told after the end (`plan`), so no answer waits for it. What
//! it says goes to the chain
//! as it comes, one op at a time, and less of it from the moment whoever manages the agent has it hide its
//! steps: the row that says so is read before what was heard is taken in and before anything of it lands. A
//! question to a person ends the run and leaves the command standing; the answer goes on with it in a run of
//! its own. Nothing here fails: whatever breaks ends the turn in words its reader sees.
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll};

use abi::BlobId;
use abi::role::halo::http::Response;
use abi::role::halo::{ApprovedAsk, ApprovedSaid, ApprovedStart, MAX_PAGE};
use acp::{FIRST_WORDS, HIDDEN, Handed, ITS_OWN_CHOICE, Op, PROGRAM, SESSIONS, Stage, UNDER_WAY};
use halo_queue::Call;
use model_wire::{Class, Failure, Message, Request, Shown, Stop, Tool, Usage, UserBlock};
use program::{Ctx, Error, decoded};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::adapting::{self, Knows};
use crate::lines::Lines;
use crate::said::Answer;
use crate::staying::{self, StoodAt, TakenUp};
use crate::talk::{Asked, Asks, Over, Step, Talk, Told};
use crate::{hosted, mcp, plan};

/// An MCP client gives a request up after a minute, so a call that takes longer is answered before that
/// as going on.
const MILLISECONDS_A_CALL_IS_WAITED_FOR: u64 = 45_000;
/// Most calls that wait for nothing outside the network are back by then: a block to reach it, and two to
/// run in.
const BLOCKS_A_QUICK_CALL_TAKES: u64 = 3;
/// How far apart the numbers of two turns' asks begin.
const ASKS_A_TURN: u64 = 1 << 20;
const STOPS_HERE: &str =
    "Your turn ends here for a message that comes next, so this call was not made.";
const RESTARTED: &str = "(This was cut off: the program that runs this agent on its computer started again in the middle. What was done until then stays done, and the next message goes on from there.)";
const BEFORE_IT_BEGAN: &str =
    "the program that runs this agent on its computer started again before the turn began";
const GONE_WHILE_ASKED: &str = "(This was cut off: the agent's command ended while it waited for a person's answer. The next message goes on from there.)";

/// What the next run goes on from once a person answered.
#[derive(Serialize, Deserialize)]
struct Kept {
    talk: Talk,
    read: u64,
}

enum Heard {
    /// What it said past that many bytes.
    Said(u64, Result<ApprovedSaid, Error>),
    Asked(Result<Option<ApprovedAsk>, Error>),
    Returned(Vec<String>, Result<Vec<Option<Vec<BlobId>>>, Error>),
    Landed(Result<(), Error>),
}

type Wait = Pin<Box<dyn Future<Output = Heard>>>;
type Landing = Pin<Box<dyn Future<Output = Result<(), Error>>>>;

/// How a run leaves a turn.
enum Left {
    Asking,
    Over(Over),
    /// The chain has it begin no more, so its command was told nothing.
    NotBegun(Failure),
    Broken(String),
    /// Something it said did not reach the chain.
    Unheard(String),
}

/// What becomes of a turn after a run.
#[derive(PartialEq)]
enum Next {
    Over,
    /// It has not begun: the command that stayed open could not take it, and runs no more.
    BeginsAnew,
}

/// A call of one of this network's tools the command waits for.
struct Waited {
    ask: String,
    id: Value,
    call: String,
    tool: String,
    input: String,
    since: u64,
    at: u64,
}

struct Turn {
    ctx: Ctx,
    id: u64,
    agent: u64,
    /// The talk's name, as whoever asked for the turn calls it.
    name: String,
    /// The computer, and the approved command by its name.
    node: Vec<u8>,
    approved: String,
    /// The command, as this computer numbers it, and the turn that started it.
    command: u64,
    started_by: u64,
    begun_with: String,
    /// The program that knows the agent. None: it runs as one nobody here knows.
    adapter: Option<Knows>,
    tools: Vec<Tool>,
    talk: Talk,
    lines: Lines,
    calls: Vec<Waited>,
    is_told_of_returns: bool,
    /// The block at which its asker was last asked whether it is to stop, and whether it had worked by then.
    asked_at: Option<(u64, bool)>,
    /// The place of the next event.
    seq: u64,
    lands: Option<Landing>,
    asks: Option<Wait>,
    waits: Vec<Wait>,
}

fn unanswered(failure: &Failure) -> Vec<u8> {
    let response = Response {
        status: 502,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: serde_json::to_vec(failure).expect("a failure is JSON"),
    };
    abi::encode(&response)
}

fn answered() -> Vec<u8> {
    let response = Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "text/event-stream".to_owned())],
        body: Vec::new(),
    };
    abi::encode(&response)
}

/// Ends a turn that never began, and what the agent was not told stays to be told. Where that is refused
/// the turn is over already.
async fn never_began(ctx: &Ctx, id: u64, failure: Failure, forgets: Option<String>) {
    let end = Op::End {
        id,
        last: Vec::new(),
        events: 0,
        answer: unanswered(&failure),
        forgets,
    };
    let _ = hosted::land(ctx, &end).await;
}

/// Ends a turn that had begun and that no run holds any more. One that stops at `Stop::Pause` may be asked
/// on, and what it says of itself is read only where nobody does. A talk whose agent said nothing yet is
/// forgotten, since it may have heard nothing.
async fn cut_off(ctx: &Ctx, id: u64, why: &str, stop: Stop) {
    let next = halo_queue::placed_stream_at(ctx, id).map(|at| at.next);
    let Ok(next) = next else { return };
    let began = FIRST_WORDS.row_of(ctx, &ctx.env().program, &id);
    let mut answer = Answer::after_all_said();
    answer.breaks_off(why);
    answer.over(ITS_OWN_CHOICE, stop, Usage::default());
    let said = answer.unsaid(MAX_PAGE as usize);
    let last = events(id, next, &said);
    let end = Op::End {
        id,
        events: next + last.len() as u64,
        last,
        answer: answered(),
        forgets: began.ok().flatten(),
    };
    let _ = hosted::land(ctx, &end).await;
}

fn events(id: u64, from: u64, said: &[model_wire::Event]) -> Vec<acp::Event> {
    let places = (from..).zip(said);
    places
        .map(|(seq, said)| acp::event(id, seq, said))
        .collect()
}

/// Ends what an earlier run left of a turn, begun or not, and why the turn didn't go on.
pub(crate) async fn left(ctx: &Ctx, node: &[u8], id: u64, stage: &Stage, why: Option<String>) {
    stops_that_of(ctx, node, id).await;
    if *stage == Stage::Handed {
        let class = match why {
            Some(_) => Class::Provider,
            None => Class::Dropped,
        };
        let why = why.unwrap_or_else(|| BEFORE_IT_BEGAN.to_owned());
        never_began(ctx, id, Failure::new(class, why), None).await;
    } else {
        match why {
            Some(why) => cut_off(ctx, id, &why, Stop::EndTurn).await,
            None => cut_off(ctx, id, RESTARTED, Stop::Pause).await,
        }
    }
}

async fn stops_that_of(ctx: &Ctx, node: &[u8], id: u64) {
    if let Ok(Some(command)) = staying::of_turn(ctx, node, id).await {
        let _ = hosted::stop(ctx, command.id).await;
    }
}

/// Stops the command that a turn started, where it runs still, and says that it runs no more.
pub(crate) async fn stops(ctx: &Ctx, started_by: u64) -> Result<(), Error> {
    if let Some(command) = hosted::held(ctx, started_by).await? {
        hosted::stop(ctx, command.id).await?;
    }
    hosted::land(ctx, &Op::Stopped { id: started_by }).await
}

/// A turn whose command was told nothing of it yet, from there to where this run leaves it.
pub(crate) async fn handed(ctx: &Ctx, node: &[u8], call: &Call) {
    let mut next = Next::BeginsAnew;
    while next == Next::BeginsAnew {
        next = match Turn::starts(ctx, node, call).await {
            Ok((turn, first)) => turn.runs(first).await,
            Err(failure) => {
                never_began(ctx, call.id, failure, None).await;
                Next::Over
            }
        };
    }
}

/// A turn whose command waits for what its person said.
pub(crate) async fn told(ctx: &Ctx, call: &Call, yes: bool, kept: &[u8]) {
    let id = call.id;
    if hosted::land(ctx, &Op::GoesOn { id }).await.is_err() {
        return;
    }
    match Turn::goes_on(ctx, call, kept).await {
        Ok(mut turn) => {
            let first = turn.talk.person_says(yes);
            turn.runs(first).await;
        }
        Err(why) => {
            stops_that_of(ctx, &call.node, id).await;
            cut_off(ctx, id, &why, Stop::EndTurn).await;
        }
    }
}

fn decoded_json(kept: &[u8]) -> Result<Kept, String> {
    serde_json::from_slice(kept).map_err(|error| {
        format!("(This was cut off: what was kept of the turn while a person was asked does not read: {error}.)")
    })
}

fn unread(error: Error) -> Failure {
    Failure::new(Class::Provider, error.message)
}

async fn request_of(ctx: &Ctx, body: Vec<BlobId>) -> Result<Request, Failure> {
    let body = hosted::blobs(ctx, body).await.map_err(unread)?;
    serde_json::from_slice(&body).map_err(|error| {
        let why = format!("the request is not the harness wire: {error}");
        Failure::new(Class::Wire, why)
    })
}

/// What the command wrote, or that it ended.
fn output(said: Result<ApprovedSaid, Error>) -> Result<Vec<u8>, String> {
    match said {
        Ok(ApprovedSaid::Output(bytes)) => Ok(bytes),
        Ok(ApprovedSaid::Ended {
            exit_code, signal, ..
        }) => Err(ended(exit_code, signal)),
        Err(error) => Err(error.message),
    }
}

impl Turn {
    /// The turn before it began, in the command that waits for it or in one it starts, and what that is told
    /// first.
    async fn starts(ctx: &Ctx, node: &[u8], call: &Call) -> Result<(Turn, Vec<Step>), Failure> {
        let handed: Handed = decoded(PROGRAM, "Handed", &call.ask).map_err(unread)?;
        let mut request = request_of(ctx, handed.body.clone()).await?;
        let pictures = hosted::with_its_pictures(ctx, &mut request).await;
        pictures.map_err(|why| Failure::new(Class::Wire, why))?;
        let name = request.cache_key.clone().unwrap_or_default();
        let program = ctx.env().program.clone();
        let commands = halo_role::placed_commands_of(ctx, &program, node).await;
        let mut commands = commands.map_err(unread)?.into_iter();
        let Some(approved) = commands.find(|command| command.name == handed.command) else {
            return Err(unapproved(&handed.command));
        };
        let remembered = SESSIONS.row_of(ctx, &program, &(handed.agent, name.clone()));
        let remembered = remembered.map_err(unread)?;
        let session = remembered
            .filter(|talk| (talk.node.as_slice(), &talk.command) == (node, &handed.command));
        let adapters = adapting::every(ctx).await.map_err(unread)?;
        let adapter = adapting::who_knows(ctx, &handed, &approved.command.file, &adapters)
            .map_err(|why| Failure::new(Class::Provider, why))?;
        let at = (node.to_vec(), handed.agent, name.clone());
        let begun_with = staying::begun_with(ctx, &request);
        let (command, has_a_session) = (&handed.command, session.is_some());
        let taken_up = staying::taken_up(ctx, &at, command, &begun_with, has_a_session).await?;
        let (command, goes_on) = match taken_up {
            Some(TakenUp {
                command,
                started_by,
                stood_at,
            }) => (command, Some((started_by, stood_at))),
            None => {
                let started = hosted::start(ctx, call.id, handed.command.clone()).await;
                match started.map_err(unread)? {
                    ApprovedStart::Started(started) => (started.id, None),
                    ApprovedStart::Unapproved => return Err(unapproved(&handed.command)),
                    ApprovedStart::Another { sha256 } => {
                        let changed = Op::Changed {
                            id: call.id,
                            sha256,
                        };
                        let _ = hosted::land(ctx, &changed).await;
                        let had_a_file = approved.command.sha256.is_some();
                        return Err(another(&handed.command, had_a_file, &sha256));
                    }
                }
            }
        };
        let tools = request.tools.clone();
        let talk = Talk::of(Asked {
            request,
            folder: approved.command.folder,
            session: session.map(|talk| talk.session),
            questions_allowed: handed.questions_allowed,
            sign_ins: adapting::sign_ins(&adapters),
            asks_past: call.id * ASKS_A_TURN,
        });
        let mut turn = Turn::new(ctx, call, handed, name, command, tools, talk);
        turn.adapter = adapter;
        turn.begun_with = begun_with;
        let first = match goes_on {
            Some((started_by, stood_at)) => {
                turn.started_by = started_by;
                turn.takes_up(&stood_at).await
            }
            None => turn.talk.begins(),
        };
        Ok((turn, first))
    }

    /// What the command that stayed open is told first. Where it can't go on, the turn fails before it begins.
    async fn takes_up(&mut self, stood_at: &StoodAt) -> Vec<Step> {
        self.lines = Lines::past(stood_at.read);
        self.talk.goes_on_in_an_open_one(stood_at.summed);
        match self.goes_on_from(stood_at).await {
            Ok(first) => first,
            Err(why) => {
                let failure = Failure::new(Class::Provider, why);
                vec![Step::Over(Over::Failed(failure))]
            }
        }
    }

    /// Hears all that the command said since its last turn, before it is told anything, and then once more
    /// how its session was opened, which says what it is to be set to.
    async fn goes_on_from(&mut self, stood_at: &StoodAt) -> Result<Vec<Step>, String> {
        self.heeds_the_choice();
        let mut is_all = false;
        while !is_all {
            let past = self.lines.heard().saturating_sub(1);
            let bytes = output(hosted::read(&self.ctx, self.command, past).await)?;
            is_all = bytes.len() < 2;
            self.lines.hears(past, bytes);
            while let Some(said) = self.lines.next() {
                let steps = self.talk.heard(&said, Told::Nothing);
                self.takes(steps).await;
            }
        }
        let mut first = Vec::new();
        for at in [stood_at.hello, stood_at.opened] {
            let said = self.line_at(at).await?;
            self.talk.hears_at(at);
            self.talk.awaits(&said);
            let told = self.told(&said).await?;
            first.extend(self.talk.heard(&said, told));
        }
        Ok(first)
    }

    async fn line_at(&self, at: u64) -> Result<Value, String> {
        let mut lines = Lines::past(at);
        loop {
            if let Some(line) = lines.next() {
                return Ok(line);
            }
            let past = lines.heard();
            let said = hosted::read(&self.ctx, self.command, past).await;
            lines.hears(past, output(said)?);
        }
    }

    /// The turn as it was left when a person was asked, or why it can't go on.
    async fn goes_on(ctx: &Ctx, call: &Call, kept: &[u8]) -> Result<Turn, String> {
        let gone = || GONE_WHILE_ASKED.to_owned();
        let held = staying::of_turn(ctx, &call.node, call.id).await;
        let command = held.ok().flatten().ok_or_else(gone)?;
        let cut_off = |error: Error| format!("(This was cut off: {}.)", error.message);
        let adapters = adapting::every(ctx).await.map_err(cut_off)?;
        let mut kept: Kept = decoded_json(kept)?;
        kept.talk.answer.sign_ins = adapting::sign_ins(&adapters);
        let adapter = kept.talk.adapter.as_deref();
        let adapter = adapter.and_then(|program| adapting::still_knows(program, &adapters));
        let handed: Handed = decoded(PROGRAM, "Handed", &call.ask).map_err(cut_off)?;
        let request = request_of(ctx, handed.body.clone()).await;
        let request =
            request.map_err(|failure| format!("(This was cut off: {}.)", failure.message))?;
        let begun_with = staying::begun_with(ctx, &request);
        let name = request.cache_key.unwrap_or_default();
        let next = halo_queue::placed_stream_at(ctx, call.id)
            .map_err(cut_off)?
            .next;
        let (command, tools) = (command.id, request.tools);
        let mut turn = Turn::new(ctx, call, handed, name, command, tools, kept.talk);
        turn.adapter = adapter;
        turn.begun_with = begun_with;
        turn.lines = Lines::past(kept.read);
        turn.seq = next;
        Ok(turn)
    }

    fn new(
        ctx: &Ctx,
        call: &Call,
        handed: Handed,
        name: String,
        command: u64,
        tools: Vec<Tool>,
        talk: Talk,
    ) -> Turn {
        Turn {
            ctx: ctx.clone(),
            id: call.id,
            agent: handed.agent,
            name,
            node: call.node.clone(),
            approved: handed.command,
            command,
            started_by: call.id,
            begun_with: String::new(),
            adapter: None,
            tools,
            talk,
            lines: Lines::default(),
            calls: Vec::new(),
            is_told_of_returns: false,
            asked_at: None,
            seq: 0,
            lands: None,
            asks: None,
            waits: Vec::new(),
        }
    }

    async fn runs(mut self, first: Vec<Step>) -> Next {
        let left = self.goes(first).await;
        let over = match left {
            Left::Asking => {
                self.asks_a_person().await;
                return Next::Over;
            }
            Left::Over(over) => over,
            Left::NotBegun(failure) => return self.never_begins(failure).await,
            Left::Broken(why) => self.breaks_off(&why),
            Left::Unheard(why) => {
                let stands = halo_queue::placed_stream_at(&self.ctx, self.id);
                self.seq = stands.map_or(self.seq, |at| at.next);
                self.talk.answer.lost_what_was_unsaid();
                self.breaks_off(&why)
            }
        };
        self.ends(over).await
    }

    async fn stops(&self) {
        let _ = hosted::stop(&self.ctx, self.command).await;
    }

    /// The chain has the turn not begin. Where that is for the command alone, which is to stop by now, it
    /// begins in another, and otherwise one that stayed open waits on as it did.
    async fn never_begins(self, failure: Failure) -> Next {
        let has_stayed_open = self.talk.has_stayed_open();
        let at = (self.node.clone(), self.agent, self.name.clone());
        let is_let_go = has_stayed_open && staying::is_let_go(&self.ctx, &at);
        if is_let_go && stops(&self.ctx, self.started_by).await.is_ok() {
            return Next::BeginsAnew;
        }
        if !has_stayed_open {
            self.stops().await;
        }
        never_began(&self.ctx, self.id, failure, None).await;
        Next::Over
    }

    fn breaks_off(&mut self, why: &str) -> Over {
        if !self.talk.has_begun() {
            return Over::Failed(Failure::new(Class::Provider, why));
        }
        self.talk.breaks_off(&format!("(This was cut off: {why}.)"));
        Over::BrokeOff
    }

    async fn goes(&mut self, first: Vec<Step>) -> Left {
        self.waits_for_words();
        self.waits_for_an_ask();
        let left = self.takes(first).await;
        if let Some(left) = left.or_else(|| self.is_asking()) {
            return left;
        }
        self.waits_for_returns(self.ctx.env().height);
        loop {
            if let Some(left) = self.stops_for_a_message().await {
                return left;
            }
            if !self.talk.is_stopping() {
                self.lands_what_was_said();
            }
            let heard = poll_fn(|context| self.next(context)).await;
            let left = match heard {
                Heard::Said(past, said) => {
                    let left = self.said(past, said).await;
                    if left.is_none() {
                        self.waits_for_words();
                    }
                    left
                }
                Heard::Asked(asked) => self.asked(asked).await,
                Heard::Returned(calls, returned) => self.returned(calls, returned).await,
                Heard::Landed(landed) => landed.err().map(|error| Left::Unheard(error.message)),
            };
            if let Some(left) = left {
                return left;
            }
        }
    }

    fn next(&mut self, context: &mut Context<'_>) -> Poll<Heard> {
        let landed = self
            .lands
            .as_mut()
            .map(|lands| lands.as_mut().poll(context));
        if let Some(Poll::Ready(landed)) = landed {
            self.lands = None;
            return Poll::Ready(Heard::Landed(landed));
        }
        let asked = self.asks.as_mut().map(|asks| asks.as_mut().poll(context));
        if let Some(Poll::Ready(asked)) = asked {
            self.asks = None;
            return Poll::Ready(asked);
        }
        for at in 0..self.waits.len() {
            if let Poll::Ready(heard) = self.waits[at].as_mut().poll(context) {
                drop(self.waits.swap_remove(at));
                return Poll::Ready(heard);
            }
        }
        Poll::Pending
    }

    fn waits_for_words(&mut self) {
        let (ctx, command) = (self.ctx.clone(), self.command);
        let past = self.lines.heard();
        self.waits.push(Box::pin(async move {
            Heard::Said(past, hosted::read(&ctx, command, past).await)
        }));
    }

    fn waits_for_an_ask(&mut self) {
        let (ctx, command) = (self.ctx.clone(), self.command);
        let held = self.calls.iter().map(|waited| waited.ask.clone()).collect();
        self.asks = Some(Box::pin(async move {
            Heard::Asked(hosted::next_ask(&ctx, command, held).await)
        }));
    }

    fn waits_for_returns(&mut self, height: u64) {
        let (ctx, id) = (self.ctx.clone(), self.id);
        let waited = self.calls.iter().map(|waited| &waited.call);
        let goes_on_without = self.talk.goes_on_without_these();
        let calls: Vec<String> = waited.chain(goes_on_without).cloned().collect();
        self.is_told_of_returns = !calls.is_empty();
        if calls.is_empty() {
            return;
        }
        self.waits.push(Box::pin(async move {
            let returned = hosted::returned(&ctx, height, id, calls.clone()).await;
            Heard::Returned(calls, returned)
        }));
    }

    /// Has the agent hide its steps where whoever manages it chose that by now, and where nobody can tell:
    /// what has left this computer is not taken back.
    fn heeds_the_choice(&mut self) {
        let chosen = HIDDEN.row_of(&self.ctx, &self.ctx.env().program, &self.agent);
        if chosen.unwrap_or(true) {
            self.talk.hides();
        }
    }

    fn says(&mut self, most: usize) -> Vec<acp::Event> {
        self.heeds_the_choice();
        let said = self.talk.answer.unsaid(most);
        let events = events(self.id, self.seq, &said);
        self.seq += events.len() as u64;
        events
    }

    fn lands_what_was_said(&mut self) {
        if self.lands.is_some() {
            return;
        }
        let events = self.says(MAX_PAGE as usize);
        if events.is_empty() {
            return;
        }
        let ctx = self.ctx.clone();
        self.lands = Some(Box::pin(async move {
            hosted::land(&ctx, &Op::Events(events)).await
        }));
    }

    /// Waits until what it said stands on the chain, but for no more events than that.
    async fn lands_all_but(&mut self, most: usize) -> Result<(), Error> {
        loop {
            if let Some(lands) = self.lands.take() {
                lands.await?;
            }
            self.heeds_the_choice();
            if self.talk.answer.how_many_unsaid() <= most {
                return Ok(());
            }
            self.lands_what_was_said();
        }
    }

    /// Has the agent stop where whoever asked for the turn has something for it that can't wait. That is
    /// asked before what it writes lands, since words somebody may be reading go on to their end, and once a
    /// block, which says the same however often it is asked.
    async fn stops_for_a_message(&mut self) -> Option<Left> {
        let has_worked = self.talk.answer.has_worked();
        let at = (self.ctx.env().height, has_worked);
        let is_asked = self.asked_at == Some(at);
        let may_stop = self.calls.is_empty() & self.talk.may_stop();
        if is_asked | !may_stop {
            return None;
        }
        self.asked_at = Some(at);
        if !hosted::is_interrupted(&self.ctx, self.id, has_worked).await {
            return None;
        }
        let steps = self.talk.stops();
        self.takes(steps).await
    }

    async fn takes(&mut self, steps: Vec<Step>) -> Option<Left> {
        for step in steps {
            match step {
                Step::Write(line) => {
                    let written = hosted::write(&self.ctx, self.command, &line).await;
                    if written.is_err() {
                        // it hears nothing more, and reading it says how it ended
                        let _ = hosted::stop(&self.ctx, self.command).await;
                    }
                }
                Step::Begins { session } => {
                    let name = self.name.clone();
                    let talk = acp::Talk { name, session };
                    let began = Op::Began { id: self.id, talk };
                    if let Err(refused) = hosted::land(&self.ctx, &began).await {
                        let failure = Failure::new(Class::Provider, refused.message);
                        return Some(Left::NotBegun(failure));
                    }
                    self.seq = 1;
                    // the one before may be of a call that was answered while no turn was open
                    self.waits_for_an_ask();
                }
                Step::Over(over) => return Some(Left::Over(over)),
            }
        }
        None
    }

    async fn said(&mut self, past: u64, said: Result<ApprovedSaid, Error>) -> Option<Left> {
        let bytes = match output(said) {
            Ok(bytes) => bytes,
            Err(why) => return Some(Left::Broken(why)),
        };
        self.heeds_the_choice();
        self.lines.hears(past, bytes);
        while let Some(said) = self.lines.next() {
            self.talk.hears_at(self.lines.begins());
            let told = match self.told(&said).await {
                Ok(told) => told,
                Err(why) => {
                    let failure = Failure::new(Class::Provider, why);
                    return Some(Left::Over(Over::Failed(failure)));
                }
            };
            let steps = self.talk.heard(&said, told);
            let left = self.takes(steps).await;
            let left = left.or_else(|| self.is_asking());
            if left.is_some() {
                return left;
            }
        }
        None
    }

    /// What the adapter says of a line before it is heard.
    async fn told(&self, said: &Value) -> Result<Told, String> {
        match (self.talk.asks(said), &self.adapter) {
            (None | Some(Asks::Opens(_)), None) | (None, Some(_)) => Ok(Told::Nothing),
            (Some(Asks::Opens(hello)), Some(adapter)) => adapter.opens(&self.ctx, hello).await,
            (Some(Asks::Calls(step)), Some(adapter)) => Ok(adapter.calls(&self.ctx, step).await),
            (Some(Asks::Calls(_)), None) => Ok(Told::Own),
        }
    }

    /// Hears what the command said before it asked, which may be on its way here still. Read from the last
    /// byte that was heard, it is answered at once.
    async fn hears_what_it_said_first(&mut self) -> Option<Left> {
        let past = self.lines.heard().saturating_sub(1);
        let said = hosted::read(&self.ctx, self.command, past).await;
        self.said(past, said).await
    }

    /// Whether a person's word is all it waits for. While a call runs, what comes of it is heard first.
    fn is_asking(&self) -> Option<Left> {
        let asks = self.calls.is_empty() & self.talk.question().is_some();
        asks.then_some(Left::Asking)
    }

    async fn asked(&mut self, asked: Result<Option<ApprovedAsk>, Error>) -> Option<Left> {
        let ApprovedAsk { ask, body } = match asked {
            Ok(Some(asked)) => asked,
            // it ended, which reading it says
            Ok(None) => return None,
            Err(error) => return Some(Left::Broken(error.message)),
        };
        let line = mcp::line_of(&body);
        let heard = line.map(|line| mcp::heard(&line, &self.tools));
        let answer = match heard {
            Some(mcp::Heard::Call { id, .. }) if self.talk.is_stopping() => {
                Ok(mcp::not_made(&id, STOPS_HERE))
            }
            Some(mcp::Heard::Call { id, name, input }) if self.talk.has_begun() => {
                let call = format!("{}-{ask}", self.id);
                self.calls.push(Waited {
                    ask,
                    id,
                    call: call.clone(),
                    tool: name.clone(),
                    input: input.clone(),
                    since: self.ctx.env().time,
                    at: self.ctx.env().height,
                });
                if let Some(left) = self.hears_what_it_said_first().await {
                    // the network was told of no such call, and whoever hears the command next says so
                    self.calls.retain(|waited| waited.call != call);
                    return Some(left);
                }
                self.talk.answer.call(call, name, &input);
                if !self.is_told_of_returns {
                    self.waits_for_returns(self.ctx.env().height);
                }
                self.waits_for_an_ask();
                return None;
            }
            Some(mcp::Heard::Call { id, .. }) => Ok(mcp::not_made(&id, staying::NOBODY_HEARS)),
            Some(mcp::Heard::Answer(answer)) => Ok(answer),
            Some(mcp::Heard::Nothing) => Ok(Value::Null),
            None => Err(mcp::COMMANDS_ALONE),
        };
        self.answers(ask, answer).await;
        self.waits_for_an_ask();
        None
    }

    /// Whether the command took the answer. Where it takes none it has ended, which reading it says.
    async fn answers(&self, ask: String, answer: Result<Value, &str>) -> bool {
        let answered = hosted::answer(&self.ctx, self.command, ask, answer).await;
        answered.is_ok()
    }

    async fn returned(
        &mut self,
        calls: Vec<String>,
        returned: Result<Vec<Option<Vec<BlobId>>>, Error>,
    ) -> Option<Left> {
        let returned = match returned {
            Ok(returned) => returned,
            Err(error) => return Some(Left::Broken(error.message)),
        };
        for (call, result) in calls.into_iter().zip(returned) {
            let at = self.calls.iter().position(|waited| waited.call == call);
            match (at, result) {
                (Some(at), Some(result)) => self.hands_over(at, result).await,
                (Some(at), None) => {
                    if self.is_let_go(at).await {
                        self.goes_on_without(at).await;
                    }
                }
                (None, Some(result)) => {
                    if let Some(left) = self.tells(&call, result).await {
                        return Some(left);
                    }
                }
                (None, None) => {}
            }
        }
        if let Some(left) = self.ends_its_rest().await {
            return Some(left);
        }
        self.waits_for_returns(self.ctx.env().height + 1);
        self.is_asking()
    }

    /// Ends the turn of an agent that rests once nothing it waits for is still to come here, or whoever
    /// asked for the turn would rather have it end.
    async fn ends_its_rest(&mut self) -> Option<Left> {
        if !self.talk.rests() {
            return None;
        }
        let still_waits = self.talk.goes_on_without_these().next().is_some();
        let may_end = !still_waits || hosted::is_enough(&self.ctx, self.id).await;
        let steps = match may_end {
            true => self.talk.ends(),
            false => Vec::new(),
        };
        self.takes(steps).await
    }

    /// Answers a call the command waits for with what came of it.
    async fn hands_over(&mut self, at: usize, result: Vec<BlobId>) {
        let read = self.read_result(result).await;
        let is_read = read.is_ok();
        let result = read.unwrap_or_else(|why| unread_result(&why));
        let waited = self.calls.remove(at);
        let answer = mcp::came_back(&waited.id, &result);
        let took_it = self.answers(waited.ask, Ok(answer)).await;
        if is_read & took_it {
            self.talk.answer.had(waited.call);
        }
    }

    async fn goes_on_without(&mut self, at: usize) {
        let waited = self.calls.remove(at);
        let answer = mcp::goes_on_under_way(&waited.id, &waited.call);
        self.answers(waited.ask, Ok(answer)).await;
        self.talk
            .goes_on_without(waited.call, waited.tool, &waited.input);
    }

    /// Writes to the agent what came of a call it goes on without. What it said meanwhile is heard first,
    /// since that says whether it may hear now. Where it may not, the next look finds the result again.
    async fn tells(&mut self, call: &str, result: Vec<BlobId>) -> Option<Left> {
        if !self.talk.may_hear(call) {
            return None;
        }
        let result = self.read_result(result).await;
        if let Some(left) = self.hears_what_it_said_first().await {
            return Some(left);
        }
        if !self.talk.may_hear(call) {
            return None;
        }
        let steps = self.talk.tells(call, result.ok());
        self.takes(steps).await
    }

    /// Whether the command waits no longer for a call: it is no quick one, and whoever asked for the turn
    /// said that it goes on without it, or it waited as long as it can. That is refused where the result
    /// came meanwhile, which the next look finds.
    async fn is_let_go(&self, at: usize) -> bool {
        let waited = &self.calls[at];
        let of_the_turn = (self.id, waited.call.clone());
        let is_said = UNDER_WAY.row_of(&self.ctx, &self.ctx.env().program, &of_the_turn);
        if is_said.unwrap_or(false) {
            let blocks = self.ctx.env().height.saturating_sub(waited.at);
            return blocks >= BLOCKS_A_QUICK_CALL_TAKES;
        }
        let since = self.ctx.env().time.saturating_sub(waited.since);
        if since < MILLISECONDS_A_CALL_IS_WAITED_FOR {
            return false;
        }
        let call = waited.call.clone();
        let under_way = Op::UnderWay { id: self.id, call };
        hosted::land(&self.ctx, &under_way).await.is_ok()
    }

    async fn read_result(&self, result: Vec<BlobId>) -> Result<UserBlock, String> {
        let bytes = hosted::blobs(&self.ctx, result).await;
        let bytes = bytes.map_err(|error| error.message)?;
        let block: UserBlock = serde_json::from_slice(&bytes)
            .map_err(|error| format!("what came back does not read: {error}"))?;
        let mut shown = Request {
            messages: vec![Message::User {
                blocks: vec![block],
            }],
            ..Request::default()
        };
        hosted::with_its_pictures(&self.ctx, &mut shown).await?;
        let blocks = match shown.messages.pop() {
            Some(Message::User { blocks }) => blocks,
            _ => Vec::new(),
        };
        let block = blocks.into_iter().next();
        block.ok_or_else(|| "nothing came back".to_owned())
    }

    /// Leaves the command standing, with its question on the chain. Where the question can't stand there
    /// the turn was taken back, and its command is to run no more.
    async fn asks_a_person(mut self) {
        self.talk.answer.close();
        let landed = self.lands_all_but(0).await;
        let question = self.talk.question();
        let kept = Kept {
            talk: self.talk,
            read: self.lines.read(),
        };
        let kept = serde_json::to_vec(&kept).expect("a talk is JSON");
        let asked = match (landed, question) {
            (Ok(()), Some(question)) => {
                let id = self.id;
                hosted::land(&self.ctx, &Op::Asks { id, question, kept }).await
            }
            (landed, _) => landed,
        };
        if let Err(refused) = asked {
            let _ = hosted::stop(&self.ctx, self.command).await;
            cut_off(&self.ctx, self.id, &refused.message, Stop::EndTurn).await;
        }
    }

    /// Says the end. Where that is refused the turn is over already.
    async fn ends(mut self, over: Over) -> Next {
        let (failure, forgets) = match over {
            Over::Said | Over::BrokeOff => {
                let stands_at = self.stands_at().filter(|_| over == Over::Said);
                self.says_the_end(stands_at).await;
                let adapter = self.adapter.as_ref();
                plan::tells(&self.ctx, &self.node, &self.approved, &self.talk, adapter).await;
                return Next::Over;
            }
            Over::Failed(failure) => (failure, None),
            Over::Gone => {
                let why = "the agent no longer has the session of this talk";
                (Failure::new(Class::Dropped, why), Some(self.name.clone()))
            }
        };
        if self.talk.has_stayed_open() && stops(&self.ctx, self.started_by).await.is_ok() {
            return Next::BeginsAnew;
        }
        self.stops().await;
        never_began(&self.ctx, self.id, failure, forgets).await;
        Next::Over
    }

    fn stands_at(&self) -> Option<StoodAt> {
        let (hello, opened) = self.talk.stands_by()?;
        Some(StoodAt {
            read: self.lines.read(),
            hello,
            opened,
            begun_with: self.begun_with.clone(),
            summed: self.talk.summed(),
        })
    }

    /// Says the end of an answer, and with `stands_at` that its command stays open from there. Where the
    /// chain takes that no more the command is stopped, as it is where the answer broke off.
    async fn says_the_end(&mut self, stands_at: Option<StoodAt>) {
        let an_end_carries = MAX_PAGE as usize;
        if stands_at.is_none() {
            self.stops().await;
        }
        if let Err(refused) = self.lands_all_but(an_end_carries).await {
            self.stops().await;
            return cut_off(&self.ctx, self.id, &refused.message, Stop::EndTurn).await;
        }
        let last = self.says(an_end_carries);
        let (id, events, answer) = (self.id, self.seq, answered());
        if let Some(stands_at) = stands_at {
            self.lets_its_calls_go().await;
            let stays_open = Op::StaysOpen {
                id,
                last: last.clone(),
                events,
                answer: answer.clone(),
                kept: serde_json::to_vec(&stands_at).expect("where it stands is JSON"),
            };
            if hosted::land(&self.ctx, &stays_open).await.is_ok() {
                return;
            }
            self.stops().await;
        }
        let forgets = None;
        let end = Op::End {
            id,
            last,
            events,
            answer,
            forgets,
        };
        let _ = hosted::land(&self.ctx, &end).await;
    }

    /// Tells the command that the calls it waits for still go on. What comes of them is told with the next
    /// turn, since nothing says that the agent had it.
    async fn lets_its_calls_go(&mut self) {
        for waited in std::mem::take(&mut self.calls) {
            let answer = mcp::goes_on_under_way(&waited.id, &waited.call);
            self.answers(waited.ask, Ok(answer)).await;
        }
    }
}

/// What the agent is told of a call that is over and whose result this computer can't read. harness tells
/// the result itself with the next turn, since nothing says that the agent had it.
fn unread_result(why: &str) -> UserBlock {
    failed(format!(
        "Don't make this call again: it is over. What came of it could not be read here ({why}), and comes with the next message."
    ))
}

fn failed(text: String) -> UserBlock {
    UserBlock::Result {
        call: String::new(),
        failed: true,
        content: vec![Shown::Text { text }],
    }
}

fn ended(exit_code: Option<i32>, signal: Option<i32>) -> String {
    let how = match (exit_code, signal) {
        (Some(code), _) => format!("exit code {code}"),
        (None, Some(signal)) => format!("signal {signal}"),
        (None, None) => "no exit code".to_owned(),
    };
    format!("the agent's command ended before it was done, with {how}")
}

fn unapproved(command: &str) -> Failure {
    let why = format!(
        "Nobody approved a command \"{command}\" for this program on that computer, or it was taken back. The computer's owner approves it with halo's ApproveCommand."
    );
    Failure::new(Class::Provider, why)
}

fn another(command: &str, had_a_file: bool, sha256: &[u8]) -> Failure {
    let sha256 = abi::hex(sha256);
    let why = match had_a_file {
        true => format!(
            "The file of the command \"{command}\" on that computer is not the one approved, as after an update of its own, so it doesn't start. It has the checksum {sha256}. Whoever approved it is asked once to approve it as it is now, which halo's ApproveCommand does."
        ),
        false => format!(
            "The command \"{command}\" on that computer was approved before its file was known, so it doesn't start yet. The file has the checksum {sha256}. Whoever approved it is asked once to approve that file, which halo's ApproveCommand does."
        ),
    };
    Failure::new(Class::Provider, why)
}
