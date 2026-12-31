//! Turns on a computer that is played: what an approved command writes and asks comes from a script, and
//! what lands on the chain is written down.
mod staying;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use abi::open::Open;
use abi::role::halo::http::Response;
use abi::role::halo::{
    ApprovedAsk, ApprovedSaid, ApprovedStart, BLOBS_READ, BlobsRead, Event, FOLLOW, FollowAsk,
    LAND, PLACEMENT, PROCESS, Placement, ProcessAsk, QUERY, QUERY_AT, QUERY_HERE, QueryAsk,
    QueryAt, QueryHere, Row, Rows, Started, Stopped,
};
use abi::{Blob, BlobId};
use acp::{
    ALLOWED, Adapter, Allowed, HIDDEN, HOMES, Handed, LastRead, Op, PLANS, PROGRAM, PageResponse,
    Query, Reply, SESSIONS, STAYING, STOPPING, Said, Session, Stage, StandsOpen, Stays, TOLD,
    TURNS, Told, Turn, UNDER_WAY,
};
use halo_queue::{Call, Come};
use halo_role::{ApprovedCommand, Command};
use identity_role::Reference;
use model_wire::{Class, Failure, Message, Request, Shown, Tool, UserBlock};
use pending_trait::Delivery;
use program::awaiting::Answer;
use program::{
    Awaiting, Called, Ctx, Env, Error, MockChain, MockHost, Program, QueryCtx, code, invalid,
};
use serde_json::{Value, json};
use store::Map;

use super::{
    A_SIGN_IN, GARDENER, Gardener, HEARS_PROMPTS, SUMS_USAGE, TELLS_WHEN_ASKED, a_week, told,
};
use crate::{AcpHalo, STAY_OPEN, TOLD_OR_TAKEN_BACK, WAITING, WHERE_THEY_RUN, WHO_WAITS, run};

const NODE: [u8; 32] = [7; 32];
/// The computer the agent stays on, which is another.
const ITS_HOME: [u8; 32] = [6; 32];
const TURN: u64 = 9;
const AGENT: u64 = 42;
const TALK: &str = "room/garden";
const REQUEST: BlobId = BlobId::Sha256([1; 32]);
const RESULT: BlobId = BlobId::Sha256([2; 32]);
const A_BLOCK: u64 = 1_000;
/// The block a turn's first call comes at.
const IT_ASKS_AT: u64 = 1;
const THEIR_CODE: BlobId = BlobId::Sha256([4; 32]);
const CODER: &str = "coder";
/// The name under which that command is started to ask about its plan.
const A_LOOK: &str = "left-636f646572";
/// An adapter that breaks at every question.
const BROKEN: &str = "harbor/acp-adapter-shed";

/// What the command does at a line written to it, or at an answer to what it asked.
enum Does {
    Says(Value),
    Logs(&'static str),
    Asks(&'static str, Value),
    Ends(i32),
}

type Script = Box<dyn FnMut(&Value) -> Vec<Does>>;

/// What the chain says where a computer asks whether the agent hides its steps.
#[derive(Clone, Copy)]
enum Hides {
    No,
    /// It does from this block on.
    From(u64),
    Unread,
}

/// The approved command, started under a name.
struct Process {
    name: String,
    output: Vec<u8>,
    ended: Option<Option<i32>>,
}

/// The row of the command that stands open for the talk, as acp keeps it by what lands.
type Stands = Rc<RefCell<Option<Stays>>>;

struct Desk {
    /// The turn that is handed to the computer.
    turn: u64,
    script: Script,
    /// All that were started here, each by its place.
    processes: Vec<Process>,
    stands: Stands,
    /// Whether the person allowed the agent every step ahead.
    allows_all: bool,
    /// Whether the agent may run by its command still.
    may_run: bool,
    /// Whether the chain hears that the talk is over right before the next turn begins.
    is_over_meanwhile: bool,
    asks: VecDeque<(String, Vec<u8>)>,
    landed: Vec<Op>,
    /// What the computer said of the plan, each time after the turn's end.
    of_the_plan: Vec<Op>,
    /// What stands of it on the chain before the turn.
    last_read: Option<LastRead>,
    landed_before_it_stopped: Option<usize>,
    /// The block a call's result is on the chain from.
    returns_at: Option<u64>,
    /// Whether the turn was told that it goes on without its call.
    goes_on_without: bool,
    hides: Hides,
    /// The block from which whoever asked for the turn would have it end.
    enough_at: Option<u64>,
    /// Whether they heard something for its agent that can't wait, and at each time they were asked, whether
    /// the agent had done something by then.
    interrupts: bool,
    asked_whether: Vec<bool>,
    /// What the command says by itself, each from a block on.
    later: Vec<(u64, Does)>,
    /// What the agent's settings name as the provider.
    named: &'static str,
    adapters: Vec<Adapter>,
    /// The waiting turns acp says this computer is to send `Take` for, and those it was asked about.
    takes: Vec<u64>,
    asked_of: Vec<u64>,
    /// What the computer asked to hear of besides.
    followed: Vec<FollowAsk>,
    /// Whether its computer came before it could be asked for another program's code.
    is_older: bool,
    blobs: BTreeMap<BlobId, Vec<u8>>,
}

fn request() -> Request {
    Request {
        model: "default".into(),
        max_tokens: 1000,
        tools: vec![Tool {
            name: "post".into(),
            description: "Writes in a room".into(),
            schema: json!({ "type": "object" }),
        }],
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text {
                text: "Which bed is dry?".into(),
            }],
        }],
        cache_key: Some(TALK.into()),
        ..Request::default()
    }
}

fn result() -> UserBlock {
    UserBlock::Result {
        call: "9-01".into(),
        failed: false,
        content: vec![Shown::Text {
            text: "posted".into(),
        }],
    }
}

impl Desk {
    fn with(script: impl FnMut(&Value) -> Vec<Does> + 'static) -> Desk {
        let json = |value: Value| serde_json::to_vec(&value).unwrap();
        Desk {
            turn: TURN,
            script: Box::new(script),
            processes: Vec::new(),
            stands: Stands::default(),
            allows_all: false,
            may_run: true,
            is_over_meanwhile: false,
            asks: VecDeque::new(),
            landed: Vec::new(),
            of_the_plan: Vec::new(),
            last_read: None,
            landed_before_it_stopped: None,
            returns_at: None,
            goes_on_without: false,
            hides: Hides::No,
            enough_at: None,
            interrupts: false,
            asked_whether: Vec::new(),
            later: Vec::new(),
            named: PROGRAM,
            adapters: vec![adapter(GARDENER, CODER)],
            takes: Vec::new(),
            asked_of: Vec::new(),
            followed: Vec::new(),
            is_older: false,
            blobs: BTreeMap::from([
                (REQUEST, json(json!(request()))),
                (RESULT, json(json!(result()))),
            ]),
        }
    }

    /// Has the command run under a name, and answers its number.
    fn runs(&mut self, name: impl ToString) -> u64 {
        let name = name.to_string();
        self.processes.push(Process {
            name,
            output: Vec::new(),
            ended: None,
        });
        self.processes.len() as u64
    }

    fn at(&mut self, id: u64) -> &mut Process {
        &mut self.processes[id as usize - 1]
    }

    /// The command of the talk that was started last, by its number.
    fn command(&self) -> u64 {
        let its = |process: &Process| process.name != A_LOOK;
        let last = self.processes.iter().rposition(its);
        last.expect("its command was started") as u64 + 1
    }

    fn started(&self, its: impl Fn(&str) -> bool) -> usize {
        let of_that_name = self.processes.iter();
        of_that_name.filter(|process| its(&process.name)).count()
    }

    /// How many were started for the plan alone.
    fn looks(&self) -> usize {
        self.started(|name| name == A_LOOK)
    }

    fn hears(&mut self, id: u64, line: &Value) {
        let does = (self.script)(line);
        self.does(id, does);
    }

    fn does(&mut self, id: u64, does: Vec<Does>) {
        for does in does {
            match does {
                Does::Says(line) => self.at(id).output.extend(format!("{line}\n").bytes()),
                Does::Logs(line) => self.at(id).output.extend(format!("{line}\n").bytes()),
                Does::Asks(token, line) => {
                    let body = json!({ "line": line.to_string() }).to_string();
                    self.asks.push_back((token.to_owned(), body.into_bytes()));
                }
                Does::Ends(code) => self.at(id).ended = Some(Some(code)),
            }
        }
    }

    fn process(&mut self, ask: ProcessAsk) -> Option<Vec<u8>> {
        let started = |id: u64| Started {
            id,
            pid: 1,
            log: None,
        };
        Some(match ask {
            ProcessAsk::StartApproved { name, command: _ } => {
                let is_a_look = name == A_LOOK;
                assert!(is_a_look | (name == self.turn.to_string()));
                let mut run = self.processes.iter().filter(|its| its.ended.is_none());
                let is_beside = run.any(|its| (its.name == A_LOOK) == is_a_look);
                assert!(
                    !is_beside,
                    "one look runs at a time, and one command of a talk"
                );
                abi::encode(&ApprovedStart::Started(started(self.runs(name))))
            }
            ProcessAsk::Held { name } => {
                let runs = |process: &Process| (process.name == name) & process.ended.is_none();
                let held = self.processes.iter().position(runs);
                abi::encode(&held.map(|place| started(place as u64 + 1)))
            }
            ProcessAsk::WriteApproved { id, bytes } => {
                self.hears(id, &serde_json::from_slice(&bytes).unwrap());
                abi::encode(&())
            }
            ProcessAsk::ReadApproved { id, from } => {
                let Process { output, ended, .. } = self.at(id);
                match (&output[from as usize..], *ended) {
                    ([], None) => return None,
                    ([], Some(exit_code)) => abi::encode(&ApprovedSaid::Ended {
                        exit_code,
                        signal: None,
                        stderr: b"what it logged".to_vec(),
                    }),
                    (more, _) => abi::encode(&ApprovedSaid::Output(more.to_vec())),
                }
            }
            ProcessAsk::HearApproved { id, held } => {
                let mut asks = self.asks.iter().filter(|(ask, _)| !held.contains(ask));
                let next = asks.next().cloned();
                let next = next.map(|(ask, body)| ApprovedAsk { ask, body });
                if next.is_none() & self.at(id).ended.is_none() {
                    return None;
                }
                abi::encode(&next)
            }
            ProcessAsk::AnswerApproved { id, ask, answer } => {
                self.asks.retain(|(asked, _)| *asked != ask);
                self.hears(id, &serde_json::from_slice(&answer).unwrap());
                abi::encode(&())
            }
            ProcessAsk::Stop { id } => {
                let landed = self.landed.len();
                let process = self.at(id);
                process.ended = process.ended.or(Some(None));
                if process.name != A_LOOK {
                    self.landed_before_it_stopped.get_or_insert(landed);
                }
                abi::encode(&None::<Stopped>)
            }
            other => panic!("a turn asks for no {other:?}"),
        })
    }

    /// Keeps the row of the command that stands open, as acp does when this lands.
    fn stands_as(&mut self, op: &Op) {
        let stood = self.stands.take();
        let stands = match (op, stood) {
            (Op::Began { id, .. }, stood) => {
                let turn = Some(*id);
                Some(stood.map_or_else(
                    || Stays {
                        started_by: *id,
                        command: CODER.to_owned(),
                        by: 4,
                        since: 1,
                        turn,
                        kept: Vec::new(),
                        is_over: false,
                        asked_by: "harness".into(),
                    },
                    |stood| Stays { turn, ..stood },
                ))
            }
            (Op::StaysOpen { kept, .. }, Some(stood)) => Some(Stays {
                turn: None,
                kept: kept.clone(),
                ..stood
            }),
            (Op::End { id, .. }, Some(stood)) if stood.turn == Some(*id) => None,
            (Op::Stopped { id }, Some(stood)) if stood.started_by == *id => None,
            (_, stood) => stood,
        };
        *self.stands.borrow_mut() = stands;
    }

    fn answers(&mut self, call: &Called, env: &mut Env) -> Option<Answer> {
        Some(Ok(match call.target.as_str() {
            PROCESS => self.process(abi::decode(&call.payload).unwrap())?,
            LAND => {
                let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                match abi::decode(&op).unwrap() {
                    left @ Op::Left { .. } => {
                        let last = self.landed.last();
                        let is_over = matches!(last, Some(Op::End { .. } | Op::StaysOpen { .. }));
                        assert!(is_over, "the answer waits for the plan");
                        self.of_the_plan.push(left);
                    }
                    Op::Began { .. } if std::mem::take(&mut self.is_over_meanwhile) => {
                        let mut stands = self.stands.borrow_mut();
                        stands.as_mut().expect("it stands open").is_over = true;
                        return Some(Err(invalid("that command is to stop")));
                    }
                    op => {
                        self.stands_as(&op);
                        self.landed.push(op);
                    }
                }
                Vec::new()
            }
            FOLLOW => {
                self.followed.push(abi::decode(&call.payload).unwrap());
                Vec::new()
            }
            PLACEMENT => abi::encode(&Placement {
                id: 1,
                node: NODE.to_vec(),
                program: PROGRAM.to_owned(),
                code: BlobId::Sha256([3; 32]),
                grants: Vec::new(),
                folder: None,
                by: 4,
                since: 1,
            }),
            BLOBS_READ => {
                let BlobsRead { ids } = abi::decode(&call.payload).unwrap();
                let blob = |id: &BlobId| {
                    let body = self.blobs.get(id)?.clone();
                    let kind = "part".to_owned();
                    Some(Blob { kind, body })
                };
                abi::encode(&ids.iter().map(blob).collect::<Vec<_>>())
            }
            QUERY => {
                let QueryAsk { program, query } = abi::decode(&call.payload).unwrap();
                if program != PROGRAM {
                    return Some(Ok(of_the_others(&program, &query)));
                }
                abi::encode(&match abi::decode(&query).unwrap() {
                    Query::Adapters { .. } => Reply::Adapters(PageResponse {
                        height: env.height,
                        items: self.adapters.iter().map(Open::of).collect(),
                        next: None,
                    }),
                    Query::Takes { node, ids } => {
                        assert_eq!(node, NODE);
                        self.asked_of.extend(&ids);
                        let takes = ids.into_iter().filter(|id| self.takes.contains(id));
                        Reply::Takes(takes.collect())
                    }
                    Query::Enough { id } => {
                        assert_eq!(id, self.turn);
                        Reply::Enough(self.enough_at.is_some_and(|at| at <= env.height))
                    }
                    Query::Interrupts { id, has_worked } => {
                        assert_eq!(id, self.turn);
                        self.asked_whether.push(has_worked);
                        Reply::Enough(self.interrupts)
                    }
                    Query::Open { node, .. } => {
                        assert_eq!(node, NODE);
                        Reply::Open(PageResponse {
                            height: env.height,
                            items: self.stands_open().iter().map(Open::of).collect(),
                            next: None,
                        })
                    }
                    other => panic!("a computer asks acp for no {other:?}"),
                })
            }
            QUERY_HERE if self.is_older => {
                let why = "a placed program's host serves no query.here";
                return Some(Err(Error::new(code::UNSUPPORTED, why)));
            }
            QUERY_HERE => {
                let QueryHere {
                    program,
                    code,
                    query,
                } = abi::decode(&call.payload).unwrap();
                assert_eq!(code, THEIR_CODE);
                if program == BROKEN {
                    return Some(Err(invalid("it trapped")));
                }
                let mut chain = MockChain::default();
                chain.seat::<Gardener>(GARDENER);
                return Some(chain.query_bytes(&program, &query));
            }
            QUERY_AT => {
                let QueryAt { height, query, .. } = abi::decode(&call.payload).unwrap();
                let Query::Returned { calls, .. } = abi::decode(&query).unwrap() else {
                    panic!("a turn asks acp what returned");
                };
                env.time += height.saturating_sub(env.height) * A_BLOCK;
                env.height = env.height.max(height);
                let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.later)
                    .into_iter()
                    .partition(|(at, _)| *at <= height);
                self.later = later;
                let now = now.into_iter().map(|(_, does)| does).collect();
                self.does(self.command(), now);
                let is_here = self.returns_at.is_some_and(|at| at <= height);
                let returned = is_here.then(|| vec![RESULT]);
                abi::encode(&Reply::Returned(vec![returned; calls.len()]))
            }
            other => panic!("a turn calls no {other}"),
        }))
    }

    fn stands_open(&self) -> Vec<StandsOpen> {
        let stands = self.stands.borrow();
        let open = stands.iter().map(|stays| StandsOpen {
            agent: AGENT,
            talk: TALK.to_owned(),
            command: stays.command.clone(),
            started_by: stays.started_by,
            since: stays.since,
            turn: stays.turn,
            goes_on: self.may_run,
        });
        open.collect()
    }

    fn plays(&mut self, session: Option<&str>) {
        let host = MockHost::placed();
        self.keeps(&host, session, None);
        let handed = (self.named.to_owned(), self.turn);
        let (ran, _) =
            host.run_placed_as_answers_come::<Runs>(&handed, |call, env| self.answers(call, env));
        ran.unwrap();
    }

    /// The next turn of the talk, by which nothing has landed yet.
    fn plays_the_next(&mut self) {
        self.turn += 1;
        self.landed.clear();
        self.landed_before_it_stopped = None;
        self.plays(Some("s-1"));
    }

    /// The computer hears that the command of the talk waits for a turn, and answers it until it ends or a
    /// turn goes on in it.
    fn listens(&mut self) {
        self.landed.clear();
        let row = STAYING.key(&(NODE.to_vec(), AGENT, TALK.to_owned()));
        let host = MockHost::placed();
        self.keeps(&host, Some("s-1"), None);
        self.follows(&host, STAY_OPEN, row);
    }

    /// The computer hears that the turn's person answered.
    fn is_told(&mut self, yes: bool, kept: Vec<u8>) {
        let told = TOLD.key(&(NODE.to_vec(), self.turn));
        self.hears_of(told, Some(Stage::Told { yes, kept }));
    }

    /// The computer hears of a row of acp's own, with the turn at that stage.
    fn hears_of(&mut self, row: Vec<u8>, stage: Option<Stage>) {
        let host = MockHost::placed();
        self.keeps(&host, None, stage);
        self.follows(&host, TOLD_OR_TAKEN_BACK, row);
    }

    /// The computer hears of a row it follows, with these turns not begun and another that has.
    fn hears_with(&mut self, waiting: &[u64], follow: u32, row: Vec<u8>) {
        self.follows(&self.waited_for(waiting), follow, row);
    }

    /// The computer hears that a question it follows may be answered otherwise now.
    fn hears_an_answer(&mut self, waiting: &[u64], question: u32) {
        self.runs_at(
            &self.waited_for(waiting),
            &followed_trait::mock::moved(question),
        );
    }

    /// The questions to a program whose answers the computer follows.
    fn asks_on(&self, program: &str) -> Vec<Vec<u8>> {
        let of_it = self.followed.iter().filter(|ask| ask.program == program);
        of_it.flat_map(|ask| ask.prefixes.clone()).collect()
    }

    fn follows(&mut self, host: &MockHost, follow: u32, row: Vec<u8>) {
        let changed = Event::Changed {
            id: follow,
            since: 10,
            height: 11,
            writes: vec![(row, Some(Vec::new()))],
        };
        self.runs_at(host, &changed);
    }

    fn runs_at(&mut self, host: &MockHost, event: &Event) {
        let (ran, _) =
            host.run_placed_as_answers_come::<AcpHalo>(event, |call, env| self.answers(call, env));
        ran.unwrap();
    }

    fn call(&self) -> Call {
        call(self.named, self.turn)
    }

    /// The rows acp has with these turns not begun and another that has.
    fn waited_for(&self, waiting: &[u64]) -> MockHost {
        let host = MockHost::placed();
        let waiting = waiting.iter().map(|id| at_stage(*id, Stage::Handed));
        let begun = at_stage(TURN, Stage::Begun);
        let home = (HOMES.key(&AGENT), abi::encode(&ITS_HOME.to_vec()));
        let rows = waiting.chain([begun, home]).collect();
        reads(&host, rows, Hides::No, self.stands.clone());
        host
    }

    /// The rows acp has of the turn, with what was said of it on the chain.
    fn keeps(&self, host: &MockHost, session: Option<&str>, stage: Option<Stage>) {
        let session = session.map(|session| Session {
            session: session.into(),
            node: NODE.to_vec(),
            command: CODER.into(),
        });
        let talk = SESSIONS.key(&(AGENT, TALK.to_owned()));
        let sessions = session.map(|session| (talk, abi::encode(&session)));
        let on_the_chain = self.events().len() as u64;
        let stream = abi::encode(&(on_the_chain, 0_u64, None::<u8>));
        let stream = (STREAMS.key(&self.turn), stream);
        let held = (CALLS.key(&self.turn), abi::encode(&(self.call(), 1_u64)));
        let turn = stage.map(|stage| at_stage(self.turn, stage));
        let its_call = UNDER_WAY.key(&(self.turn, format!("{}-01", self.turn)));
        let under_way = self.goes_on_without.then(|| (its_call, abi::encode(&())));
        let of_the_command = PLANS.key(&(NODE.to_vec(), CODER.to_owned()));
        let last_read = self.last_read.as_ref();
        let last_read = last_read.map(|last| (of_the_command, abi::encode(last)));
        let allowed = self.allows_all.then(|| {
            let of_the_agent = ALLOWED.key(&(AGENT, NODE.to_vec(), CODER.to_owned()));
            (of_the_agent, abi::encode(&Allowed::of(&approved())))
        });
        let of_acp = sessions.into_iter().chain(turn).chain(under_way);
        let of_acp = of_acp.chain(last_read).chain(allowed);
        let of_acp = of_acp.chain([stream, held]).collect();
        reads(host, of_acp, self.hides, self.stands.clone());
    }

    /// Whether these words stand in anything the computer sent.
    fn has_sent(&self, words: &str) -> bool {
        let sent = abi::encode(&[&self.landed, &self.of_the_plan]);
        String::from_utf8_lossy(&sent).contains(words)
    }

    /// How the turn ended, with its command stopped right before.
    fn end(&self) -> (Response, Option<String>) {
        let Some(Op::End {
            answer, forgets, ..
        }) = self.landed.last()
        else {
            panic!("the turn ends: {:?}", self.landed);
        };
        match self.landed_before_it_stopped {
            Some(before) => assert_eq!(before, self.landed.len() - 1),
            None => assert_eq!(self.started(|name| name != A_LOOK), 0, "it runs on"),
        }
        (abi::decode(answer).unwrap(), forgets.clone())
    }

    /// The turn is answered, and its command runs on for the next.
    fn has_answered(&self) {
        let Some(Op::StaysOpen { answer, .. }) = self.landed.last() else {
            panic!("the turn is over: {:?}", self.landed);
        };
        let answer: Response = abi::decode(answer).unwrap();
        assert_eq!(answer.status, 200);
        assert_eq!(self.landed_before_it_stopped, None);
        let command = &self.processes[self.command() as usize - 1];
        assert_eq!(command.ended, None);
    }

    fn failure(&self) -> Failure {
        let (response, _) = self.end();
        assert_eq!(response.status, 502);
        serde_json::from_slice(&response.body).unwrap()
    }

    /// What reached the chain, each event at the place after the last.
    fn events(&self) -> Vec<acp::Event> {
        let mut events = Vec::new();
        for op in &self.landed {
            match op {
                Op::Began { .. } => events.push(acp::begins(self.turn)),
                Op::Events(said)
                | Op::End { last: said, .. }
                | Op::StaysOpen { last: said, .. } => events.extend(said.clone()),
                _ => {}
            }
        }
        for (place, event) in events.iter().enumerate() {
            assert_eq!((event.id, event.seq), (self.turn, place as u64));
        }
        let last = self.landed.last();
        if let Some(Op::End { events: count, .. } | Op::StaysOpen { events: count, .. }) = last {
            assert_eq!(*count, events.len() as u64);
        }
        events
    }

    /// How many tokens the newest turn read by its last event.
    fn read_tokens(&self) -> u64 {
        let last = self.events().pop().expect("it says something");
        let data = model_wire::event_data(&last.data).unwrap();
        match serde_json::from_str(&data).unwrap() {
            model_wire::Event::Over(over) => over.usage.input,
            other => panic!("the last event ends the turn, not {other:?}"),
        }
    }

    fn said(&self) -> Vec<String> {
        let read = self.events().into_iter().map(|event| {
            let data = model_wire::event_data(&event.data).unwrap();
            serde_json::from_str(&data).unwrap()
        });
        told(&read.collect::<Vec<_>>())
    }
}

/// An adapter that is on, and knows the agent a file of this name starts.
fn adapter(program: &str, file: &str) -> Adapter {
    Adapter {
        program: program.to_owned(),
        code: Some(THEIR_CODE),
        product: None,
        name: None,
        maker: None,
        terms: None,
        tried: None,
        files: vec![file.to_owned()],
        sign_ins: vec![A_SIGN_IN.into()],
        off: None,
    }
}

fn call(named: &str, id: u64) -> Call {
    let handed = Handed {
        agent: AGENT,
        provider: named.to_owned(),
        command: CODER.into(),
        by: 4,
        questions_allowed: false,
        body: vec![REQUEST],
    };
    Call {
        id,
        requester: "harness".into(),
        ask: abi::encode(&handed),
        node: NODE.to_vec(),
        delivery: Delivery::Whole,
        assigned: 1,
    }
}

/// The turn as it is handed to the computer, of an agent whose settings name this provider.
struct Runs;

impl Program for Runs {
    const NAME: &'static str = PROGRAM;
    type Op = (String, u64);
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Runs {
    async fn execute(ctx: Ctx, (named, id): (String, u64)) -> Result<(), Error> {
        run::handed(&ctx, &NODE, &call(&named, id)).await;
        Ok(())
    }
}

/// The turn as the program finds it where it was started again in the middle of it.
struct Restarts;

impl Program for Restarts {
    const NAME: &'static str = PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Restarts {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        crate::turn(&ctx, &NODE, call(PROGRAM, TURN), Come::Left).await;
        Ok(())
    }
}

/// How far each answer is, as halo-queue keeps it: how many of its events the chain has.
const STREAMS: Map<u64, (u64, u64, Option<u8>)> = Map::new("queue/stream/");
/// The calls it holds, each with the ticket its caller waits on.
const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");

fn at_stage(id: u64, stage: Stage) -> (Vec<u8>, Vec<u8>) {
    let agent = AGENT;
    (TURNS.key(&id), abi::encode(&Turn { agent, stage }))
}

/// What the programs beside acp answer: the command approved here, and nothing of note to a question that
/// is followed.
fn of_the_others(program: &str, query: &[u8]) -> Vec<u8> {
    if let Some(roster) = followed(program, query) {
        return roster;
    }
    assert_eq!(program, abi::role::HALO);
    let asked: halo_role::Query = abi::decode(query).unwrap();
    assert_eq!(asked, halo_role::commands_asked(PROGRAM, &NODE, ""));
    abi::encode(&halo_role::Reply::Commands {
        height: 1,
        commands: vec![Open::of(&approved())],
        next: None,
    })
}

fn approved() -> ApprovedCommand {
    ApprovedCommand {
        program: PROGRAM.to_owned(),
        name: CODER.to_owned(),
        command: Command {
            file: "/home/ada/.local/bin/coder".into(),
            words: vec!["acp".into()],
            parts: None,
            sha256: Some([9; 32]),
            folder: "/home/ada/garden".into(),
            connect: vec![53, 443],
        },
        by: 4,
        at: 1,
        reaches: halo_role::Later(None),
    }
}

fn followed(program: &str, query: &[u8]) -> Option<Vec<u8>> {
    if program == abi::role::PROGRAMS {
        return followed_trait::mock::roster(program, query, &MockHost::roles());
    }
    followed_trait::mock::answered(program, query, |_| {
        Ok(match program {
            abi::role::IDENTITY => abi::encode(&identity_role::Reply::Known(vec![None])),
            _ => abi::encode(&halo_role::Reply::Commands {
                height: 1,
                commands: Vec::new(),
                next: None,
            }),
        })
    })
}

fn reads(host: &MockHost, rows: Vec<(Vec<u8>, Vec<u8>)>, hides: Hides, stands: Stands) {
    let hidden = (HIDDEN.key(&AGENT), abi::encode(&()));
    let answers: program::Sibling = Box::new(move |env, request| {
        let scan: abi::Scan = abi::decode(request).map_err(program::kernel::error_from)?;
        let is_hidden = match hides {
            Hides::Unread if scan.admits(&hidden.0) => {
                return Err(invalid("a row that doesn't read"));
            }
            Hides::From(block) => block <= env.height,
            Hides::No | Hides::Unread => false,
        };
        let of_the_talk = || STAYING.key(&(NODE.to_vec(), AGENT, TALK.to_owned()));
        let stands = stands.borrow();
        let stands = stands
            .as_ref()
            .map(|stays| (of_the_talk(), abi::encode(stays)));
        let rows = rows
            .iter()
            .chain(is_hidden.then_some(&hidden))
            .chain(&stands);
        let admitted = rows.filter(|(key, _)| scan.admits(key));
        let rows = admitted.cloned().map(|(key, value)| Row { key, value });
        let rows = rows.collect();
        Ok(abi::encode(&Rows { rows, next: None }))
    });
    host.borrow_mut()
        .siblings
        .insert(PROGRAM.to_owned(), answers);
}

fn answer(line: &Value, result: Value) -> Does {
    Does::Says(json!({ "jsonrpc": "2.0", "id": line["id"], "result": result }))
}

fn update(update: Value) -> Does {
    let params = json!({ "sessionId": "s-1", "update": update });
    Does::Says(json!({ "jsonrpc": "2.0", "method": "session/update", "params": params }))
}

fn words(text: &str) -> Does {
    let content = json!({ "type": "text", "text": text });
    update(json!({ "sessionUpdate": "agent_message_chunk", "content": content }))
}

/// An agent that opens a session, and what it does from the messages on.
fn gardener(works: impl FnMut(&Value) -> Vec<Does> + 'static) -> Desk {
    named("Gardener", works)
}

fn named(name: &'static str, works: impl FnMut(&Value) -> Vec<Does> + 'static) -> Desk {
    says_of_itself(json!({ "agentInfo": { "name": name } }), works)
}

/// An agent that says this of itself beside what each does, with the `quota` it can or none.
fn says_of_itself(its: Value, mut works: impl FnMut(&Value) -> Vec<Does> + 'static) -> Desk {
    Desk::with(move |line| match line["method"].as_str() {
        Some("initialize") => {
            let mut can = json!({ "sessionCapabilities": { "resume": {} }, "loadSession": true });
            can["quota"] = its["quota"].clone();
            let mut agent = its.clone();
            agent["protocolVersion"] = json!(1);
            agent["agentCapabilities"] = can;
            vec![
                Does::Logs("[log] a line that is no JSON"),
                answer(line, agent),
            ]
        }
        Some("session/new" | "session/resume") => {
            vec![answer(line, json!({ "sessionId": "s-1" }))]
        }
        _ => works(line),
    })
}

fn thinks(text: &str) -> Does {
    let content = json!({ "type": "text", "text": text });
    update(json!({ "sessionUpdate": "agent_thought_chunk", "content": content }))
}

fn searches(id: &str, title: &str) -> Does {
    let kind = "tool_call";
    update(json!({ "sessionUpdate": kind, "toolCallId": id, "kind": "search", "title": title }))
}

fn over(prompt: &Value) -> Does {
    answer(prompt, json!({ "stopReason": "end_turn" }))
}

fn asks(id: &str, title: &str) -> Does {
    let options = json!([
        { "optionId": "allow", "kind": "allow_once" },
        { "optionId": "deny", "kind": "reject_once" },
    ]);
    let step = json!({ "title": title, "kind": "execute" });
    let params = json!({ "sessionId": "s-1", "toolCall": step, "options": options });
    let method = "session/request_permission";
    Does::Says(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
}

fn asks_for_a_post() -> Does {
    let params = json!({ "name": "post", "arguments": {} });
    let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    Does::Asks("01", call)
}

#[test]
fn a_turn_begins_on_the_chain_before_the_command_is_told_it_and_leaves_that_running_at_its_end() {
    let mut desk = gardener(|line| vec![words("Bed 3"), words(" is dry."), over(line)]);
    desk.plays(None);
    let talk = acp::Talk {
        name: TALK.into(),
        session: "s-1".into(),
    };
    assert_eq!(desk.landed[0], Op::Began { id: TURN, talk });
    desk.has_answered();
    assert_eq!(
        desk.said(),
        ["begins", "words: Bed 3 is dry.", "over: EndTurn"]
    );
}

#[test]
fn a_call_of_a_tool_waits_for_its_result_and_the_command_works_on_with_it() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            let params = json!({ "name": "post", "arguments": { "text": "Bed 3 is dry." } });
            let call =
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
            return vec![words("I tell them."), Does::Asks("01", call)];
        }
        let came = line["answered"]["result"]["content"][0]["text"].clone();
        assert_eq!(came, "posted");
        vec![words("Told."), over(&prompt)]
    });
    desk.returns_at = Some(12);
    desk.plays(None);
    assert_eq!(
        desk.said(),
        [
            "begins",
            "words: I tell them.",
            r#"call post: {"text":"Bed 3 is dry."}"#,
            "had 9-01",
            "words: Told.",
            "over: EndTurn",
        ]
    );
    let lets_go = |op: &Op| matches!(op, Op::UnderWay { .. });
    assert!(!desk.landed.iter().any(lets_go));
}

fn asks_about_a_post() -> Does {
    let input = json!({ "of": "ducktape", "tool": "post", "with": {} });
    let options = json!([{ "optionId": "allow", "kind": "allow_once" }]);
    let step = json!({ "toolCallId": "c-1", "title": "Tool post", "rawInput": input });
    let params = json!({ "sessionId": "s-1", "toolCall": step, "options": options });
    let method = "session/request_permission";
    Does::Says(json!({ "jsonrpc": "2.0", "id": "1", "method": method, "params": params }))
}

fn asks_about_a_post_and_ends() -> impl FnMut(&Value) -> Vec<Does> {
    let mut prompt = Value::Null;
    move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            let key = format!("My key is {A_SIGN_IN}1a2b3c4d5e6f7a8b9c0d now");
            return vec![words(&key), asks_about_a_post()];
        }
        assert_eq!(line["result"]["outcome"]["optionId"], "allow");
        vec![over(&prompt)]
    }
}

#[test]
fn the_program_that_knows_the_commands_file_is_asked_of_its_agent_and_no_other() {
    let mut desk = gardener(asks_about_a_post_and_ends());
    desk.adapters = vec![adapter(BROKEN, "shed"), adapter(GARDENER, CODER)];
    desk.plays(None);
    let said = "words: My key is (a sign-in, taken out) now";
    assert_eq!(desk.said(), ["begins", said, "over: EndTurn"]);
}

#[test]
fn an_agent_no_program_knows_has_each_question_put_to_a_person() {
    let mut desk = named("Stranger", asks_about_a_post_and_ends());
    desk.plays(None);
    let Some(Op::Asks { question, .. }) = desk.landed.last() else {
        panic!("it asks a person: {:?}", desk.landed);
    };
    assert_eq!(question.title, "Tool post");
}

/// Why a turn that could not run never began.
fn why_not(named: &'static str, adapters: Vec<Adapter>) -> String {
    let mut desk = self::named("Stranger", |line| vec![over(line)]);
    desk.named = named;
    desk.adapters = adapters;
    desk.plays(None);
    let failure = desk.failure();
    assert_eq!(failure.class, Class::Provider);
    assert_eq!(desk.landed.len(), 1);
    failure.message
}

#[test]
fn a_turn_does_not_begin_where_the_program_that_knows_its_agent_breaks() {
    let why = why_not(PROGRAM, vec![adapter(BROKEN, CODER)]);
    assert!(why.starts_with(BROKEN), "{why}");
    assert!(why.contains("it trapped"), "{why}");
}

#[test]
fn an_agent_whose_settings_name_its_product_runs_as_nothing_else() {
    let another = why_not(GARDENER, vec![adapter(GARDENER, CODER)]);
    assert!(another.contains("is not the agent"), "{another}");
    let file = why_not(GARDENER, vec![adapter(GARDENER, "gardener")]);
    assert!(file.contains("starts another agent"), "{file}");
    let off = Adapter {
        code: None,
        off: Some("an owner turned it off".into()),
        ..adapter(GARDENER, CODER)
    };
    assert_eq!(why_not(GARDENER, vec![off]), "an owner turned it off");
    let gone = why_not(GARDENER, Vec::new());
    assert!(gone.contains("no adapter on this network"), "{gone}");
}

#[test]
fn a_computer_takes_the_waiting_turns_a_command_approved_on_it_fits() {
    let mut desk = gardener(|_| Vec::new());
    desk.takes = vec![4, 6];
    desk.hears_an_answer(&[4, 5, 6], WHERE_THEY_RUN);
    assert_eq!(desk.asked_of, [4, 5, 6]);
    assert_eq!(desk.landed, [Op::Take { id: 4 }, Op::Take { id: 6 }]);
}

#[test]
fn a_computer_hears_of_what_a_turn_that_has_not_begun_rests_on_where_its_agent_stays_too() {
    let mut desk = gardener(|_| Vec::new());
    desk.hears_with(&[], WAITING, TURNS.key(&TURN));
    assert_eq!(desk.followed, [], "one that has begun rests on nothing");
    desk.hears_with(&[5], WAITING, TURNS.key(&5_u64));
    let there = [ITS_HOME, NODE].map(|node| {
        [
            halo_role::standing_asked(PROGRAM, &node),
            halo_role::commands_asked(PROGRAM, &node, ""),
        ]
    });
    let mut there: Vec<Vec<u8>> = there.iter().flatten().map(abi::encode).collect();
    there.sort();
    assert_eq!(desk.asks_on(abi::role::HALO), there);
}

#[test]
fn a_computer_looks_at_a_turn_that_is_asked_for_and_at_no_other() {
    let mut desk = gardener(|_| Vec::new());
    desk.takes = vec![4, 6];
    desk.hears_with(&[4, 5, 6], WAITING, TURNS.key(&6_u64));
    assert_eq!(desk.asked_of, [6]);
    assert_eq!(desk.landed, [Op::Take { id: 6 }]);
    desk.hears_with(&[4, 5, 6], WAITING, TURNS.key(&TURN));
    assert_eq!(desk.asked_of, [6], "that one has begun");
}

#[test]
fn a_computer_looks_again_once_something_else_is_known_of_an_agent_whose_turn_has_not_begun() {
    let mut desk = gardener(|_| Vec::new());
    desk.hears_with(&[4, 5], WAITING, TURNS.key(&5_u64));
    let who = identity_role::Query::Who {
        are: vec![Reference::Account(AGENT)],
    };
    assert_eq!(desk.asks_on(abi::role::IDENTITY), [abi::encode(&who)]);
    desk.asked_of.clear();
    desk.takes = vec![4, 5];
    desk.hears_an_answer(&[4, 5], WHO_WAITS);
    assert_eq!(desk.asked_of, [4, 5]);
    assert_eq!(desk.landed, [Op::Take { id: 4 }, Op::Take { id: 5 }]);
}

#[test]
fn a_computer_that_runs_no_adapter_yet_is_said_to_need_a_newer_ducktape() {
    let mut desk = gardener(|line| vec![over(line)]);
    desk.is_older = true;
    desk.plays(None);
    let said = desk.failure().message;
    assert!(said.contains("a newer ducktape there"), "{said}");
    assert!(!said.contains("Adapt"), "{said}");
}

#[test]
fn a_call_that_takes_longer_than_the_command_waits_is_answered_as_going_on() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            return vec![asks_for_a_post()];
        }
        let came = line["answered"]["result"]["content"][0]["text"].as_str();
        assert!(came.unwrap().contains("not done yet"));
        vec![words("It goes on."), over(&prompt)]
    });
    desk.enough_at = Some(60);
    desk.plays(None);
    let call = format!("{TURN}-01");
    let under_way = Op::UnderWay { id: TURN, call };
    assert!(desk.landed.contains(&under_way));
    desk.has_answered();
    let said = desk.said();
    assert!(!said.contains(&"had 9-01".to_owned()), "{said:?}");
}

/// An agent that can be steered, which is told that its call goes on, says this then, and ends its turn
/// once it hears what came of the call.
fn is_steered(meanwhile: impl Fn() -> Vec<Does> + 'static) -> Desk {
    let steers = json!({ "steering": { "supported": true } });
    let its = json!({ "agentInfo": { "name": "Stranger" }, "_meta": steers });
    let mut prompt = Value::Null;
    says_of_itself(its, move |line| match line["method"].as_str() {
        Some("session/prompt") => {
            prompt = line.clone();
            vec![asks_for_a_post()]
        }
        Some("_session/steering") => {
            let told = &line["params"]["prompt"];
            let of = "Result of tool call 9-01 (post), which asked {}:\n\n";
            assert_eq!(
                (&told[0]["text"], &told[1]["text"]),
                (&json!(of), &json!("posted"))
            );
            let took_it_in = answer(line, json!({ "outcome": "injected" }));
            vec![took_it_in, words("Told."), over(&prompt)]
        }
        _ if line["answered"].is_object() => {
            let came = line["answered"]["result"]["content"][0]["text"].as_str();
            assert!(came.unwrap().contains("not done yet"));
            meanwhile()
        }
        _ => Vec::new(),
    })
}

fn looks(id: &str) -> Does {
    update(json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "beds.md" }))
}

const LOOKS: &str = r#"step other: {"title":"beds.md"}"#;
const HAS_LOOKED: &str = r#"done: {"status":"failed","tool_use_id":"s1","type":"step_result"}"#;

#[test]
fn a_slow_call_the_turn_goes_on_without_is_answered_so_soon_and_its_result_told_while_it_works() {
    let mut desk = is_steered(|| vec![looks("s1")]);
    desk.goes_on_without = true;
    desk.returns_at = Some(IT_ASKS_AT + 4);
    desk.plays(None);
    desk.has_answered();
    let waited = |op: &Op| matches!(op, Op::UnderWay { .. });
    assert!(!desk.landed.iter().any(waited), "it waited no 45 seconds");
    assert_eq!(
        desk.said(),
        [
            "begins",
            "call post: {}",
            "under way 9-01",
            LOOKS,
            "words: Told.",
            "had 9-01",
            HAS_LOOKED,
            "over: EndTurn",
        ]
    );
}

#[test]
fn a_quick_call_is_answered_with_its_result_though_the_turn_may_go_on_without_it() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            return vec![asks_for_a_post()];
        }
        assert_eq!(line["answered"]["result"]["content"][0]["text"], "posted");
        vec![over(&prompt)]
    });
    desk.goes_on_without = true;
    desk.returns_at = Some(IT_ASKS_AT + 3);
    desk.plays(None);
    assert_eq!(
        desk.said(),
        ["begins", "call post: {}", "had 9-01", "over: EndTurn"]
    );
}

#[test]
fn a_result_that_comes_while_the_agent_writes_is_told_once_it_goes_on_to_a_step() {
    let mut desk = is_steered(|| vec![words("I look on.")]);
    desk.returns_at = Some(60);
    desk.later = vec![(70, looks("s1"))];
    desk.plays(None);
    assert_eq!(
        desk.said(),
        [
            "begins",
            "call post: {}",
            "under way 9-01",
            "words: I look on.",
            LOOKS,
            "words: Told.",
            "had 9-01",
            HAS_LOOKED,
            "over: EndTurn",
        ]
    );
}

#[test]
fn a_result_is_told_to_an_agent_that_waited_for_a_person_once_they_answered() {
    let mut desk = is_steered(|| vec![asks("1", "rm beds.md")]);
    desk.goes_on_without = true;
    desk.returns_at = Some(14);
    desk.plays(None);
    let Some(Op::Asks { kept, .. }) = desk.landed.last().cloned() else {
        panic!("it asks a person: {:?}", desk.landed);
    };
    desk.is_told(true, kept);
    desk.has_answered();
    let said = desk.said();
    assert_eq!(said[3..], ["words: Told.", "had 9-01", "over: EndTurn"]);
}

#[test]
fn an_agent_that_takes_a_further_prompt_is_told_a_result_by_one_and_its_turn_goes_on() {
    let its = json!({ "agentInfo": { "name": "Gardener", "version": HEARS_PROMPTS } });
    let mut prompt = Value::Null;
    let mut desk = says_of_itself(its, move |line| match line["method"].as_str() {
        Some("session/prompt") if prompt.is_null() => {
            prompt = line.clone();
            vec![asks_for_a_post()]
        }
        Some("session/prompt") => {
            assert_eq!(line["params"]["prompt"][1]["text"], "posted");
            vec![over(&prompt), words("Told."), over(line)]
        }
        _ => vec![looks("s1")],
    });
    desk.goes_on_without = true;
    desk.returns_at = Some(14);
    desk.plays(None);
    let said = desk.said();
    let after = [
        LOOKS,
        "words: Told.",
        "had 9-01",
        HAS_LOOKED,
        "over: EndTurn",
    ];
    assert_eq!(said[3..], after);
}

/// An agent that is told that its call goes on, has nothing left to say then, and says this once it is
/// told more by a prompt of its own.
fn rests_until_it_is_told(its: Value) -> Desk {
    let mut prompt = Value::Null;
    let mut desk = says_of_itself(its, move |line| match line["method"].as_str() {
        Some("session/prompt") if prompt.is_null() => {
            prompt = line.clone();
            vec![asks_for_a_post()]
        }
        Some("session/prompt") => {
            assert_eq!(line["params"]["prompt"][1]["text"], "posted");
            vec![words("Told."), over(line)]
        }
        Some(other) => panic!("one that rests is told by a prompt, not {other}"),
        None => vec![words("I wait."), over(&prompt)],
    });
    desk.goes_on_without = true;
    desk
}

#[test]
fn an_agent_with_nothing_left_to_say_is_told_what_its_call_brings_in_the_turn_that_made_it() {
    let steers = json!({ "steering": { "supported": true } });
    for its in [
        json!({ "agentInfo": { "name": "Gardener" } }),
        json!({ "agentInfo": { "name": "Stranger" }, "_meta": steers }),
    ] {
        let mut desk = rests_until_it_is_told(its);
        desk.returns_at = Some(30);
        desk.plays(None);
        desk.has_answered();
        assert_eq!(
            desk.said(),
            [
                "begins",
                "call post: {}",
                "under way 9-01",
                "words: I wait.",
                "words: \n\nTold.",
                "had 9-01",
                "over: EndTurn",
            ]
        );
    }
}

#[test]
fn a_turn_that_only_waits_for_a_call_ends_once_its_asker_has_had_enough() {
    let mut desk = rests_until_it_is_told(json!({ "agentInfo": { "name": "Gardener" } }));
    desk.enough_at = Some(20);
    desk.plays(None);
    desk.has_answered();
    let said = desk.said();
    assert_eq!(
        said[2..],
        ["under way 9-01", "words: I wait.", "over: EndTurn"]
    );
}

fn has_looked(id: &str) -> Does {
    let kind = "tool_call_update";
    update(json!({ "sessionUpdate": kind, "toolCallId": id, "status": "completed" }))
}

/// An agent that does this once it is told its messages, and this once it is asked to stop, which it then
/// says it did and how much it used until then.
fn stops(
    works: impl Fn() -> Vec<Does> + 'static,
    as_it_stops: impl Fn() -> Vec<Does> + 'static,
) -> Desk {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| match line["method"].as_str() {
        Some("session/prompt") => {
            prompt = line.clone();
            works()
        }
        Some("session/cancel") => {
            assert_eq!(line["params"], json!({ "sessionId": "s-1" }));
            assert!(line.get("id").is_none(), "nothing answers it");
            let usage = json!({ "inputTokens": 200, "outputTokens": 40 });
            let stopped = answer(
                &prompt,
                json!({ "stopReason": "cancelled", "usage": usage }),
            );
            as_it_stops().into_iter().chain([stopped]).collect()
        }
        _ => Vec::new(),
    });
    desk.interrupts = true;
    desk
}

fn used(desk: &Desk) -> (u64, u64) {
    let events = desk.events();
    let last = events.last().expect("the turn is over");
    let data = model_wire::event_data(&last.data).unwrap();
    match serde_json::from_str(&data).unwrap() {
        model_wire::Event::Over(over) => (over.usage.input, over.usage.output),
        other => panic!("a turn ends on what it used, not {other:?}"),
    }
}

#[test]
fn a_message_that_cannot_wait_stops_the_agent_between_two_steps_and_what_it_used_is_told() {
    let looked = || vec![looks("s1"), has_looked("s1")];
    let mut desk = stops(looked, || vec![words("Stopped as you asked.")]);
    desk.plays(None);
    assert_eq!(desk.asked_whether, [true]);
    let has_looked = r#"done: {"status":"completed","tool_use_id":"s1","type":"step_result"}"#;
    let said = desk.said();
    assert_eq!(said, ["begins", LOOKS, has_looked, "over: ToolUse"]);
    assert_eq!(used(&desk), (200, 40));
    desk.has_answered();
    assert!(!desk.of_the_plan.is_empty(), "its plan is read after it");
}

#[test]
fn words_nobody_has_read_land_with_the_end_of_a_turn_that_stops_before_them() {
    let mut desk = stops(|| vec![words("Bed 3")], Vec::new);
    desk.plays(None);
    assert_eq!(desk.asked_whether, [false]);
    assert_eq!(desk.said(), ["begins", "words: Bed 3", "over: ToolUse"]);
    assert_eq!(desk.landed.len(), 2, "they were never on the chain before");
}

#[test]
fn an_agent_is_asked_to_stop_only_once_it_has_what_came_of_its_call() {
    let mut desk = stops(|| vec![asks_for_a_post()], Vec::new);
    desk.returns_at = Some(12);
    desk.plays(None);
    assert_eq!(desk.asked_whether, [true]);
    assert_eq!(
        desk.said(),
        ["begins", "call post: {}", "had 9-01", "over: ToolUse"]
    );
}

#[test]
fn a_call_an_agent_makes_as_it_is_asked_to_stop_is_not_made() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| match line["method"].as_str() {
        Some("session/prompt") => {
            prompt = line.clone();
            vec![looks("s1"), has_looked("s1")]
        }
        Some("session/cancel") => vec![asks_for_a_post()],
        _ => {
            let result = &line["answered"]["result"];
            assert_eq!(result["isError"], true, "{line}");
            vec![answer(&prompt, json!({ "stopReason": "cancelled" }))]
        }
    });
    desk.interrupts = true;
    desk.plays(None);
    let said = desk.said();
    assert!(!said.contains(&"call post: {}".to_owned()), "{said:?}");
    assert_eq!(said.last().unwrap(), "over: ToolUse");
}

#[test]
fn an_agent_whose_asker_heard_nothing_goes_on_to_its_end() {
    let mut desk = gardener(|line| vec![looks("s1"), has_looked("s1"), words("Bed 3"), over(line)]);
    desk.plays(None);
    assert_eq!(desk.said().last().unwrap(), "over: EndTurn");
}

#[test]
fn a_result_an_agent_was_too_late_to_be_steered_by_is_told_once_it_rests() {
    let steers = json!({ "steering": { "supported": true } });
    let its = json!({ "agentInfo": { "name": "Stranger" }, "_meta": steers });
    let mut prompt = Value::Null;
    let mut desk = says_of_itself(its, move |line| match line["method"].as_str() {
        Some("session/prompt") if prompt.is_null() => {
            prompt = line.clone();
            vec![asks_for_a_post()]
        }
        Some("session/prompt") => vec![words("Told."), over(line)],
        Some("_session/steering") => {
            let is_over = answer(line, json!({ "outcome": "promptRequired" }));
            vec![over(&prompt), is_over]
        }
        _ => vec![looks("s1")],
    });
    desk.goes_on_without = true;
    desk.returns_at = Some(14);
    desk.plays(None);
    let after = [
        LOOKS,
        "words: \n\nTold.",
        "had 9-01",
        HAS_LOOKED,
        "over: EndTurn",
    ];
    assert_eq!(desk.said()[3..], after);
}

#[test]
fn a_result_that_cannot_be_read_here_is_not_said_to_be_had() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            return vec![asks_for_a_post()];
        }
        let came = line["answered"]["result"]["content"][0]["text"].as_str();
        assert!(came.unwrap().contains("comes with the next message"));
        vec![words("I go on."), over(&prompt)]
    });
    desk.blobs.insert(RESULT, b"{".to_vec());
    desk.returns_at = Some(12);
    desk.plays(None);
    assert_eq!(
        desk.said(),
        [
            "begins",
            "call post: {}",
            "words: I go on.",
            "over: EndTurn"
        ]
    );
}

#[test]
fn a_question_leaves_the_command_standing_and_the_answer_goes_on_from_there() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            return vec![words("May I? "), asks("1", "rm beds.md"), words("I wait.")];
        }
        assert_eq!(line["result"]["outcome"]["optionId"], "deny");
        vec![words(" Then I leave them."), over(&prompt)]
    });
    desk.plays(None);
    assert_eq!(desk.landed_before_it_stopped, None);
    let Some(Op::Asks { question, kept, .. }) = desk.landed.last().cloned() else {
        panic!("it asks a person: {:?}", desk.landed);
    };
    assert_eq!(question.title, "rm beds.md");
    assert_eq!(desk.said(), ["begins", "words: May I? "]);
    desk.is_told(false, kept);
    let goes_on = desk
        .landed
        .iter()
        .position(|op| *op == Op::GoesOn { id: TURN });
    assert!(goes_on.is_some());
    let after = "words: I wait. Then I leave them.";
    assert_eq!(
        desk.said(),
        ["begins", "words: May I? ", after, "over: EndTurn"]
    );
}

#[test]
fn questions_asked_while_a_call_runs_are_put_to_a_person_one_after_the_other() {
    let mut prompt = Value::Null;
    let mut answered = 0;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            let two = [asks("1", "rm beds.md"), asks("2", "rm rows.md")];
            return [asks_for_a_post()].into_iter().chain(two).collect();
        }
        answered += usize::from(line["result"]["outcome"].is_object());
        match answered {
            2 => vec![over(&prompt)],
            _ => Vec::new(),
        }
    });
    desk.returns_at = Some(12);
    desk.plays(None);
    for title in ["rm beds.md", "rm rows.md"] {
        let Some(Op::Asks { question, kept, .. }) = desk.landed.last().cloned() else {
            panic!("it asks a person: {:?}", desk.landed);
        };
        assert_eq!(question.title, title);
        desk.is_told(true, kept);
    }
    desk.has_answered();
}

#[test]
fn a_turn_that_was_taken_back_has_its_command_stopped() {
    let mut desk = gardener(|_| Vec::new());
    desk.runs(TURN);
    desk.hears_of(STOPPING.key(&(NODE.to_vec(), TURN)), None);
    assert_eq!(desk.landed, [Op::Stopped { id: TURN }]);
    assert_eq!(desk.landed_before_it_stopped, Some(0));
}

#[test]
fn a_command_that_ends_in_the_middle_ends_the_answer_with_what_it_said_and_why_it_stops() {
    let mut desk = gardener(|_| vec![words("Bed 3"), Does::Ends(3)]);
    desk.plays(None);
    let cut = "words: \n\n(This was cut off: the agent's command ended before it was done, with exit code 3.)";
    assert_eq!(
        desk.said(),
        ["begins", "words: Bed 3", cut, "over: EndTurn"]
    );
    assert!(!format!("{:?}", desk.landed).contains("what it logged"));
}

#[test]
fn a_turn_the_program_was_started_again_in_stops_its_command_and_may_be_asked_on() {
    let mut desk = gardener(|_| Vec::new());
    let talk = acp::Talk {
        name: TALK.into(),
        session: "s-1".into(),
    };
    desk.landed.push(Op::Began { id: TURN, talk });
    desk.runs(TURN);
    let host = MockHost::placed();
    let begun = Some(Stage::Begun);
    desk.keeps(&host, Some("s-1"), begun);
    let answers = |call: &Called, env: &mut Env| desk.answers(call, env);
    let (ran, _) = host.run_placed_as_answers_come::<Restarts>(&(), answers);
    ran.unwrap();
    let (response, forgets) = desk.end();
    assert_eq!((response.status, forgets), (200, None));
    let [begins, why, over] = desk.said().try_into().expect("why, and that it is over");
    assert_eq!([begins.as_str(), over.as_str()], ["begins", "over: Pause"]);
    assert!(why.contains("started again in the middle"), "{why}");
}

#[test]
fn a_command_that_ends_before_it_is_told_anything_fails_the_turn_which_never_began() {
    let mut desk = Desk::with(|_| vec![Does::Ends(127)]);
    desk.plays(None);
    let failure = desk.failure();
    assert_eq!(failure.class, Class::Provider);
    assert!(failure.message.contains("exit code 127"));
    assert_eq!(desk.landed.len(), 1);
}

#[test]
fn a_session_that_is_gone_is_forgotten_and_the_turn_is_asked_again() {
    let mut desk = Desk::with(|line| match line["method"].as_str() {
        Some("initialize") => {
            let can = json!({ "loadSession": true });
            vec![answer(
                line,
                json!({ "protocolVersion": 1, "agentCapabilities": can }),
            )]
        }
        _ => {
            let error = json!({ "code": -32002, "message": "Session not found" });
            let gone = json!({ "jsonrpc": "2.0", "id": line["id"], "error": error });
            vec![Does::Says(gone)]
        }
    });
    desk.plays(Some("s-0"));
    assert_eq!(desk.failure().class, Class::Dropped);
    assert_eq!(desk.end().1, Some(TALK.to_owned()));
}

#[test]
fn a_command_that_asks_the_network_itself_is_refused() {
    let mut desk = gardener(|line| vec![over(line)]);
    let body = json!({ "call": { "program": "files", "op": {} } }).to_string();
    desk.asks.push_back(("01".into(), body.into_bytes()));
    let mut script = std::mem::replace(&mut desk.script, Box::new(|_| Vec::new()));
    let (heard, hears) = std::sync::mpsc::channel();
    desk.script = Box::new(move |line| match line.get("refused") {
        Some(why) => {
            heard.send(why.clone()).unwrap();
            Vec::new()
        }
        None => script(line),
    });
    desk.plays(None);
    assert_eq!(hears.try_iter().count(), 1);
    desk.has_answered();
}

/// What the last turn told of a plan, which is one thing.
fn told_of_the_plan(desk: &Desk) -> (Option<&str>, &Told) {
    let [
        Op::Left {
            command,
            session,
            left,
        },
    ] = desk.of_the_plan.as_slice()
    else {
        panic!("one thing is told of the plan: {:?}", desk.of_the_plan);
    };
    assert_eq!(command, CODER);
    (session.as_deref(), left)
}

fn last_read(folder: &str, said: Said) -> LastRead {
    LastRead {
        by: 4,
        file: "/home/ada/.local/bin/coder".into(),
        folder: folder.into(),
        session: Some("s-0".into()),
        used_since: false,
        said,
    }
}

#[test]
fn a_plan_nobody_tells_of_is_said_to_be_that_once() {
    let mut desk = gardener(|line| vec![over(line)]);
    desk.plays(None);
    assert_eq!(told_of_the_plan(&desk), (None, &Told::Unsaid));
    let mut desk = gardener(|line| vec![over(line)]);
    desk.last_read = Some(last_read("/home/ada/garden", Said::Unsaid));
    desk.plays(None);
    assert_eq!(desk.of_the_plan, []);
    let mut desk = gardener(|line| vec![over(line)]);
    desk.last_read = Some(last_read("/home/ada/shed", Said::Unsaid));
    desk.plays(None);
    assert_eq!(told_of_the_plan(&desk), (None, &Told::Unsaid));
    assert_eq!(desk.looks(), 0);
}

/// An agent that answers `/left` with these words, and what it was asked to open for that.
fn answers_when_asked(says: &'static str, mut opened: impl FnMut(&Value) + 'static) -> Desk {
    let its = json!({ "agentInfo": { "name": "Gardener", "version": TELLS_WHEN_ASKED } });
    let mut desk = says_of_itself(its, move |line| {
        let is_the_look = line["params"]["prompt"][0]["text"] == "/left";
        match is_the_look {
            true => vec![words(says), over(line)],
            false => vec![words("Bed 3 is dry."), over(line)],
        }
    });
    let mut script = desk.script;
    desk.script = Box::new(move |line| {
        opened(line);
        script(line)
    });
    desk
}

#[test]
fn an_agent_is_asked_about_its_plan_once_the_answer_is_over_and_in_the_session_of_the_last_look() {
    let resumed = Rc::new(RefCell::new(Vec::new()));
    let hears = resumed.clone();
    let mut desk = answers_when_asked("41% of the week is used", move |line| {
        if line["method"] == "session/resume" {
            hears.borrow_mut().push(line["params"].clone());
        }
    });
    desk.last_read = Some(last_read("/home/ada/garden", Said::Unread { at: 1 }));
    let an_older_look = desk.runs(A_LOOK);
    desk.plays(None);
    desk.has_answered();
    assert_eq!(
        desk.said(),
        ["begins", "words: Bed 3 is dry.", "over: EndTurn"]
    );
    let folder = "/home/ada/garden";
    let look = json!({ "cwd": folder, "mcpServers": [], "sessionId": "s-0" });
    assert_eq!(*resumed.borrow(), [look]);
    let read = Told::Read(vec![a_week(410_000).into()]);
    assert_eq!(told_of_the_plan(&desk), (Some("s-0"), &read));
    assert!(desk.at(an_older_look).ended.is_some());
    assert_eq!(desk.looks(), 2, "that one and one more");
}

#[test]
fn an_answer_about_a_plan_that_cannot_be_read_is_told_as_that() {
    let mut desk = answers_when_asked("no idea", |_| {});
    desk.plays(None);
    assert_eq!(told_of_the_plan(&desk), (Some("s-1"), &Told::Unread));
    let mut turns = 0;
    let its = json!({ "agentInfo": { "name": "Gardener", "version": TELLS_WHEN_ASKED } });
    let mut desk = says_of_itself(its, move |line| {
        turns += 1;
        match turns {
            1 => vec![over(line)],
            _ => vec![Does::Ends(3)],
        }
    });
    desk.plays(None);
    desk.has_answered();
    assert_eq!(told_of_the_plan(&desk), (Some("s-1"), &Told::Unread));
}

/// An agent with the protocol's `quota`, which says it so before each answer.
fn says_its_quota(pools: Value, asks_first: bool) -> Desk {
    let mut prompt = Value::Null;
    let its = json!({ "agentInfo": { "name": "Gardener" }, "quota": {} });
    says_of_itself(its, move |line| {
        let params = json!({ "pools": pools });
        let method = "quota/status_update";
        let quota = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        if line["method"] == "quota/status" {
            return vec![answer(line, json!({ "pools": [] }))];
        }
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            if asks_first {
                return vec![Does::Says(quota), asks("q-1", "rm beds.md")];
            }
        }
        vec![Does::Says(quota), over(&prompt)]
    })
}

fn a_pool() -> Value {
    let meter = json!({ "meterId": "week", "label": "Weekly", "usedPercent": 41, "window": "P7D" });
    json!([{ "poolId": "plan", "meters": [meter] }])
}

#[test]
fn an_agent_with_the_protocols_quota_tells_of_its_plan_in_the_turn_and_is_asked_nothing_after() {
    let mut desk = says_its_quota(a_pool(), false);
    desk.plays(None);
    let read = Told::Read(vec![a_week(410_000).into()]);
    assert_eq!(told_of_the_plan(&desk), (None, &read));
    assert_eq!(desk.looks(), 0);
    let mut no_plan = says_its_quota(json!([]), false);
    no_plan.plays(None);
    assert_eq!(told_of_the_plan(&no_plan), (None, &Told::Unsaid));
}

#[test]
fn a_name_that_says_who_somebody_is_or_signs_in_stands_nowhere() {
    let label = |label: &str| json!({ "label": label, "usedPercent": 1 });
    let long = "a".repeat(200);
    let key = format!("Key {A_SIGN_IN}1a2b3c4d5e6f7a8b9c0d");
    let meters = [label("ada@harbor.example"), label(&key), label(&long)];
    let mut desk = says_its_quota(json!([{ "label": "Plan", "meters": meters }]), false);
    desk.plays(None);
    let (_, Told::Read(limits)) = told_of_the_plan(&desk) else {
        panic!("it told its limits");
    };
    let names = limits.iter().map(|limit| limit.read().unwrap().name);
    let long = "a".repeat(acp::LONGEST_NAME);
    let shown = [
        None,
        Some("Key (a sign-in, taken out)".to_owned()),
        Some(long),
    ];
    assert_eq!(names.collect::<Vec<_>>(), shown);
}

#[test]
fn a_question_on_the_chain_holds_nothing_of_the_plan_which_is_told_with_the_end() {
    let mut desk = says_its_quota(a_pool(), true);
    desk.plays(None);
    let Some(Op::Asks { kept, .. }) = desk.landed.last().cloned() else {
        panic!("it asks a person: {:?}", desk.landed);
    };
    let shown = String::from_utf8(kept.clone()).unwrap();
    assert!(!shown.contains("Weekly"), "{shown}");
    assert_eq!(desk.of_the_plan, []);
    desk.is_told(true, kept);
    let read = Told::Read(vec![a_week(410_000).into()]);
    assert_eq!(told_of_the_plan(&desk), (None, &read));
}

#[test]
fn a_turn_that_never_began_used_nothing_and_tells_of_no_plan() {
    let mut desk = named("Stranger", |line| vec![over(line)]);
    desk.named = GARDENER;
    desk.plays(None);
    assert_eq!(desk.failure().class, Class::Provider);
    assert_eq!(desk.of_the_plan, []);
}

const HAS_SEARCHED: &str = r#"step search: {"hidden":true,"title":"Search for something"}"#;

fn done(id: &str) -> String {
    format!(r#"done: {{"status":"completed","tool_use_id":"{id}","type":"step_result"}}"#)
}

#[test]
fn nothing_an_agent_that_hides_read_or_thought_is_sent_and_so_where_nobody_can_tell_if_it_does() {
    for hides in [Hides::From(0), Hides::Unread] {
        let mut desk = gardener(|line| {
            vec![
                thinks("They mean the third."),
                words("I look it up."),
                searches("s1", "is it wet"),
                has_looked("s1"),
                words("Bed 3 "),
                words("is dry."),
                over(line),
            ]
        });
        desk.hides = hides;
        desk.plays(None);
        let answer = "words: Bed 3 is dry.";
        let said = ["begins", HAS_SEARCHED, &done("s1"), answer, "over: EndTurn"];
        assert_eq!(desk.said(), said);
        for stays in ["the third", "look it up", "is it wet"] {
            assert!(!desk.has_sent(stays), "{stays}");
        }
    }
}

#[test]
fn an_agent_hides_from_the_block_on_in_which_that_was_chosen_in_a_turn_that_goes_on_too() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            let looks = [searches("s1", "is it wet"), has_looked("s1")];
            return looks.into_iter().chain([asks_for_a_post()]).collect();
        }
        vec![
            thinks("Now the shed."),
            searches("s2", "is it locked"),
            has_looked("s2"),
            words("All is well."),
            over(&prompt),
        ]
    });
    desk.hides = Hides::From(9);
    desk.returns_at = Some(12);
    desk.plays(None);
    assert_eq!(
        desk.said(),
        [
            "begins",
            r#"step search: {"title":"is it wet"}"#,
            &done("s1"),
            "call post: {}",
            "had 9-01",
            HAS_SEARCHED,
            &done("s2"),
            "words: All is well.",
            "over: EndTurn",
        ]
    );
    assert!(!desk.has_sent("Now the shed"));
    assert!(!desk.has_sent("is it locked"));
}

#[test]
fn a_question_of_an_agent_that_hides_sends_nothing_of_the_step_and_it_hides_after_the_answer() {
    let mut prompt = Value::Null;
    let mut desk = gardener(move |line| {
        if line["method"] == "session/prompt" {
            prompt = line.clone();
            return vec![thinks("The roses died."), asks("1", "rm roses.md")];
        }
        let says = [thinks("No roses then."), words("I left it."), over(&prompt)];
        says.into_iter().collect()
    });
    desk.hides = Hides::From(0);
    desk.plays(None);
    let Some(Op::Asks { question, kept, .. }) = desk.landed.last().cloned() else {
        panic!("it asks a person: {:?}", desk.landed);
    };
    assert_eq!(question.title, "Run a command");
    assert_eq!(desk.said(), ["begins"]);
    desk.is_told(false, kept);
    let said = ["begins", "words: I left it.", "over: EndTurn"];
    assert_eq!(desk.said(), said);
    assert!(!desk.has_sent("roses"));
}
