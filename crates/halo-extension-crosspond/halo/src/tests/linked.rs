//! Two networks' relays run whole against each other: each network is crosspond on a MockChain with
//! its closes in core's own logs, and this drives the calls each relay's runs make, a head at a
//! time, the lane between them in memory.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use abi::prove::{Changes, Prove};
use abi::role::{self, halo};
use abi::{BlobId, NetworkId};
use borsh::{BorshDeserialize, BorshSerialize};
use crosspond::Crosspond;
use crosspond_contract::{CertificateKind, Link, LinkId, Op, Query, Relay, Reply, Status, Version};
use crosspond_rig::{Clocked, Context, Network, Runner as _, Writes, seat_keys};
use program::awaiting::{Step, Suspended, resume, start};
use program::{
    Blob, Called, Cause, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Roles,
    Scheme, Ticket,
};

use crate::wire::{Frames, Letter, Meta};

const CROSSPOND: &str = "crosspond";
const BOARD: &str = "board";
const BLOBS: &str = "blobs";
const PORT: &str = "chat";
const PACKS: &str = "crosspond/packs";
const VALIDATORS: &str = "valset";
const EPOCH_LENGTH: u64 = 4;
const PAGE: u64 = 1024;
const USER: [u8; 32] = [0x75; 32];

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
enum Note {
    Post(String),
    Carried(crosspond_contract::Carried),
    Later(String),
    Settle(u64),
}

struct Board;

const POSTS: store::Item<Vec<String>> = store::Item::new("posts");

impl Program for Board {
    const NAME: &'static str = BOARD;
    type Op = Note;
    type Query = ();
    type Reply = Vec<String>;

    fn execute(ctx: &ExecCtx, note: Note) -> Result<(), Error> {
        let line = match note {
            Note::Post(text) => text,
            Note::Carried(carried) => format!("carried {:?}", carried.state),
            Note::Later(text) => {
                let Cause::Message(id) = &ctx.env().cause else {
                    panic!("a packet runs as a message of crosspond's");
                };
                let message = id.seq;
                ctx.emit(CROSSPOND, &Op::Later { message }, program::Reply::None);
                format!("{message} {text}")
            }
            Note::Settle(message) => {
                let result = Ok(Vec::new());
                ctx.emit(
                    CROSSPOND,
                    &Op::Settle { message, result },
                    program::Reply::None,
                );
                return Ok(());
            }
        };
        let mut posts = POSTS.get(ctx)?.unwrap_or_default();
        posts.push(line);
        POSTS.put(ctx, &posts);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<String>, Error> {
        Ok(POSTS.get(ctx)?.unwrap_or_default())
    }
}

fn verify(scheme: Scheme, key: &[u8], namespace: &[u8], message: &[u8], signature: &[u8]) -> bool {
    scheme == Scheme::Ed25519
        && keyscheme::KeyScheme::Ed25519.verify(key, namespace, message, signature)
}

fn seated(id: NetworkId) -> MockChain {
    let roles: Roles = MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (role::CROSSPOND.to_owned(), CROSSPOND.to_owned()),
            (PORT.to_owned(), BOARD.to_owned()),
            (PACKS.to_owned(), BOARD.to_owned()),
        ])
        .collect();
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<valset::Valset>(VALIDATORS);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    let crosspond = chain.seat_awaiting::<Crosspond>(CROSSPOND);
    crosspond.borrow_mut().verifier = Some(Box::new(verify));
    chain.seat::<Board>(BOARD);
    chain.seat::<crosspond_rig::halo::Halo>(halo_contract::PROGRAM);
    let genesis = valset::Genesis {
        validators: vec![valset::Member {
            key: vec![1; 32],
            address: None,
            halo: String::new(),
        }],
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init(VALIDATORS, &genesis).unwrap();
    for program in [CROSSPOND, BOARD] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let ask = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, ask).unwrap();
    }
    let create = identity::Op::Create {
        name: "alice".into(),
        scheme: Scheme::Ed25519,
    };
    chain
        .submit(Origin::Signed(USER.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    chain.init(CROSSPOND, &id).unwrap();
    chain
}

type State = BTreeMap<Vec<u8>, Vec<u8>>;

struct Side {
    name: &'static str,
    id: NetworkId,
    seeds: Vec<u64>,
    key: Vec<u8>,
    chain: MockChain,
    log: Network,
    closed: State,
    height: u64,
    blobs: BTreeMap<BlobId, Blob>,
    locks: BTreeMap<Vec<u8>, usize>,
    holding: Option<usize>,
    refuses: fn(&Op) -> bool,
    refused: Vec<(Op, Error)>,
}

impl Side {
    fn vote(&self, op: &Op) -> Vec<u8> {
        let voted = Origin::Program(VALIDATORS.into());
        self.chain.submit(voted, CROSSPOND, op).unwrap()
    }

    fn by_board(&self, op: &Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Program(BOARD.into()), CROSSPOND, op)
    }

    fn state(&self) -> State {
        self.chain.host(CROSSPOND).borrow().state.clone()
    }

    fn ask(&self, query: &Query) -> Reply {
        self.chain.query(CROSSPOND, query).unwrap()
    }

    fn link(&self, link: LinkId) -> Link {
        match self.ask(&Query::Link { link }) {
            Reply::Link(Some(row)) => row,
            other => panic!("no link {link}: {other:?}"),
        }
    }

    fn status(&self, to: LinkId, seq: u64) -> Option<Status> {
        match self.ask(&Query::Status { to, seq }) {
            Reply::Status(status) => status,
            other => panic!("no status: {other:?}"),
        }
    }

    fn relays(&self, link: LinkId) -> Vec<Vec<u8>> {
        let asked = Query::Relays {
            after: None,
            limit: None,
        };
        let Reply::Relays { relays, .. } = self.ask(&asked) else {
            panic!("crosspond answered Relays with another reply");
        };
        relays
            .into_iter()
            .filter(|(of, _)| *of == link)
            .flat_map(|(_, relays)| relays)
            .map(|relay| relay.key)
            .collect()
    }

    fn ports(&self) -> BTreeMap<String, Vec<LinkId>> {
        match self.ask(&Query::Ports) {
            Reply::Ports(ports) => ports,
            other => panic!("no ports: {other:?}"),
        }
    }

    fn posts(&self) -> Vec<String> {
        self.chain.query(BOARD, &()).unwrap()
    }

    fn post(&self, to: LinkId, text: &str) -> u64 {
        self.send(to, &Note::Post(text.into()))
    }

    fn send(&self, to: LinkId, note: &Note) -> u64 {
        let send = Op::Send {
            to,
            port: PORT.into(),
            op: abi::encode(note),
            deadline: None,
        };
        let sent = self
            .chain
            .submit(Origin::Signed(USER.to_vec()), CROSSPOND, &send)
            .unwrap();
        abi::decode(&sent).unwrap()
    }

    fn forgets(&self, key: &[u8]) {
        let crosspond = self.chain.host(CROSSPOND);
        let held = crosspond.borrow_mut().state.remove(key);
        assert!(held.is_some(), "{} holds no such row", self.name);
    }

    fn reads_only(&self, known: Version) {
        let letters = Op::Letters {
            link: LINK,
            known: vec![known],
            met: Some(known),
        };
        let signed = Origin::Signed(self.key.clone());
        self.chain.submit(signed, CROSSPOND, &letters).unwrap();
    }

    fn halos(&mut self, key: &[u8]) {
        self.key = key.to_vec();
        crosspond_rig::halo::place(&self.chain, key);
        self.vote(&Op::Halos {
            halos: vec![relay(key)],
        });
    }

    fn holds(&mut self, kind: &str, body: &[u8]) -> BlobId {
        let id = self.chain.put_blob(kind, body.to_vec()).unwrap();
        let blob = Blob {
            kind: kind.to_owned(),
            body: body.to_vec(),
        };
        self.blobs.insert(id, blob);
        id
    }

    fn held(&self, asked: &[u8]) -> Vec<u8> {
        let blob::contract::Query::Held { blob } = abi::decode(asked).unwrap() else {
            panic!("a relay asks blobs only whether one is held");
        };
        let holding = self.blobs.get(&blob).map(|held| {
            let body = held.body.len() as u64;
            blob::contract::Holding {
                bundle: 1,
                kind: held.kind.clone(),
                len: blob::header(&held.kind, body).len() as u64 + body,
                since: 1,
            }
        });
        abi::encode(&blob::contract::Reply::Held(holding))
    }
}

fn delivers(op: &Op) -> bool {
    matches!(op, Op::DeliverProven { .. } | Op::DeliverCarded { .. })
}

fn relay(key: &[u8]) -> Relay {
    Relay {
        key: key.to_vec(),
        at: "relay.example:9100".into(),
    }
}

struct End {
    side: usize,
    inbox: VecDeque<Vec<u8>>,
    finished: bool,
    carries_letters: bool,
}

struct Run {
    side: usize,
    host: MockHost,
    parked: Option<Suspended>,
    calls: VecDeque<Called>,
    ends: Vec<halo::StreamId>,
}

struct Rig {
    sides: Vec<Side>,
    ends: Vec<End>,
    runs: Vec<Run>,
    silent: BTreeSet<Vec<u8>>,
    wrote: Vec<(usize, Letter)>,
    opened: usize,
}

const STREAMS: usize = 64;
const HERE: usize = 0;
const THERE: usize = 1;

impl Rig {
    async fn linked(context: &Context) -> Rig {
        let mut rig = Rig {
            sides: Vec::new(),
            ends: Vec::new(),
            runs: Vec::new(),
            silent: BTreeSet::new(),
            wrote: Vec::new(),
            opened: 0,
        };
        rig.found(context, "here", 1).await;
        rig.found(context, "there", 2).await;
        rig.link(HERE, THERE, 1);
        rig.link(THERE, HERE, 1);
        rig
    }

    async fn found(&mut self, context: &Context, name: &'static str, number: u8) {
        let seeds: Vec<u64> = (0..4).map(|seat| u64::from(number) * 10 + seat).collect();
        let log = Network::founded(context, name, &seeds, EPOCH_LENGTH).await;
        let id = [number; 32];
        let mut side = Side {
            name,
            id,
            seeds,
            key: Vec::new(),
            chain: seated(id),
            log,
            closed: State::new(),
            height: 1,
            blobs: BTreeMap::new(),
            locks: BTreeMap::new(),
            holding: None,
            refuses: |_| false,
            refused: Vec::new(),
        };
        side.halos(&[0x40 + number; 32]);
        self.sides.push(side);
    }

    fn link(&self, from: usize, to: usize, peer: LinkId) -> LinkId {
        let (here, there) = (&self.sides[from], &self.sides[to]);
        let opened = here.vote(&Op::Open {
            network: there.id,
            name: there.name.into(),
            epoch_length: EPOCH_LENGTH,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: seat_keys(&there.seeds),
            peer: Some(peer),
        });
        let link: LinkId = abi::decode(&opened).unwrap();
        here.vote(&Op::Relays {
            link,
            relays: vec![relay(&there.key)],
        });
        let ported = here.ports().get(PORT).cloned().unwrap_or_default();
        for role in [PORT, PACKS] {
            here.vote(&Op::Port {
                role: role.into(),
                from: [ported.clone(), vec![link]].concat(),
            });
        }
        link
    }

    async fn close(&mut self, side: usize) {
        self.close_with(side, 0).await;
    }

    async fn close_with(&mut self, side: usize, others: u64) {
        let side = &mut self.sides[side];
        let opening = (side.height / EPOCH_LENGTH + 1) * EPOCH_LENGTH;
        side.chain.at(opening, opening * 1_000);
        side.height = opening;
        let now = side.state();
        let mut writes = Writes::new();
        for (key, value) in &now {
            if side.closed.get(key) != Some(value) {
                writes.insert(key.clone(), Some(value.clone()));
            }
        }
        for key in side.closed.keys().filter(|key| !now.contains_key(*key)) {
            writes.insert(key.clone(), None);
        }
        for other in 0..others {
            let key = format!("zz/{opening}/{other}").into_bytes();
            writes.insert(key, Some(Vec::new()));
        }
        side.log.close(opening, &writes).await;
        side.closed = now;
    }

    async fn head(&mut self, side: usize) {
        let height = {
            let side = &mut self.sides[side];
            side.height += 1;
            side.chain.at(side.height, side.height * 1_000);
            side.height
        };
        if self.sides[side].holding.is_some() {
            return;
        }
        self.opened = 0;
        self.spawn(
            side,
            &halo::Event::Head {
                since: height - 1,
                height,
            },
        );
        self.pump().await;
    }

    async fn round(&mut self) {
        for side in 0..self.sides.len() {
            self.close(side).await;
        }
        for side in 0..self.sides.len() {
            self.head(side).await;
        }
    }

    async fn rounds(&mut self, count: usize) {
        for _ in 0..count {
            self.round().await;
        }
    }

    fn spawn(&mut self, side: usize, event: &halo::Event) -> usize {
        let of = &self.sides[side];
        let host = MockHost::placed();
        let rows = of.chain.host(CROSSPOND).clone();
        {
            let mut mock = host.borrow_mut();
            mock.verifier = Some(Box::new(verify));
            mock.blobs = of.blobs.clone();
            let read = move |_, request: &[u8]| {
                let scan = abi::decode(request).map_err(program::kernel::error_from)?;
                Ok(abi::encode(&scanned(&rows.borrow().state, scan)))
            };
            mock.siblings.insert(CROSSPOND.into(), Box::new(read));
        }
        let exec = host.exec(of.chain.env(CROSSPOND));
        let at = self.runs.len();
        self.runs.push(Run {
            side,
            host,
            parked: None,
            calls: VecDeque::new(),
            ends: Vec::new(),
        });
        let step = start::<crate::CrosspondHalo>(exec, &abi::encode(event));
        self.stepped(at, step);
        at
    }

    fn stepped(&mut self, at: usize, step: Step) {
        let run = &mut self.runs[at];
        run.calls.extend(run.host.take_calls());
        match step {
            Step::Parked(suspended) => run.parked = Some(suspended),
            Step::Done(_) => {
                run.calls.clear();
                let (side, ends) = (run.side, std::mem::take(&mut run.ends));
                for end in ends {
                    self.other(end).finished = true;
                }
                let side = &mut self.sides[side];
                side.locks.retain(|_, holder| *holder != at);
                if side.holding == Some(at) {
                    side.holding = None;
                }
            }
        }
    }

    async fn pump(&mut self) {
        loop {
            let mut moved = false;
            let mut at = 0;
            while at < self.runs.len() {
                for call in std::mem::take(&mut self.runs[at].calls) {
                    if self.runs[at].parked.is_none() {
                        break;
                    }
                    match self.answer(at, &call).await {
                        Some(answer) => {
                            moved = true;
                            self.resume(at, call.ticket, answer);
                        }
                        None => self.runs[at].calls.push_back(call),
                    }
                }
                at += 1;
            }
            if !moved {
                return;
            }
        }
    }

    fn resume(&mut self, at: usize, ticket: Ticket, answer: Result<Vec<u8>, Error>) {
        let run = &mut self.runs[at];
        let Some(parked) = run.parked.take() else {
            return;
        };
        let side = &self.sides[run.side];
        run.host.borrow_mut().blobs = side.blobs.clone();
        let step = resume(parked, side.chain.env(CROSSPOND), ticket, answer);
        self.stepped(at, step);
    }

    fn other(&mut self, end: halo::StreamId) -> &mut End {
        &mut self.ends[(end ^ 1) as usize]
    }

    async fn answer(&mut self, at: usize, call: &Called) -> Option<Result<Vec<u8>, Error>> {
        let of = self.runs[at].side;
        let payload = &call.payload;
        let side = &mut self.sides[of];
        Some(match call.target.as_str() {
            halo::SUBMIT | halo::LAND => {
                let (program, op): (String, Vec<u8>) = abi::decode(payload).unwrap();
                let signed = Origin::Signed(side.key.clone());
                let ran = match (side.refuses)(&abi::decode(&op).unwrap()) {
                    true => Err(program::wrong_state("this network refuses it")),
                    false => side.chain.submit_raw(signed, program, &op),
                };
                if let Err(error) = &ran {
                    side.refused
                        .push((abi::decode(&op).unwrap(), error.clone()));
                }
                match call.target == halo::LAND {
                    true => ran,
                    false => Ok(Vec::new()),
                }
            }
            halo::PROVE => {
                let asked: Prove = abi::decode(payload).unwrap();
                let proved = side.log.proved(asked).await;
                proved
                    .map(|proved| abi::encode(&proved))
                    .ok_or_else(|| program::wrong_state("nothing is closed yet"))
            }
            halo::PROVE_CHANGES => Ok(abi::encode(&Changes {
                changes: Vec::new(),
                next: None,
            })),
            halo::PLACEMENT => Ok(abi::encode(&halo::Placement {
                id: 1,
                node: side.key.clone(),
                program: CROSSPOND.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: 0,
                since: 0,
            })),
            halo::HOLD => {
                side.holding = Some(at);
                Ok(abi::encode(&()))
            }
            halo::LOCK => match abi::decode(payload).unwrap() {
                halo::LockAsk::Take { name } => {
                    let busy = side.locks.contains_key(&name);
                    side.locks.entry(name).or_insert(at);
                    Ok(abi::encode(&match busy {
                        true => halo::Lock::Busy,
                        false => halo::Lock::Taken,
                    }))
                }
                halo::LockAsk::Release { name } => {
                    side.locks.remove(&name);
                    Ok(abi::encode(&()))
                }
            },
            halo::QUERY => {
                let asked: halo::QueryAsk = abi::decode(payload).unwrap();
                match asked.program == BLOBS {
                    true => Ok(side.held(&asked.query)),
                    false => side.chain.query_bytes(&asked.program, &asked.query),
                }
            }
            halo::BLOBS => {
                let ask: halo::BlobsAsk = abi::decode(payload).unwrap();
                let put: Vec<BlobId> = ask
                    .blobs
                    .iter()
                    .map(|(kind, body)| side.holds(kind, body))
                    .collect();
                Ok(abi::encode(&put))
            }
            halo::LANE => return self.lane(at, abi::decode(payload).unwrap()),
            other => panic!("the relay called {other}, which this rig answers nothing for"),
        })
    }

    fn lane(&mut self, at: usize, ask: halo::LaneAsk) -> Option<Result<Vec<u8>, Error>> {
        Some(match ask {
            halo::LaneAsk::Open { lane, to, meta, .. } => {
                if self.silent.contains(&to) {
                    return None;
                }
                let Some(side) = self.sides.iter().position(|side| side.key == to) else {
                    return Some(Err(program::wrong_state("no node answers at that key")));
                };
                self.opened += 1;
                let ends = self.opened < STREAMS;
                assert!(
                    ends,
                    "one head has the relays answer each other without end"
                );
                let from = self.runs[at].side;
                let carries_letters = matches!(abi::decode(&meta), Ok(Meta::Message { .. }));
                let mine = self.ends.len() as u64;
                for side in [from, side] {
                    self.ends.push(End {
                        side,
                        inbox: VecDeque::new(),
                        finished: false,
                        carries_letters,
                    });
                }
                self.runs[at].ends.push(mine);
                let arrived = halo::Arrived::Opened {
                    stream: mine + 1,
                    from: self.sides[from].key.clone(),
                    meta,
                };
                let there = self.spawn(side, &halo::Event::Lane { lane, arrived });
                match self.runs[there].parked.is_some() {
                    true => self.runs[there].ends.push(mine + 1),
                    false => self.ends[mine as usize].finished = true,
                }
                Ok(abi::encode(&mine))
            }
            halo::LaneAsk::Read { stream } => {
                let end = &mut self.ends[stream as usize];
                match end.inbox.pop_front() {
                    Some(bytes) => Ok(bytes),
                    None if end.finished => Ok(Vec::new()),
                    None => return None,
                }
            }
            halo::LaneAsk::Write { stream, bytes } => {
                let (by, letters) = {
                    let end = &self.ends[stream as usize];
                    (end.side, end.carries_letters)
                };
                if letters {
                    let mut frames = Frames::default();
                    frames.push(&bytes);
                    let letter = frames.next::<Letter>().unwrap();
                    self.wrote.extend(letter.map(|letter| (by, letter)));
                }
                self.other(stream).inbox.push_back(bytes);
                Ok(Vec::new())
            }
            halo::LaneAsk::Finish { stream } => {
                self.other(stream).finished = true;
                Ok(Vec::new())
            }
            halo::LaneAsk::Keep { .. } => Ok(Vec::new()),
            other => panic!("the relay asked its lane {other:?}"),
        })
    }

    async fn only_stand(&mut self, rounds: usize) {
        self.wrote.clear();
        self.rounds(rounds).await;
        for side in [HERE, THERE] {
            let mut stood = 0;
            for (_, letter) in self.wrote.iter().filter(|(by, _)| *by == side) {
                let stands =
                    matches!(letter, Letter::Land(op) if matches!(**op, Op::Reported { .. }));
                assert!(stands, "side {side} says again {letter:.80?}");
                stood += 1;
            }
            assert!(
                stood <= rounds,
                "side {side} wrote {stood} in {rounds} rounds"
            );
        }
    }

    fn unrefused(&self) {
        for side in &self.sides {
            let refused: Vec<String> = side
                .refused
                .iter()
                .map(|(op, error)| format!("{op:.60?}: {error:?}"))
                .collect();
            assert!(refused.is_empty(), "{} refused {refused:#?}", side.name);
        }
    }
}

fn scanned(state: &State, scan: abi::Scan) -> halo::Rows {
    let below = |key: &Vec<u8>| scan.hi.as_ref().is_none_or(|hi| key < hi);
    let mut rows: Vec<halo::Row> = state
        .range(scan.lo.clone()..)
        .take_while(|(key, _)| below(key))
        .map(|(key, value)| halo::Row {
            key: key.clone(),
            value: value.clone(),
        })
        .collect();
    if scan.reverse {
        rows.reverse();
    }
    if let Some(limit) = scan.limit {
        rows.truncate(usize::try_from(limit).unwrap());
    }
    halo::Rows { rows, next: None }
}

fn run(test: impl AsyncFnOnce(Rig)) {
    Clocked::default().start(|context| async move {
        test(Rig::linked(&context).await).await;
    });
}

const LINK: LinkId = 1;

#[test]
fn two_ends_carry_a_packet_and_its_ack_and_then_tell_only_where_they_stand() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let seq = rig.sides[HERE].post(LINK, "hello");
        rig.rounds(4).await;
        assert_eq!(rig.sides[THERE].posts(), ["hello"]);
        assert!(matches!(
            rig.sides[HERE].status(LINK, seq),
            Some(Status::Done(Ok(_)))
        ));
        rig.unrefused();
        rig.rounds(3).await;
        rig.only_stand(3).await;
    });
}

#[test]
fn two_ends_that_each_owe_the_other_write_once_a_head_and_answer_only_what_is_asked() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].post(LINK, "from here");
        rig.sides[THERE].post(LINK, "from there");
        rig.wrote.clear();
        rig.round().await;
        let carries = |letter: &Letter| matches!(letter, Letter::Land(op) if delivers(op));
        let by: Vec<usize> = rig
            .wrote
            .iter()
            .filter(|(_, letter)| carries(letter))
            .map(|(by, _)| *by)
            .collect();
        assert_eq!(by, [HERE, THERE]);
        assert_eq!(rig.sides[THERE].posts(), ["from here"]);
        assert_eq!(rig.sides[HERE].posts(), ["from there"]);
    });
}

#[test]
fn a_packet_answered_later_holds_no_other_and_nothing_is_said_again_while_it_waits() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let waits = rig.sides[HERE].send(LINK, &Note::Later("waits".into()));
        let others = ["one", "two", "three"].map(|text| rig.sides[HERE].post(LINK, text));
        rig.rounds(4).await;
        let done = |rig: &Rig, seq| {
            let status = rig.sides[HERE].status(LINK, seq);
            matches!(status, Some(Status::Done(Ok(_))))
        };
        assert!(others.iter().all(|seq| done(&rig, *seq)));
        assert!(!done(&rig, waits));
        rig.rounds(3).await;
        rig.only_stand(3).await;
        let told = rig.sides[THERE].posts();
        let message = told[0].trim_end_matches(" waits").parse().unwrap();
        let by_its_program = Origin::Signed(USER.to_vec());
        let settle = Note::Settle(message);
        let there = &rig.sides[THERE].chain;
        there.submit(by_its_program, BOARD, &settle).unwrap();
        rig.rounds(4).await;
        assert!(done(&rig, waits));
        rig.unrefused();
    });
}

#[test]
fn a_packet_older_than_any_page_of_the_log_is_proven_and_delivered() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].post(LINK, "an old one");
        rig.close(HERE).await;
        for _ in 0..3 {
            rig.close_with(HERE, PAGE).await;
        }
        rig.rounds(3).await;
        assert_eq!(rig.sides[THERE].posts(), ["an old one"]);
        rig.unrefused();
    });
}

#[test]
fn every_op_a_letter_carries_is_one_the_other_end_takes() {
    run(async |mut rig: Rig| {
        rig.rounds(2).await;
        rig.sides[HERE].post(LINK, "from here");
        rig.sides[THERE].post(LINK, "from there");
        rig.rounds(3).await;
        rig.sides[HERE].halos(&[0x51; 32]);
        rig.rounds(4).await;
        let mut kinds = BTreeSet::new();
        for (_, letter) in &rig.wrote {
            if let Letter::Land(op) = letter {
                assert!(crate::served::landable(op, LINK), "{op:.80?}");
                kinds.insert(abi::encode(op.as_ref())[0]);
            }
        }
        assert!(kinds.len() > 3, "{kinds:?}");
        rig.unrefused();
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        assert_eq!(rig.sides[THERE].link(LINK).refused, None);
        assert_eq!(rig.sides[THERE].posts(), ["from here"]);
        assert_eq!(rig.sides[HERE].posts(), ["from there"]);
    });
}

#[test]
fn a_failed_fetch_ends_with_its_reason_and_is_asked_again() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let body = b"a pack of objects".to_vec();
        let offering = &rig.sides[THERE].chain;
        let blob = offering.put_blob("pack", body.clone()).unwrap();
        let len = body.len() as u64;
        let offer = Op::Offer {
            link: LINK,
            port: PACKS.into(),
            blobs: vec![(blob, len)],
        };
        rig.sides[THERE].by_board(&offer).unwrap();
        let ask = Op::Request {
            link: LINK,
            port: PACKS.into(),
            blob,
            len,
            told: Some(vec![1]),
        };
        rig.sides[HERE].by_board(&ask).unwrap();
        rig.rounds(4).await;
        let told = rig.sides[HERE].posts();
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("Failed"), "{told:?}");
        rig.sides[THERE].holds("pack", &body);
        rig.sides[HERE].by_board(&ask).unwrap();
        rig.rounds(4).await;
        let told = rig.sides[HERE].posts();
        assert_eq!(told.len(), 2, "{told:?}");
        assert!(told[1].contains("Received"), "{told:?}");
    });
}

#[test]
fn a_closed_link_ends_at_both_ends_and_each_that_waited_is_told() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let blob = BlobId::Sha256([7; 32]);
        let ask = Op::Request {
            link: LINK,
            port: PACKS.into(),
            blob,
            len: 9,
            told: Some(vec![1]),
        };
        rig.sides[THERE].by_board(&ask).unwrap();
        let seq = rig.sides[THERE].post(LINK, "never read");
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        rig.rounds(4).await;
        for side in [HERE, THERE] {
            assert!(rig.sides[side].link(LINK).closed);
            assert_eq!(rig.sides[side].ports(), BTreeMap::new());
        }
        assert_eq!(rig.sides[THERE].status(LINK, seq), Some(Status::Closed));
        let told = rig.sides[THERE].posts();
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("closed"), "{told:?}");
        rig.wrote.clear();
        rig.rounds(3).await;
        assert!(rig.wrote.is_empty(), "{:.400?}", rig.wrote);
    });
}

#[test]
fn a_link_closed_while_the_other_end_read_an_older_format_is_told_by_the_first_newer_letter() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].reads_only(crate::versions::VERSIONS[0]);
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        let seq = rig.sides[THERE].post(LINK, "never read");
        rig.rounds(3).await;
        assert!(rig.sides[THERE].link(LINK).closed);
        assert_eq!(rig.sides[THERE].status(LINK, seq), Some(Status::Closed));
    });
}

#[test]
fn a_closed_link_says_whom_it_cannot_tell_and_tells_it_once_that_end_reads_the_newest_format() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        for side in &rig.sides {
            side.reads_only(crate::versions::VERSIONS[0]);
        }
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        rig.rounds(2).await;
        assert!(!rig.sides[THERE].link(LINK).closed);
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("no letter that says a link closed")));
        let told = store::Map::<LinkId, Version>::new("formats-told/").key(&LINK);
        rig.sides[THERE].forgets(&told);
        rig.rounds(3).await;
        assert!(rig.sides[THERE].link(LINK).closed);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
    });
}

#[test]
fn a_link_an_earlier_build_closed_is_told_to_the_other_end() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        rig.sides[HERE].forgets(&crosspond_contract::closed_key(LINK));
        let untold = store::Set::<LinkId>::new("untold/").key(&LINK);
        rig.sides[HERE].forgets(&untold);
        rig.rounds(4).await;
        assert!(rig.sides[THERE].link(LINK).closed);
        rig.wrote.clear();
        rig.rounds(2).await;
        assert!(rig.wrote.is_empty(), "{:.400?}", rig.wrote);
    });
}

#[test]
fn an_op_refused_in_the_middle_of_a_letter_is_named_until_it_is_taken() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].post(LINK, "taken in the end");
        rig.wrote.clear();
        rig.close(HERE).await;
        rig.sides[THERE].refuses = delivers;
        rig.head(HERE).await;
        let written: Vec<bool> = rig
            .wrote
            .iter()
            .filter(|(by, _)| *by == HERE)
            .map(|(_, letter)| matches!(letter, Letter::Land(op) if delivers(op)))
            .collect();
        assert!(written.contains(&true));
        assert_eq!(written.last(), Some(&false));
        let refused = rig.sides[THERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("Deliver")));
        rig.sides[THERE].refuses = |_| false;
        rig.rounds(2).await;
        assert_eq!(rig.sides[THERE].posts(), ["taken in the end"]);
        assert_eq!(rig.sides[THERE].link(LINK).refused, None);
    });
}

#[test]
fn both_ends_closing_at_once_fall_silent() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        for side in [HERE, THERE] {
            rig.sides[side].vote(&Op::Close { link: LINK });
        }
        rig.rounds(3).await;
        rig.wrote.clear();
        rig.rounds(2).await;
        assert!(rig.wrote.is_empty(), "{:.400?}", rig.wrote);
    });
}

#[test]
fn a_link_follows_the_other_network_to_the_relay_it_moved_to() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let moved = [0x61; 32];
        rig.sides[THERE].halos(&moved);
        rig.sides[HERE].post(LINK, "to where you moved");
        rig.sides[THERE].post(LINK, "from where I moved");
        rig.rounds(5).await;
        assert_eq!(rig.sides[HERE].relays(LINK), [moved.to_vec()]);
        assert_eq!(rig.sides[THERE].posts(), ["to where you moved"]);
        assert_eq!(rig.sides[HERE].posts(), ["from where I moved"]);
    });
}

#[test]
fn a_link_learns_that_a_named_halo_lost_its_placement_and_that_an_unnamed_one_writes_nothing() {
    run(async |mut rig: Rig| {
        rig.rounds(2).await;
        let (speaking, other) = (rig.sides[THERE].key.clone(), [0x99; 32]);
        crosspond_rig::halo::place(&rig.sides[THERE].chain, &other);
        rig.sides[THERE].vote(&Op::Halos {
            halos: vec![relay(&speaking), relay(&other)],
        });
        rig.rounds(4).await;
        assert_eq!(
            rig.sides[HERE].relays(LINK),
            [speaking.clone(), other.to_vec()]
        );
        crosspond_rig::halo::unplace(&rig.sides[THERE].chain, &other);
        rig.rounds(4).await;
        assert_eq!(rig.sides[HERE].relays(LINK), [speaking]);
        rig.sides[THERE].key = vec![0x77; 32];
        crosspond_rig::halo::place(&rig.sides[THERE].chain, &[0x77; 32]);
        rig.wrote.clear();
        rig.sides[THERE].post(LINK, "from a halo nobody named");
        rig.rounds(2).await;
        assert!(rig.wrote.iter().all(|(side, _)| *side != THERE));
    });
}

#[test]
fn a_network_that_never_answers_holds_up_its_own_link_alone() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "beyond", 3).await;
        let slow = rig.link(HERE, 2, 1);
        rig.link(2, HERE, slow);
        rig.rounds(2).await;
        let beyond = rig.sides[2].key.clone();
        rig.silent.insert(beyond);
        rig.sides[HERE].post(slow, "to one that never answers");
        rig.rounds(2).await;
        rig.sides[HERE].post(LINK, "to one that does");
        rig.rounds(4).await;
        assert_eq!(rig.sides[THERE].posts(), ["to one that does"]);
    });
}

#[test]
fn two_ends_that_wrote_in_an_older_format_write_in_the_newest_once_both_read_it() {
    run(async |mut rig: Rig| {
        for side in &rig.sides {
            side.reads_only(crate::versions::VERSIONS[0]);
        }
        rig.rounds(4).await;
        let newest = crate::versions::VERSIONS.last().copied();
        for side in &rig.sides {
            let Reply::Letters(Some(letters)) = side.ask(&Query::Letters { link: LINK }) else {
                panic!("the link holds its other end's formats");
            };
            assert_eq!(letters.met, newest);
        }
    });
}

#[test]
fn a_link_whose_letters_reach_no_relay_says_so_until_one_is_reached() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let there = rig.sides[THERE].key.clone();
        rig.sides[THERE].key = vec![0; 32];
        rig.sides[HERE].post(LINK, "to nobody yet");
        rig.close(HERE).await;
        rig.head(HERE).await;
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("no relay of the linked network")));
        rig.sides[THERE].key = there;
        rig.rounds(4).await;
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        assert_eq!(rig.sides[THERE].posts(), ["to nobody yet"]);
    });
}
