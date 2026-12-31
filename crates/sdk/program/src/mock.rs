//! The host a native test runs a program over: maps for state and blobs, and
//! what the program sent (`output`, `response`, `emissions`, `events`) kept
//! for the test to read. Sibling programs answer through `siblings`
//! ([`MockHost::sibling`] seats a program there); signatures verify through
//! `verifier` (none set: verification is refused). A `MockHost` is a shared
//! handle: the contexts made over it and the test see one host.
//! [`MockHost::env`] is the env a test starts from.

use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;
use std::rc::Rc;

use abi::open::Open;
use abi::role;
use abi::stowed::{HeldAs, Readers, Stowage, Stowed, Unstowed};
use abi::{
    Blob, BlobHeader, BlobId, CryptoOp, CryptoReply, Entry, HashKind, HostOp, HostReply, Message,
    Scheme,
};
use sha2::Digest as _;

use crate::awaiting::{Answer, Awaiting, Step, resume, start};
use crate::roster::{Carried, Section};
use crate::{
    AccountNumber, Cause, Env, Error, ExecCtx, FrameId, Order, Origin, Principal, Program,
    ProgramId, QueryCtx, Range, Roles, Ticket, code,
};

mod coded;
pub use coded::{carried_in, code_with, interface_code};
mod kept;
pub(crate) use kept::Blobs;
pub use kept::{Kept, Rows};
mod read;
pub(crate) use read::RowsRead;

/// A program another one queries: the env the host hands the answering
/// program (the asker's chain, height, time and roles; `program` the one
/// asked, `origin` the asker, no sender) and the request's bytes.
pub type Sibling = Box<dyn Fn(Env, &[u8]) -> Result<Vec<u8>, Error>>;

thread_local! {
    /// Whether an op asked, itself or through the programs between, the query a program answers.
    static ASKED_BY_AN_OP: Cell<bool> = const { Cell::new(false) };
}

pub type Owners = Box<dyn Fn(Env, &str) -> Result<Vec<u8>, Error>>;

pub type Verifier = Box<dyn Fn(Scheme, &[u8], &[u8], &[u8], &[u8]) -> bool>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Touch {
    pub existed: bool,
    pub claimed: Option<String>,
}

#[derive(Default)]
pub struct MockState {
    pub state: Rows,
    pub committed_before_the_prediction: Option<Rows>,
    // each key a run set or deleted, with whether it held a value the first time and the kind a
    // write claimed it as: what the kernel tells the ownership role (a `MockChain` clears it
    // before each run)
    pub touched: BTreeMap<Vec<u8>, Touch>,
    pub blobs: Blobs,
    // the programs that hold each blob they put, as the host's roster keeps them; a blob in
    // `blobs` with no entry here has unknown holders and is never released
    pub holders: Kept<BlobId, BTreeSet<ProgramId>>,
    pub lines: Kept<(ProgramId, Vec<u8>), BlobId>,
    /// What the programs of a chain put or hold, each on a host of its own.
    pub(crate) held_on_the_chain: Rc<Vec<Holding>>,
    /// What this host let go of since its chain last looked.
    pub(crate) went: BTreeSet<BlobId>,
    /// The kinds each program says no block of its reads.
    pub unread: BTreeSet<(ProgramId, String)>,
    /// What the network keeps of its stowed blobs, which a test of a network with a storage sets.
    pub stowed: BTreeMap<BlobId, Stowed>,
    /// Whether the network lists a storage, so that a block is refused each body its program says
    /// no block reads ([`MockChain::list_a_storage`](crate::MockChain::list_a_storage)).
    pub storage: bool,
    pub(crate) read_apart: BTreeSet<Keeper>,
    pub stowage: Stowage,
    /// The programs whose blocks read bodies a storage would have refused them.
    pub readers: Vec<ProgramId>,
    pub in_custody: BTreeMap<BlobId, Blob>,
    pub puts: Vec<Vec<u8>>,
    /// The last `set_return_data`.
    pub output: Vec<u8>,
    /// The last query's response.
    pub response: Vec<u8>,
    pub emissions: Vec<Message>,
    /// The number the next emit gets: 0 after a [`MockHost::take_emissions`];
    /// a [`MockChain`](crate::MockChain) carries it across a frame.
    pub next_message: u64,
    pub events: Vec<Vec<u8>>,
    pub calls: Vec<Called>,
    pub logged: Vec<String>,
    pub next_ticket: Ticket,
    pub deferred: bool,
    pub resumes: Vec<Resumed>,
    pub siblings: BTreeMap<ProgramId, Sibling>,
    pub renames: Vec<(ProgramId, ProgramId)>,
    pub owners: BTreeMap<ProgramId, Owners>,
    pub verifier: Option<Verifier>,
    pub work: Work,
    pub(crate) read: Option<RowsRead>,
    pub decoded: Option<(BlobId, u64)>,
    pub client: Option<String>,
    pub replayed: Option<abi::Root>,
    pub placed: bool,
}

/// Who has a body that no block reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Keeper {
    Members,
    Storages,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub sets: u64,
    pub deletes: u64,
    pub emissions: u64,
    pub gets: u64,
    pub scans: u64,
    pub scanned: u64,
    pub blob_gets: u64,
    pub blob_stats: u64,
    pub blob_reads: u64,
    pub blob_stowed: u64,
    // The pieces of blobs a node decodes for these reads, and the bytes in them, as core prices them:
    // the one decoded last is read again for nothing.
    pub blob_pieces: u64,
    pub blob_piece_bytes: u64,
}

// How a node keeps a blob: by the MiB (core's `blob::FRAME_BYTES`).
const PIECE_BYTES: u64 = 1 << 20;

impl MockState {
    fn has_got(&mut self, key: Vec<u8>) {
        self.work.gets += 1;
        if let Some(read) = &mut self.read {
            read.key(key);
        }
    }

    fn has_scanned(&mut self, range: Range, entries: &[Entry]) {
        self.work.scans += 1;
        self.work.scanned += entries.len() as u64;
        if let Some(read) = &mut self.read {
            read.range(range, entries);
        }
    }

    fn decode(&mut self, id: BlobId, size: usize, offset: u64, len: u64) {
        let end = offset.saturating_add(len).min(size as u64);
        if offset >= end {
            return;
        }
        let (first, last) = (offset / PIECE_BYTES, (end - 1) / PIECE_BYTES);
        let kept = self.decoded.replace((id, last)) == Some((id, first));
        let from = first + u64::from(kept);
        let decoded_to = ((last + 1) * PIECE_BYTES).min(size as u64);
        self.work.blob_pieces += last + 1 - from;
        self.work.blob_piece_bytes += decoded_to.saturating_sub(from * PIECE_BYTES);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emitted {
    pub message: Message,
}

impl Emitted {
    pub fn as_its_emitter(&self) -> bool {
        self.message.acting.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    pub ticket: Ticket,
    pub target: ProgramId,
    pub payload: Vec<u8>,
    pub acting: Option<AccountNumber>,
    pub carried: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resumed {
    pub frame: FrameId,
    pub ticket: Ticket,
    pub answer: Result<Vec<u8>, Error>,
}

#[derive(Clone, Default)]
pub struct MockHost(Rc<RefCell<MockState>>);

#[derive(Clone)]
pub(crate) struct Written {
    state: Rows,
    blobs: Blobs,
    holders: Kept<BlobId, BTreeSet<ProgramId>>,
    lines: Kept<(ProgramId, Vec<u8>), BlobId>,
    unread: BTreeSet<(ProgramId, String)>,
    stowed: BTreeMap<BlobId, Stowed>,
    sent: (Vec<u8>, Vec<Message>, Vec<Vec<u8>>),
    waits: (Vec<Called>, bool, Vec<Resumed>),
}

/// What a host's programs put, and what stands on their lines.
#[derive(Clone, Default)]
pub(crate) struct Holding {
    holders: Kept<BlobId, BTreeSet<ProgramId>>,
    lines: Kept<(ProgramId, Vec<u8>), BlobId>,
}

impl Holding {
    pub(crate) fn holds(&self, id: &BlobId) -> bool {
        let put = self.holders.get(id).is_some_and(|by| !by.is_empty());
        put || self.lines.values().any(|held| held == id)
    }
}

thread_local! {
    static ANSWERING: RefCell<Vec<ProgramId>> = const { RefCell::new(Vec::new()) };
}

/// The programs answering a query on this stack, as the kernel keeps them, until it is dropped.
struct Answering {
    the_askers: Vec<ProgramId>,
    asked_by_an_op: bool,
}

impl Answering {
    fn asked(env: &Env, in_op: bool, program: &ProgramId) -> Result<Answering, abi::Refusal> {
        let the_askers = ANSWERING.with_borrow(Vec::clone);
        let mut stack = match in_op {
            true => Vec::new(),
            false if the_askers.last() == Some(&env.program) => the_askers.clone(),
            false => vec![env.program.clone()],
        };
        if stack.contains(program) {
            return Err(abi::Refusal::new(
                code::PROTOCOL,
                format!("{program} is already answering a query on this stack"),
            ));
        }
        stack.push(program.clone());
        ANSWERING.set(stack);
        let asked_by_an_op = ASKED_BY_AN_OP.get();
        ASKED_BY_AN_OP.set(in_op || asked_by_an_op);
        Ok(Answering {
            the_askers,
            asked_by_an_op,
        })
    }
}

impl Drop for Answering {
    fn drop(&mut self) {
        ANSWERING.set(std::mem::take(&mut self.the_askers));
        ASKED_BY_AN_OP.set(self.asked_by_an_op);
    }
}

impl MockHost {
    pub fn placed() -> MockHost {
        let host = MockHost::default();
        host.borrow_mut().placed = true;
        host
    }

    /// The roles as the suite's genesis binds them, for a native test's
    /// env: a sibling registered under `identity` answers the identity role.
    pub fn roles() -> Roles {
        Roles::from_iter([
            (role::PROGRAMS, "programs"),
            (role::VALIDATORS, "valset"),
            (role::IDENTITY, "identity"),
            (role::BLOBS, "blobs"),
            (role::AWAITS, "awaits"),
            (role::EGRESS, "ducktape-industries/egress"),
            (role::HALO, "halo"),
            ("files", "ducktape-industries/files"),
            ("messaging", "ducktape-industries/conversations"),
            (role::SCHEDULER, "scheduler"),
            (role::ACCESS, "access"),
            (role::OWNERSHIP, "ownership"),
        ])
    }

    pub fn roles_with(role: &str, program: impl Into<ProgramId>) -> Roles {
        MockHost::roles_and(MockHost::roles(), role, program)
    }

    pub fn roles_and(roles: Roles, role: &str, program: impl Into<ProgramId>) -> Roles {
        let program = program.into();
        roles
            .iter()
            .filter(|(filled, _)| *filled != role)
            .map(|(filled, by)| (filled.to_owned(), by.clone()))
            .chain([(role.to_owned(), program)])
            .collect()
    }

    pub fn renamed(&self, from: impl Into<ProgramId>, to: impl Into<ProgramId>) {
        self.borrow_mut().renames.push((from.into(), to.into()));
    }

    fn answer_as_an_unseated_role(
        &self,
        env: &Env,
        program: ProgramId,
        request: &[u8],
    ) -> Result<Vec<u8>, abi::Refusal> {
        let now = crate::closed::Read::Settings { at_height: None };
        let asks_the_settings =
            env.roles.get(role::VALIDATORS) == Some(&program) && request == abi::encode(&now);
        if asks_the_settings {
            let settings = crate::closed::Settings {
                queries: abi::kernel::validators::QueryPolicy::Signed,
            };
            let told = crate::closed::Reply::Settings(settings.into());
            return Ok(abi::encode(&told));
        }
        let asks_the_programs_role = env.roles.get(role::PROGRAMS) == Some(&program);
        let everyones = abi::BlobId::Sha256([0; 32]);
        let renames = self.borrow().renames.clone();
        let runs_as = |id: ProgramId| {
            renames.iter().fold(id, |id, (from, to)| {
                let moved = *from == id;
                if moved { to.clone() } else { id }
            })
        };
        match abi::decode::<crate::roster::Read>(request) {
            Ok(crate::roster::Read::Renames(_)) if asks_the_programs_role => {
                let names = renames.iter().map(|(before, _)| before.clone());
                let held = names.map(|before| (before.clone(), runs_as(before)));
                Ok(abi::encode(&crate::roster::Reply::Renames(held.collect())))
            }
            Ok(crate::roster::Read::Carries {
                programs, sections, ..
            }) if asks_the_programs_role => {
                let host = self.borrow();
                let carried = match host.held(&everyones) {
                    Some(code) => carried_in(&code.body, &sections),
                    None => {
                        vec![Section::Unread("no code is held for it".to_owned()); sections.len()]
                    }
                };
                let items = programs.into_iter().map(|program| Carried {
                    program,
                    sections: carried.clone(),
                });
                Ok(abi::encode(&crate::roster::Reply::Carries {
                    items: items.collect(),
                    next: None,
                }))
            }
            Ok(crate::roster::Read::Program(asked)) if asks_the_programs_role => {
                let entry = abi::kernel::programs::Entry {
                    program: runs_as(asked),
                    code: everyones,
                    params: Vec::new(),
                };
                Ok(abi::encode(&crate::roster::Reply::Program {
                    height: env.height,
                    entry: Some(entry),
                }))
            }
            _ => Err(abi::Refusal::new(code::UNKNOWN_PROGRAM, program)),
        }
    }

    #[track_caller]
    pub fn role(role: &str) -> ProgramId {
        match MockHost::roles().get(role) {
            Some(program) => program.clone(),
            None => panic!("the suite binds no program to the {role} role"),
        }
    }

    /// A frame to `program` as a person sends one: signed by key `[1; 32]`,
    /// which holds account 1, on chain `net` at height 1, time 0, under
    /// the suite's [`roles`](MockHost::roles). The kernel sends a program
    /// no other frame outside genesis; the chain itself is
    /// [`Env::root`]. Change what a test cares about with [`Env::signed`],
    /// [`Env::from_program`] or struct update:
    /// `Env { height: 7, ..MockHost::env("chat") }`.
    pub fn env(program: impl Into<ProgramId>) -> Env {
        Env {
            chain_id: b"net".to_vec(),
            height: 1,
            time: 0,
            program: program.into(),
            origin: Origin::Signed(vec![1; 32]),
            sender: Some(Principal::Account(1)),
            roles: MockHost::roles(),
            cause: Cause::Direct,
        }
    }

    /// Seats `M`, over `host` (its own state), as the program `program`
    /// another one queries here: the request goes through `M`'s own
    /// decoding and the answer through its encoding, as on the host.
    pub fn sibling<M: Program>(&self, program: impl Into<ProgramId>, host: &MockHost) {
        let host = host.clone();
        let program = program.into();
        let asked = host.clone();
        let answer: Sibling = Box::new(move |env, request| {
            crate::query::<M>(&asked.query(env), request)?;
            Ok(asked.take_response())
        });
        let owners: Owners = Box::new(move |env, key| {
            crate::resource::<M>(&host.query(env), key)?;
            Ok(host.take_response())
        });
        let mut mock = self.borrow_mut();
        mock.siblings.insert(program.clone(), answer);
        mock.owners.insert(program, owners);
    }

    /// An execute's context over this host.
    pub fn exec(&self, env: Env) -> ExecCtx {
        ExecCtx::over(self.clone(), env)
    }

    pub fn run_placed<A: Awaiting>(
        &self,
        event: &impl borsh::BorshSerialize,
        mut answer: impl FnMut(&Called) -> Answer,
    ) -> (Result<(), Error>, Vec<Called>) {
        self.run_placed_as_time_goes::<A>(event, |call, _| answer(call))
    }

    pub fn run_placed_as_time_goes<A: Awaiting>(
        &self,
        event: &impl borsh::BorshSerialize,
        mut answer: impl FnMut(&Called, &mut Env) -> Answer,
    ) -> (Result<(), Error>, Vec<Called>) {
        self.run_placed_as_answers_come::<A>(event, |call, env| Some(answer(call, env)))
    }

    /// Runs placed code whose calls wait for each other: each time the oldest call that `answer` has an
    /// answer to is answered, and one it says `None` to waits on.
    pub fn run_placed_as_answers_come<A: Awaiting>(
        &self,
        event: &impl borsh::BorshSerialize,
        mut answer: impl FnMut(&Called, &mut Env) -> Option<Answer>,
    ) -> (Result<(), Error>, Vec<Called>) {
        let mut env = MockHost::env(A::NAME);
        let mut step = start::<A>(self.exec(env.clone()), &abi::encode(event));
        let mut calls: Vec<Called> = Vec::new();
        let mut waiting = Vec::new();
        loop {
            let made = self.take_calls();
            waiting.extend(calls.len()..calls.len() + made.len());
            calls.extend(made);
            let parked = match step {
                Step::Done(done) => return (done, calls),
                Step::Parked(parked) => parked,
            };
            let come = (waiting.iter().enumerate())
                .find_map(|(place, call)| Some((place, answer(&calls[*call], &mut env)?)));
            let (place, answered) = come.expect("something it waits for is answered");
            let call = &calls[waiting.remove(place)];
            step = resume(parked, env.clone(), call.ticket, answered);
        }
    }

    /// A query's context over this host.
    pub fn query(&self, env: Env) -> QueryCtx {
        QueryCtx::over(self.clone(), env)
    }

    pub fn predicting(&self) {
        let mut mock = self.borrow_mut();
        mock.committed_before_the_prediction = Some(mock.state.clone());
    }

    pub fn carried(&self) {
        self.borrow_mut().committed_before_the_prediction = None;
    }

    pub fn borrow(&self) -> Ref<'_, MockState> {
        self.0.borrow()
    }

    pub fn borrow_mut(&self) -> RefMut<'_, MockState> {
        self.0.borrow_mut()
    }

    pub fn take_output(&self) -> Vec<u8> {
        std::mem::take(&mut self.borrow_mut().output)
    }

    pub fn take_emissions(&self) -> Vec<Message> {
        let mut mock = self.borrow_mut();
        mock.next_message = 0;
        std::mem::take(&mut mock.emissions)
    }

    pub fn take_emitted(&self) -> Vec<Emitted> {
        self.take_emissions()
            .into_iter()
            .map(|message| Emitted { message })
            .collect()
    }

    /// The last query's response, as [`crate::query`] handed it over.
    pub fn take_response(&self) -> Vec<u8> {
        std::mem::take(&mut self.borrow_mut().response)
    }

    /// Runs `write` and, when it refuses, checks it left this host as it
    /// found it: no state, blob, emission, event or output. The attack
    /// check every program's harness shares: a rule checks before it
    /// writes, so a refusal needs no rollback.
    #[track_caller]
    pub fn attempt<T>(&self, write: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let before = self.written();
        let result = write();
        if result.is_err() {
            let after = self.written();
            assert_eq!(after.state, before.state, "a refused write changed state");
            assert_eq!(after.blobs, before.blobs, "a refused write stored a blob");
            assert_eq!(after.sent, before.sent, "a refused write sent something");
            assert_eq!(
                after.waits, before.waits,
                "a refused write called or resumed"
            );
        }
        result
    }

    /// Runs `write` and, when it refuses, undoes what it wrote, as the chain does: for a program that
    /// keeps what a new block brings before it judges an op.
    pub fn undone_where_refused<T>(
        &self,
        write: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let before = self.written();
        let result = write();
        if result.is_err() {
            self.restore(before);
        }
        result
    }

    /// [`MockHost::attempt`] a write that must refuse: its refusal.
    #[track_caller]
    pub fn refused<T: std::fmt::Debug>(&self, write: impl FnOnce() -> Result<T, Error>) -> Error {
        self.attempt(write).expect_err("the write was refused")
    }

    pub(crate) fn written(&self) -> Written {
        let mock = self.borrow();
        Written {
            state: mock.state.clone(),
            blobs: mock.blobs.clone(),
            holders: mock.holders.clone(),
            lines: mock.lines.clone(),
            unread: mock.unread.clone(),
            stowed: mock.stowed.clone(),
            sent: (
                mock.output.clone(),
                mock.emissions.clone(),
                mock.events.clone(),
            ),
            waits: (mock.calls.clone(), mock.deferred, mock.resumes.clone()),
        }
    }

    pub(crate) fn restore(&self, written: Written) {
        let mut mock = self.borrow_mut();
        mock.state = written.state;
        mock.blobs = written.blobs;
        mock.holders = written.holders;
        mock.lines = written.lines;
        mock.unread = written.unread;
        mock.stowed = written.stowed;
        (mock.output, mock.emissions, mock.events) = written.sent;
        (mock.calls, mock.deferred, mock.resumes) = written.waits;
    }

    fn kept_by_a_bundle(&self, env: &Env, in_op: bool, op: &HostOp) -> Option<Blob> {
        let (HostOp::BlobGet(id) | HostOp::BlobStat(id) | HostOp::BlobRead { id, .. }) = op else {
            return None;
        };
        let blob = self.borrow().in_custody.get(id).cloned()?;
        let ask = HostOp::Query {
            program: env.roles.get(role::BLOBS)?.clone(),
            request: abi::encode(&blob::contract::Query::Held { blob: *id }),
        };
        let HostReply::Query(Ok(answer)) = self.serve(env, in_op, ask) else {
            return None;
        };
        let held = abi::decode::<blob::contract::Reply>(&answer);
        matches!(held, Ok(blob::contract::Reply::Held(Some(_)))).then_some(blob)
    }

    fn ask<Seat>(
        &self,
        env: &Env,
        in_op: bool,
        program: &ProgramId,
        seats: fn(&mut MockState) -> &mut BTreeMap<ProgramId, Seat>,
        answer: impl FnOnce(&Seat, Env) -> Result<Vec<u8>, Error>,
    ) -> Option<Result<Vec<u8>, abi::Refusal>> {
        let _answering = match Answering::asked(env, in_op, program) {
            Ok(answering) => answering,
            Err(refusal) => return Some(Err(refusal)),
        };
        let seat = seats(&mut self.borrow_mut()).remove(program)?;
        let asked = Env {
            program: program.clone(),
            origin: Origin::Program(env.program.clone()),
            sender: None,
            cause: Cause::Direct,
            ..env.clone()
        };
        let answered = answer(&seat, asked).map_err(crate::kernel::refusal_from);
        seats(&mut self.borrow_mut()).insert(program.clone(), seat);
        Some(answered)
    }

    pub(crate) fn serve(&self, env: &Env, in_op: bool, op: HostOp) -> HostReply {
        let in_a_block = in_op || ASKED_BY_AN_OP.get();
        let refused_as_a_halo_refuses = self.borrow().placed && !served_to_a_placed_run(&op);
        if refused_as_a_halo_refuses {
            return HostReply::Refused(abi::Refusal::new(
                code::UNSUPPORTED,
                "a halo's host serves a placed run no such call",
            ));
        }
        if let HostOp::Resource { program, key } = op {
            let answer = self.ask(
                env,
                in_op,
                &program,
                |mock| &mut mock.owners,
                |owners, asked| owners(asked, &key),
            );
            return HostReply::Query(match answer {
                Some(answer) => answer,
                None => Err(abi::Refusal::new(code::UNKNOWN_PROGRAM, program)),
            });
        }
        if let HostOp::Query { program, request } = op {
            let answer = self.ask(
                env,
                in_op,
                &program,
                |mock| &mut mock.siblings,
                |sibling, asked| sibling(asked, &request),
            );
            return HostReply::Query(match answer {
                Some(answer) => answer,
                None => self.answer_as_an_unseated_role(env, program, &request),
            });
        }
        if let Some(put) = op.as_put() {
            self.borrow_mut().puts.push(abi::encode(&op));
            return self.put(env, put);
        }
        let in_custody = self.kept_by_a_bundle(env, in_op, &op);
        let mut mock = self.borrow_mut();
        let apart = match &op {
            HostOp::BlobGet(id) | HostOp::BlobRead { id, .. } => mock.keeper(&env.program, id),
            _ => None,
        };
        if let Some(keeper) = apart.filter(|_| !in_a_block) {
            mock.read_apart.insert(keeper);
        }
        match op {
            HostOp::Get(key) => {
                let value = mock.state.get(&key).cloned();
                mock.has_got(key);
                HostReply::Value(value)
            }
            HostOp::CommittedGet(key) => {
                let value = mock.committed().get(&key).cloned();
                mock.has_got(key);
                HostReply::Value(value)
            }
            HostOp::Scan(scan) => {
                let range = scan.into();
                let entries = scanned(&mock.state, &range);
                mock.has_scanned(range, &entries);
                HostReply::Entries(entries)
            }
            HostOp::CommittedScan(scan) => {
                let range = scan.into();
                let entries = scanned(mock.committed(), &range);
                mock.has_scanned(range, &entries);
                HostReply::Entries(entries)
            }
            HostOp::BlobGet(_) | HostOp::BlobRead { .. } if in_a_block && apart.is_some() => {
                HostReply::Refused(abi::Refusal::new(
                    code::WRONG_STATE,
                    "held as one no block reads: read it outside a block, through $reads",
                ))
            }
            HostOp::BlobGet(id) => {
                mock.work.blob_gets += 1;
                let blob = mock.held(&id).cloned().or(in_custody);
                mock.decode(id, blob.as_ref().map_or(0, |b| b.body.len()), 0, u64::MAX);
                HostReply::Blob(blob)
            }
            HostOp::BlobStat(id) => {
                mock.work.blob_stats += 1;
                let blob = mock.held(&id).or(in_custody.as_ref());
                let held = blob.map(|blob| BlobHeader {
                    kind: blob.kind.clone(),
                    len: blob.body.len() as u64,
                });
                let stowed = mock.stowed.get(&id).map(|stowed| BlobHeader {
                    kind: stowed.kind.clone(),
                    len: stowed.len,
                });
                HostReply::BlobHeader(held.or(stowed))
            }
            HostOp::BlobStowed(id) => {
                mock.work.blob_stowed += 1;
                let stowed = mock.stowed.get(&id);
                HostReply::Value(stowed.map(|stowed| abi::encode(&Open::of(stowed))))
            }
            HostOp::BlobStowage if in_a_block => HostReply::Refused(abi::Refusal::new(
                code::WRONG_STATE,
                "a node's own word, which no block hears",
            )),
            HostOp::BlobStowage => HostReply::Value(Some(abi::encode(&Open::of(&mock.stowage)))),
            HostOp::BlobUnread { .. } | HostOp::BlobStow { .. } if !in_op => HostReply::Refused(
                abi::Refusal::new(code::UNSUPPORTED, "a query does not write"),
            ),
            HostOp::BlobUnread { kind } => {
                mock.unread.insert((env.program.clone(), kind));
                HostReply::Done
            }
            HostOp::BlobStow { blobs } => {
                for blob in blobs {
                    mock.stow(blob, env.height);
                }
                HostReply::Done
            }
            HostOp::BlobReaders => {
                let programs = mock.readers.clone();
                HostReply::Value(Some(abi::encode(&Open::of(&Readers { programs }))))
            }
            HostOp::BlobRead { id, offset, len } => {
                mock.work.blob_reads += 1;
                let blob = mock.held(&id).or(in_custody.as_ref());
                let size = blob.map_or(0, |b| b.body.len());
                let read = blob.map(|b| {
                    let start = (offset as usize).min(b.body.len());
                    let end = start.saturating_add(len as usize).min(b.body.len());
                    b.body[start..end].to_vec()
                });
                mock.decode(id, size, offset, len);
                HostReply::Value(read)
            }
            HostOp::Root(program) => {
                let runs = mock.siblings.contains_key(&program);
                HostReply::Root(runs.then_some(abi::Root::ZERO))
            }
            HostOp::Client => HostReply::Client(mock.client.clone().filter(|_| in_op)),
            HostOp::Crypto(CryptoOp::Sha256(bytes)) => {
                HostReply::Crypto(CryptoReply::Digest(sha2::Sha256::digest(bytes).into()))
            }
            HostOp::Crypto(CryptoOp::Verify {
                scheme,
                key,
                namespace,
                message,
                signature,
            }) => match &mock.verifier {
                Some(verify) => HostReply::Crypto(CryptoReply::Verified(verify(
                    scheme, &key, &namespace, &message, &signature,
                ))),
                None => HostReply::Refused(abi::Refusal::new(
                    code::UNSUPPORTED,
                    "MockHost verifies nothing until a verifier is set",
                )),
            },
            HostOp::Set { key, value } => {
                mock.work.sets += 1;
                mock.touch(&key, None);
                mock.state.insert(key, value);
                HostReply::Done
            }
            HostOp::SetOwned { key, value, kind } => {
                mock.work.sets += 1;
                mock.touch(&key, Some(kind));
                mock.state.insert(key, value);
                HostReply::Done
            }
            HostOp::Delete(key) => {
                mock.work.deletes += 1;
                mock.touch(&key, None);
                mock.state.remove(&key);
                HostReply::Done
            }
            HostOp::BlobHold { id, line } => {
                if !in_op {
                    return HostReply::Refused(abi::Refusal::new(
                        code::UNSUPPORTED,
                        "a query does not write",
                    ));
                }
                if !mock.blobs.contains_key(&id) {
                    return HostReply::Refused(abi::Refusal::new(
                        code::NOT_FOUND,
                        "the network holds no such blob",
                    ));
                }
                mock.hold_on(&env.program, line, id);
                HostReply::Done
            }
            HostOp::BlobRelease(id) => {
                if let Some(held) = mock.holders.get_mut(&id) {
                    held.remove(&env.program);
                }
                mock.lines
                    .retain(|(holder, _), held| *holder != env.program || *held != id);
                mock.let_go(&id);
                HostReply::Done
            }
            HostOp::BlobReleaseLines { prefix } => {
                let under: Vec<(Vec<u8>, BlobId)> = mock
                    .lines
                    .iter()
                    .filter(|((holder, line), _)| {
                        *holder == env.program && line.starts_with(&prefix)
                    })
                    .map(|((_, line), id)| (line.clone(), *id))
                    .collect();
                for (line, id) in under {
                    mock.lines.remove(&(env.program.clone(), line));
                    mock.let_go(&id);
                }
                HostReply::Done
            }
            HostOp::Emit(message) => {
                mock.work.emissions += 1;
                let item = mock.next_message;
                mock.next_message += 1;
                mock.emissions.push(message);
                HostReply::Item(abi::ItemRef {
                    source: env.program.clone(),
                    item,
                })
            }
            HostOp::Replay(_) => match mock.replayed {
                Some(root) => HostReply::Root(Some(root)),
                None => HostReply::Refused(abi::Refusal::new(
                    code::UNSUPPORTED,
                    "no replay is set on this mock",
                )),
            },
            HostOp::Event(payload) => {
                mock.events.push(payload);
                HostReply::Done
            }
            HostOp::Output(bytes) => {
                mock.output = bytes;
                HostReply::Done
            }
            HostOp::Respond(bytes) => {
                mock.response = bytes;
                HostReply::Done
            }
            HostOp::Await {
                target,
                payload,
                acting,
            } => {
                let ticket = mock.next_ticket;
                mock.next_ticket += 1;
                if target == abi::role::halo::LOG {
                    let line = abi::decode::<abi::role::halo::LogLine>(&payload);
                    mock.logged.push(line.expect("a line of a log").text);
                    return HostReply::Ticket(ticket);
                }
                mock.calls.push(Called {
                    ticket,
                    target,
                    payload,
                    acting,
                    carried: false,
                });
                HostReply::Ticket(ticket)
            }
            HostOp::Carry {
                target,
                payload,
                account,
            } => {
                let ticket = mock.next_ticket;
                mock.next_ticket += 1;
                mock.calls.push(Called {
                    ticket,
                    target,
                    payload,
                    acting: Some(account),
                    carried: true,
                });
                HostReply::Ticket(ticket)
            }
            HostOp::Defer => match env.cause {
                Cause::Call { ticket } => {
                    mock.deferred = true;
                    HostReply::Ticket(ticket)
                }
                _ => HostReply::Refused(abi::Refusal::new(
                    code::WRONG_STATE,
                    "this run answers no call",
                )),
            },
            HostOp::Resume {
                frame,
                ticket,
                answer,
            } => {
                let from_the_role = env.roles.get(role::AWAITS) == Some(&env.program);
                if !from_the_role {
                    return HostReply::Refused(abi::Refusal::new(
                        code::UNAUTHORIZED,
                        "only the awaits role resumes a frame",
                    ));
                }
                let resuming = mock.resumes.iter().any(|resumed| resumed.frame == frame);
                if resuming {
                    return HostReply::Refused(abi::Refusal::new(
                        code::NOT_FOUND,
                        format!("frame {frame} is not parked"),
                    ));
                }
                let answer = answer.map_err(crate::kernel::error_from);
                mock.resumes.push(Resumed {
                    frame,
                    ticket,
                    answer,
                });
                HostReply::Done
            }
            HostOp::Query { .. } | HostOp::Resource { .. } => unreachable!("answered above"),
            // reachable once core appends a host op this mock has no arm for yet
            #[allow(unreachable_patterns)]
            _ => HostReply::Refused(abi::Refusal::new(
                code::UNSUPPORTED,
                "MockHost does not model this host op yet",
            )),
        }
    }

    fn put(&self, env: &Env, put: abi::Put<'_>) -> HostReply {
        let id = match blob_id(put.hash, put.kind, put.body) {
            Ok(id) => id,
            Err(error) => return HostReply::Refused(crate::kernel::refusal_from(error)),
        };
        let mut mock = self.borrow_mut();
        let is_known = || {
            let mut chain = mock.held_on_the_chain.iter();
            mock.holders.contains_key(&id) || chain.any(|holding| holding.holds(&id))
        };
        let unknown = mock.blobs.contains_key(&id) && !is_known();
        let blob = Blob {
            kind: put.kind.to_owned(),
            body: put.body.to_vec(),
        };
        mock.blobs.insert(id, blob);
        if !unknown {
            mock.holders.entry(id).or_default();
        }
        match put.line {
            None => {
                if let Some(held) = mock.holders.get_mut(&id) {
                    held.insert(env.program.clone());
                }
            }
            Some(line) => {
                mock.hold_on(&env.program, line.to_vec(), id);
            }
        }
        HostReply::BlobId(id)
    }

    pub fn take_calls(&self) -> Vec<Called> {
        std::mem::take(&mut self.borrow_mut().calls)
    }

    pub fn take_logged(&self) -> Vec<String> {
        std::mem::take(&mut self.borrow_mut().logged)
    }

    pub fn take_deferred(&self) -> bool {
        std::mem::take(&mut self.borrow_mut().deferred)
    }

    pub fn take_resumes(&self) -> Vec<Resumed> {
        std::mem::take(&mut self.borrow_mut().resumes)
    }
}

fn served_to_a_placed_run(op: &HostOp) -> bool {
    match op {
        HostOp::Query { request, .. } => abi::decode::<abi::Scan>(request).is_ok(),
        HostOp::Output(_) | HostOp::Crypto(_) | HostOp::BlobGet(_) | HostOp::Await { .. } => true,
        _ => false,
    }
}

impl MockState {
    fn held(&self, id: &BlobId) -> Option<&Blob> {
        let held = self.blobs.get(id)?;
        Some(held)
    }

    fn keeper(&self, program: &ProgramId, id: &BlobId) -> Option<Keeper> {
        if self.stowed.get(id).is_some_and(Stowed::unread) {
            return Some(Keeper::Storages);
        }
        let blob = self.held(id).filter(|_| self.storage)?;
        let said = (program.clone(), blob.kind.clone());
        self.unread.contains(&said).then_some(Keeper::Members)
    }

    fn stow(&mut self, Unstowed { id, kind, len }: Unstowed, height: u64) {
        let Some(holders) = self.holders.get(&id) else {
            return;
        };
        let says = |holder: &ProgramId| self.unread.contains(&(holder.clone(), kind.clone()));
        if holders.is_empty() || !holders.iter().all(says) {
            return;
        }
        let stowed = Stowed {
            kind,
            len,
            since: height,
            holding: HeldAs::Unread,
        };
        self.stowed.insert(id, stowed);
    }

    fn hold_on(&mut self, program: &ProgramId, line: Vec<u8>, id: BlobId) {
        if let Some(old) = self
            .lines
            .insert((program.clone(), line), id)
            .filter(|old| *old != id)
        {
            self.let_go(&old);
        }
    }

    pub(crate) fn holding(&self) -> Holding {
        Holding {
            holders: self.holders.clone(),
            lines: self.lines.clone(),
        }
    }

    fn let_go(&mut self, id: &BlobId) {
        let unheld = self.holders.get(id).is_some_and(BTreeSet::is_empty);
        let on_a_line = self.lines.values().any(|held| held == id);
        if unheld && !on_a_line {
            self.holders.remove(id);
            self.blobs.remove(id);
            self.stowed.remove(id);
            self.went.insert(*id);
        }
    }

    fn touch(&mut self, key: &[u8], claim: Option<String>) {
        let existed = self.state.contains_key(key);
        let touch = self.touched.entry(key.to_vec()).or_insert(Touch {
            existed,
            claimed: None,
        });
        if claim.is_some() {
            touch.claimed = claim;
        }
    }

    fn committed(&self) -> &Rows {
        (self.committed_before_the_prediction.as_ref()).unwrap_or(&self.state)
    }
}

fn scanned(state: &Rows, range: &Range) -> Vec<Entry> {
    let ends_before_it_starts = range.end.as_ref().is_some_and(|end| *end < range.start);
    if ends_before_it_starts {
        return Vec::new();
    }
    let start = Bound::Included(range.start.as_slice());
    let end = range
        .end
        .as_deref()
        .map_or(Bound::Unbounded, Bound::Excluded);
    let admitted = state.range::<_, [u8]>((start, end));
    let taken_before_the_limit_is_checked = range
        .limit
        .map_or(usize::MAX, |limit| limit.max(1) as usize);
    let entry = |(key, value): (&Vec<u8>, &Vec<u8>)| Entry {
        key: key.clone(),
        value: value.clone(),
    };
    if range.order == Order::Descending {
        let last_first = admitted.rev();
        last_first
            .take(taken_before_the_limit_is_checked)
            .map(entry)
            .collect()
    } else {
        admitted
            .take(taken_before_the_limit_is_checked)
            .map(entry)
            .collect()
    }
}

impl Env {
    /// Sent by the chain itself, as genesis and the kernel's own calls are:
    /// the most trusted frame, which no person's write ever is.
    pub fn root(self) -> Env {
        Env {
            origin: Origin::Root,
            sender: Some(Principal::Root),
            ..self
        }
    }

    /// Signed by `key`, acting as `account`: the account identity says the
    /// key holds, or `None` for a key that holds none (a write refuses it).
    pub fn signed(self, key: impl Into<Vec<u8>>, account: Option<AccountNumber>) -> Env {
        Env {
            origin: Origin::Signed(key.into()),
            sender: account.map(Principal::Account),
            ..self
        }
    }

    /// Sent by `program` (a message it emitted), acting as `account`, the
    /// account identity registered for it.
    pub fn from_program(
        self,
        program: impl Into<ProgramId>,
        account: Option<AccountNumber>,
    ) -> Env {
        Env {
            origin: Origin::Program(program.into()),
            sender: account.map(Principal::Account),
            ..self
        }
    }
}

/// The host's framing: `<kind> <len>\0<body>`, hashed whole.
pub fn blob_id(hash: HashKind, kind: &str, body: &[u8]) -> Result<BlobId, Error> {
    let framed = blob::frame(kind, body).map_err(crate::kernel::error_from)?;
    id_of(hash, &framed)
}

fn id_of(hash: HashKind, framed: &[u8]) -> Result<BlobId, Error> {
    blob::id_of(hash, framed).map_err(|collision| crate::kernel::error_from(collision.into()))
}

#[cfg(test)]
mod tests {
    mod answering;
    mod attachment;
    mod scan;
    use super::*;
    use crate::Program;

    struct Echo;

    impl Program for Echo {
        const NAME: &'static str = "echo";
        type Op = ();
        type Query = ();
        type Reply = (Origin, u64);

        fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
            Ok(())
        }

        fn query(ctx: &QueryCtx, (): ()) -> Result<(Origin, u64), Error> {
            Ok((ctx.env().origin.clone(), ctx.env().height))
        }
    }

    #[test]
    fn a_test_frame_acts_as_a_person_unless_it_says_root() {
        let host = MockHost::default();
        assert_eq!(host.exec(MockHost::env("m")).sender_account().unwrap(), 1);
        let chain = host.exec(MockHost::env("m").root());
        assert_eq!(chain.sender_account().unwrap_err().code, code::UNAUTHORIZED);
    }

    #[test]
    fn an_op_reads_its_frames_client_and_a_query_reads_none_as_on_the_host() {
        let host = MockHost::default();
        host.borrow_mut().client = Some("ducktape-app/1".into());
        let op = host.exec(MockHost::env("m"));
        assert_eq!(op.client().as_deref(), Some("ducktape-app/1"));
        assert_eq!(host.query(MockHost::env("m")).client(), None);
    }

    #[test]
    fn a_placed_host_refuses_what_a_halos_host_serves_no_placed_run() {
        let host = MockHost::placed();
        let env = MockHost::env("m");
        let id = blob_id(HashKind::Sha256, "part", b"x").unwrap();
        let refused = |op: HostOp| match host.serve(&env, true, op) {
            HostReply::Refused(refusal) => refusal.reason == code::UNSUPPORTED,
            _ => false,
        };
        assert!(refused(HostOp::BlobStat(id)));
        assert!(refused(HostOp::BlobRead {
            id,
            offset: 0,
            len: 1
        }));
        assert!(refused(HostOp::Client));
        assert!(refused(HostOp::Get(b"k".to_vec())));
        let asks = |request: Vec<u8>| HostOp::Query {
            program: "shop".into(),
            request,
        };
        assert!(refused(asks(abi::encode(&"what it answers to a query"))));
        assert!(!refused(asks(abi::encode(&abi::Scan::range("k", None)))));
        assert!(!refused(HostOp::BlobGet(id)));
        assert!(!refused(HostOp::Crypto(CryptoOp::Sha256(Vec::new()))));
    }

    #[test]
    fn a_sibling_answers_as_the_host_asks_it() {
        let (asker, echo) = (MockHost::default(), MockHost::default());
        asker.sibling::<Echo>("echo", &echo);
        let ctx = asker.query(Env {
            height: 5,
            ..MockHost::env("chat")
        });
        let answer: (Origin, u64) = ctx.query("echo", &()).unwrap();
        assert_eq!(answer, (Origin::Program("chat".into()), 5));
        let unknown = ctx.query_raw("nobody", Vec::new()).unwrap_err();
        assert_eq!(unknown.code, code::UNKNOWN_PROGRAM);
    }
    #[test]
    fn a_blob_goes_once_no_program_that_put_it_holds_it() {
        let host = MockHost::default();
        let put = |program: &str, body: &[u8]| {
            let ctx = host.exec(MockHost::env(program));
            ctx.blob_put(HashKind::Sha256, "part", body.to_vec())
                .unwrap()
        };
        let release = |program: &str, id| host.exec(MockHost::env(program)).blob_release(id);
        let id = put("harness", b"same");
        assert_eq!(put("files", b"same"), id);
        release("harness", id);
        assert!(
            host.borrow().blobs.contains_key(&id),
            "files holds it still"
        );
        release("chat", id);
        assert!(host.borrow().blobs.contains_key(&id), "chat never put it");
        release("files", id);
        assert!(!host.borrow().blobs.contains_key(&id));

        let unknown = blob_id(HashKind::Sha256, "part", b"from before").unwrap();
        let before = Blob {
            kind: "part".into(),
            body: b"from before".to_vec(),
        };
        host.borrow_mut().blobs.insert(unknown, before);
        assert_eq!(put("harness", b"from before"), unknown);
        release("harness", unknown);
        assert!(
            host.borrow().blobs.contains_key(&unknown),
            "a blob whose holders are unknown is never released"
        );
    }

    #[test]
    fn a_put_on_a_line_holds_its_blob_until_a_newer_put_there_or_a_release() {
        let host = MockHost::default();
        let on = |program: &str, body: &[u8], line: &[u8]| {
            let ctx = host.exec(MockHost::env(program));
            ctx.blob_put_on(HashKind::Sha256, "file", body.to_vec(), line.to_vec())
                .unwrap()
        };
        let kept = |body: &[u8]| {
            let id = blob_id(HashKind::Sha256, "file", body).unwrap();
            host.borrow().blobs.contains_key(&id)
        };
        let release = |program: &str, body: &[u8]| {
            let id = blob_id(HashKind::Sha256, "file", body).unwrap();
            host.exec(MockHost::env(program)).blob_release(id)
        };
        let release_lines = |program: &str, prefix: &[u8]| {
            host.exec(MockHost::env(program))
                .blob_release_lines(prefix.to_vec())
        };

        on("files", b"v1", b"a");
        on("files", b"v2", b"a");
        assert_eq!(
            (kept(b"v1"), kept(b"v2")),
            (false, true),
            "a newer put on a lets v1 go"
        );

        on("files", b"v2", b"b");
        on("files", b"v3", b"a");
        assert!(kept(b"v2"), "line b still holds what line a let go of");
        release("files", b"v2");
        assert!(!kept(b"v2"), "a release lets go on every line");

        on("files", b"w", b"c");
        let alone = host.exec(MockHost::env("files"));
        alone
            .blob_put(HashKind::Sha256, "file", b"w".to_vec())
            .unwrap();
        on("files", b"w2", b"c");
        assert!(kept(b"w"), "its own put still holds it");
        on("forge", b"x", b"c");
        on("files", b"x", b"d");
        on("files", b"x2", b"d");
        assert!(kept(b"x"), "forge holds x on its own line c");

        on("files", b"s1", b"scratch/b/1");
        on("files", b"s2", b"scratch/bc");
        on("files", b"s3", b"scratch/b0");
        on("files", b"s4", b"scratch/b/2");
        on("files", b"s4", b"kept/s4");
        on("forge", b"s5", b"scratch/b/1");
        release_lines("files", b"scratch/b/");
        assert_eq!(
            [&b"s1"[..], b"s2", b"s3", b"s4", b"s5"].map(kept),
            [false, true, true, true, true],
            "a prefix lets go of the caller's lines under it and no others"
        );
        release_lines("files", b"scratch/b");
        assert_eq!(
            [&b"s2"[..], b"s3"].map(kept),
            [false, false],
            "a prefix is bytes, not a folder"
        );
        release_lines("files", b"");
        assert_eq!(
            [&b"s4"[..], b"v3", b"w", b"x", b"s5"].map(kept),
            [false, false, true, true, true],
            "an empty prefix lets go of every line; a blob held alone or by another stays"
        );
        assert!(
            host.borrow()
                .lines
                .keys()
                .all(|(holder, _)| holder == "forge")
        );
    }

    #[test]
    fn a_put_with_no_line_sends_the_bytes_a_node_before_lines_reads() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("harness"));
        ctx.blob_put(HashKind::Sha256, "part", b"x".to_vec())
            .unwrap();
        ctx.blob_put_on(HashKind::Sha256, "part", b"x".to_vec(), b"l".to_vec())
            .unwrap();
        let alone = [&[6u8, 0, 4, 0, 0, 0][..], b"part", &[1, 0, 0, 0], b"x"].concat();
        let on = [alone.as_slice(), &[1, 0, 0, 0], b"l"].concat();
        let on = [&[23u8][..], &on[1..]].concat();
        assert_eq!(host.borrow().puts, vec![alone, on]);
    }

    #[test]
    fn a_sha1_blob_gets_git_s_id_and_a_shattered_half_is_refused() {
        let hello = blob_id(HashKind::Sha1, "blob", b"hello\n").unwrap();
        assert_eq!(
            abi::hex(hello.digest()),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        for half in [
            include_bytes!("../fixtures/shattered-1.bin"),
            include_bytes!("../fixtures/shattered-2.bin"),
        ] {
            let refused = id_of(HashKind::Sha1, half).unwrap_err();
            assert_eq!(refused.code, code::INVALID_INPUT);
            assert!(
                refused
                    .message
                    .contains("f92d74e3874587aaf443d1db961d4e26dde13e9c"),
                "{}",
                refused.message
            );
        }
    }
}
