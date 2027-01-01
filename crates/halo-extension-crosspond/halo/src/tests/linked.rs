//! Two networks' relays run whole against each other: each network is crosspond on a MockChain with
//! its closes in core's own logs, and this drives the calls each relay's runs make, the lane between
//! them in memory. As in halo, a head hands each follow what moved and what a run left open, and a
//! run is cut once its stream's far end ends.
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use abi::prove::{Changes, Prove};
use abi::role::{self, halo};
use abi::{BlobId, NetworkId};
use blob::contract::Op as Blobs;
use borsh::{BorshDeserialize, BorshSerialize};
use crosspond::Crosspond;
use crosspond_contract::{
    Carrying, CertificateKind, EveryLink, Link, LinkId, Op, Place, Query, Relay, Reply, Stage,
    Status, Taken, Version, Way, older,
};
use crosspond_rig::{Clocked, Context, Network, Runner as _, Writes, seat_keys};
use program::awaiting::{Step, Suspended, resume, start};
use program::{
    Blob, Called, Cause, Error, ExecCtx, Kept, MockChain, MockHost, Origin, Program, QueryCtx,
    Roles, Scheme, Ticket, code,
};
use programs_role::mock::{ROSTERED, Rostered};

use crate::wire::{Ask, Frames, Letter, Meta, Told};

const CROSSPOND: &str = "crosspond";
const BOARD: &str = "board";
const BLOBS: &str = "blobs";
const PORT: &str = "chat";
const PACKS: &str = "crosspond/packs";
const VALIDATORS: &str = "valset";
const EPOCH_LENGTH: u64 = 64;
const PAGE: u64 = 1024;
const USER: [u8; 32] = [0x75; 32];

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
enum Note {
    Post(String),
    Carried(crosspond_contract::Carried),
    Later(String),
    Settle(u64),
    CarriedAndNotHeld(crosspond_contract::Carried),
    LetsGo,
}

struct Board;

const POSTS: store::Item<Vec<String>> = store::Item::new("posts");
const CAME: &[u8] = b"came/";
const TOLD_CARRIED: u8 = 1;
const TOLD_CARRIED_AND_NOT_HELD: u8 = 4;

impl Program for Board {
    const NAME: &'static str = BOARD;
    type Op = Note;
    type Query = ();
    type Reply = Vec<String>;

    fn execute(ctx: &ExecCtx, note: Note) -> Result<(), Error> {
        let line = match note {
            Note::Post(text) => text,
            Note::Carried(carried) => {
                if let Carrying::Received = carried.state {
                    let line = [CAME, &abi::encode(&carried.blob)].concat();
                    ctx.blob_hold_on(carried.blob, line)?;
                }
                format!("carried {:?}", carried.state)
            }
            Note::CarriedAndNotHeld(carried) => format!("carried {:?}", carried.state),
            Note::LetsGo => {
                ctx.blob_release_lines(CAME);
                return Ok(());
            }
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

fn seated(id: NetworkId, seeds: &[u64]) -> MockChain {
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
    chain.seat::<crosspond_rig::halo::Halo>(role::HALO);
    chain.seat::<Rostered>(role::PROGRAMS);
    let says_nothing = Blob {
        kind: "program".into(),
        body: program::section::MODULE.to_vec(),
    };
    let roster = chain.host(role::PROGRAMS);
    roster.borrow_mut().blobs.insert(ROSTERED, says_nothing);
    let genesis = valset::Genesis {
        validators: (seat_keys(seeds).into_iter())
            .map(|key| valset::Member {
                key,
                address: None,
                halo: String::new(),
            })
            .collect(),
        member_cap: 8,
        queries: validators_role::QueryPolicy::Signed,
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

type State = program::Rows;

const BEFORE_LETTERS_WERE_SAID_ONCE: usize = 2;

struct Older {
    epoch: u64,
    named: Vec<Version>,
}

enum Opening {
    Reads,
    Drops,
    Names,
}

struct Side {
    name: &'static str,
    id: NetworkId,
    seeds: Vec<u64>,
    key: Vec<u8>,
    others: Vec<Vec<u8>>,
    chain: MockChain,
    log: Network,
    closed: State,
    proven: u64,
    height: u64,
    blobs: Kept<BlobId, Rc<Blob>>,
    bundles: Vec<BlobId>,
    locks: BTreeMap<(Vec<u8>, Vec<u8>), usize>,
    holding: BTreeMap<Vec<u8>, usize>,
    refuses: fn(&Op) -> bool,
    refused: Vec<(Op, Error)>,
    landed: Vec<Op>,
    pool: Vec<(Vec<u8>, String, Vec<u8>)>,
    older: Option<Older>,
    predates_letters: bool,
    speaks: BTreeMap<String, Vec<Version>>,
    every_link: BTreeMap<String, EveryLink>,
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

    fn runs(&mut self, node: Vec<u8>, program: String, op: &[u8]) -> Result<Vec<u8>, Error> {
        if program == BLOBS {
            self.ends_custody(abi::decode(op).unwrap());
            return Ok(Vec::new());
        }
        let landing: Op = abi::decode(op).unwrap();
        let ran = match (self.refuses)(&landing) {
            true => Err(program::wrong_state("this network refuses it")),
            false => self.chain.submit_raw(Origin::Signed(node), program, op),
        };
        match &ran {
            Ok(_) => self.landed.push(landing),
            Err(error) => self.refused.push((landing, error.clone())),
        }
        ran
    }

    fn followed(&self, ask: &halo::FollowAsk) -> State {
        let program = ask.program.as_str();
        let codes = self.speaks.iter();
        let codes = codes.map(|(role, spoken)| (role.clone().into_bytes(), abi::encode(spoken)));
        match program {
            role::PROGRAMS => codes.collect(),
            role::HALO => self.chain.host(program).borrow().state.clone(),
            _ => {
                let host = self.chain.host(program).borrow();
                let under = |prefix: &Vec<u8>| {
                    let (rows, prefix) = (host.state.range(prefix.clone()..), prefix.clone());
                    rows.take_while(move |(key, _)| key.starts_with(&prefix))
                };
                let asked = ask.prefixes.iter().flat_map(under);
                asked.map(|(key, row)| (key.clone(), row.clone())).collect()
            }
        }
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

    fn untold(&self) -> Vec<LinkId> {
        let asked = Query::Untold {
            after: None,
            limit: None,
        };
        match self.ask(&asked) {
            Reply::Linked { links, .. } => links,
            other => panic!("no untold links: {other:?}"),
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

    /// As the other end's `meeting` proves it here.
    fn hears_where_the_other_end_meets(&self, over: LinkId) {
        let meets = store::Map::<LinkId, halo::Coordinators>::new("meets/").key(&over);
        self.keeps_row(meets, &meets_at());
    }

    fn keeps_row(&self, key: Vec<u8>, row: &impl BorshSerialize) {
        let crosspond = self.chain.host(CROSSPOND);
        crosspond.borrow_mut().state.insert(key, abi::encode(row));
    }

    /// As one founded with crosspond: it proves to a stranger what its genesis was.
    fn knows_its_genesis(&self) {
        let genesis = crosspond::Genesis {
            name: self.name.into(),
            time: 1,
            epoch_length: Some(EPOCH_LENGTH),
        };
        self.keeps_row(store::Item::<()>::new("genesis").key(), &genesis);
        let beginning = crosspond::Beginning {
            version: 0,
            epoch_length: EPOCH_LENGTH,
            validators: Vec::new(),
        };
        self.keeps_row(store::Item::<()>::new("beginning").key(), &beginning);
    }

    fn address(&self) -> String {
        match self.ask(&Query::Address) {
            Reply::Address(Some(address)) => address,
            other => panic!("{} has no address: {other:?}", self.name),
        }
    }

    fn connects(&self, address: String) {
        self.vote(&Op::ConnectWith {
            address,
            roles: vec![PACKS.into()],
            why: "We carry packs.".into(),
        });
    }

    fn connection(&self, network: NetworkId) -> crosspond_contract::Connection {
        match self.ask(&Query::Connection { network }) {
            Reply::Connection(Some(connection)) => *connection,
            other => panic!("{} knows no such network: {other:?}", self.name),
        }
    }

    fn stage(&self, network: NetworkId) -> Option<Stage> {
        let connecting = self.connection(network).connecting;
        connecting.map(|connecting| connecting.stage)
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

    /// Which way the last reason this side's relay gave for a link is stuck.
    fn stuck(&self, over: LinkId) -> Option<Way> {
        self.landed.iter().rev().find_map(|op| match op {
            Op::Stuck { link, way, .. } if *link == over => Some(*way),
            _ => None,
        })
    }

    fn formats(&self) -> crosspond_contract::Letters {
        match self.ask(&Query::Letters { link: LINK }) {
            Reply::Letters(Some(letters)) => letters,
            other => panic!("the link holds its other end's formats, not {other:?}"),
        }
    }

    fn rolls_back(&mut self) {
        let named = self.formats().known;
        self.reads_only(crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE]);
        self.older = Some(Older { epoch: 0, named });
    }

    fn set_forward(&mut self) {
        let older = self.older.take().unwrap();
        let letters = Op::Letters {
            link: LINK,
            known: older.named,
            met: Some(crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE]),
        };
        let signed = Origin::Signed(self.key.clone());
        self.chain.submit(signed, CROSSPOND, &letters).unwrap();
    }

    fn opening(&mut self, meta: &[u8]) -> Opening {
        if self.predates_letters {
            return Opening::Drops;
        }
        let oldest = crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE];
        match (&mut self.older, abi::decode(meta)) {
            (Some(_), Ok(Meta::Letters { .. })) => Opening::Drops,
            (Some(older), Ok(Meta::Versions { known, .. })) => {
                older.named = known;
                Opening::Drops
            }
            (Some(_), Ok(Meta::Message { version, .. }))
                if crate::letters::newer(&oldest).contains(&version) =>
            {
                Opening::Names
            }
            _ => Opening::Reads,
        }
    }

    fn speaks(&mut self, role: &str, versions: Vec<Version>) {
        let spoken = crosspond_contract::spoken_key(role);
        let written = store::Map::<Vec<u8>, u64>::new("written-at/").key(&spoken);
        let spoke = store::Item::<u64>::new("spoke").key();
        let height = abi::encode(&self.height);
        let crosspond = self.chain.host(CROSSPOND);
        let state = &mut crosspond.borrow_mut().state;
        state.insert(spoken, abi::encode(&versions));
        state.insert(written, height.clone());
        state.insert(spoke, height);
        self.speaks.insert(role.to_owned(), versions);
    }

    fn heard(&self, role: &str) -> Option<Vec<Version>> {
        let asked = Query::Heard {
            link: LINK,
            role: role.to_owned(),
        };
        match self.ask(&asked) {
            Reply::Spoken(heard) => heard,
            other => panic!("no answer to Heard: {other:?}"),
        }
    }

    fn halos(&mut self, key: &[u8]) {
        self.key = key.to_vec();
        crosspond_rig::halo::place(&self.chain, key);
        self.vote(&Op::Halos {
            halos: vec![relay(key)],
        });
    }

    fn names_no_address(&self) {
        let halos = self.nodes().into_iter().map(|key| Relay {
            key,
            at: String::new(),
        });
        self.vote(&Op::Halos {
            halos: halos.collect(),
        });
    }

    fn nodes(&self) -> Vec<Vec<u8>> {
        let first = std::iter::once(&self.key);
        first.chain(&self.others).cloned().collect()
    }

    fn joined_by(&mut self, other: &[u8]) {
        crosspond_rig::halo::place(&self.chain, other);
        self.others.push(other.to_vec());
        let halos = self.nodes().iter().map(|key| relay(key)).collect();
        self.vote(&Op::Halos { halos });
    }

    fn as_older(&mut self) {
        let Some(older) = self.older.as_mut() else {
            return;
        };
        let crosspond = self.chain.host(CROSSPOND);
        let state = &mut crosspond.borrow_mut().state;
        state.retain(|key, _| !key.starts_with(b"wrote/"));
        let row = state.get_mut(&crosspond_contract::taken_key(LINK)).unwrap();
        let mut taken: Taken = abi::decode(row).unwrap();
        if taken.epoch != older.epoch {
            taken.at = self.height;
            older.epoch = taken.epoch;
            *row = abi::encode(&taken);
        }
    }

    fn asks(&self, over: LinkId, blob: BlobId, len: usize) -> u64 {
        self.asks_told(TOLD_CARRIED, over, blob, len)
    }

    fn asks_told(&self, note: u8, over: LinkId, blob: BlobId, len: usize) -> u64 {
        let ask = Op::Request {
            link: over,
            port: PACKS.into(),
            blob,
            len: len as u64,
            told: Some(vec![note]),
        };
        self.by_board(&ask).unwrap();
        let state = self.state();
        let next: u64 = abi::decode(&state[b"next-carriage".as_slice()]).unwrap();
        next - 1
    }

    fn holds(&mut self, kind: &str, body: &[u8]) -> BlobId {
        let id = self.chain.put_blob(kind, body.to_vec()).unwrap();
        let blob = Blob {
            kind: kind.to_owned(),
            body: body.to_vec(),
        };
        self.blobs.insert(id, blob);
        self.bundles.push(id);
        id
    }

    fn ends_custody(&mut self, op: Blobs) {
        match op {
            Blobs::Taken { blobs } => {
                for id in blobs {
                    let Some(blob) = self.blobs.get(&id).cloned() else {
                        continue;
                    };
                    self.chain.end_custody_as_its_putter_does(&id);
                    match self.chain.keeps_blob(&id) {
                        true => drop(self.blobs.remove(&id)),
                        false => drop(self.chain.put_blob(&blob.kind, blob.body.clone())),
                    }
                }
            }
            Blobs::Release { from, to, .. } => {
                for bundle in from..to {
                    let id = self.bundles[usize::try_from(bundle).unwrap()];
                    self.chain.end_custody_as_its_putter_does(&id);
                    self.blobs.remove(&id);
                }
            }
            other => panic!("a relay ends its custody, and sent blobs {other:?}"),
        }
    }

    fn cancels(&self, request: u64) {
        self.by_board(&Op::Cancel { request }).unwrap();
    }

    fn lets_go_of_what_came(&self) {
        let user = Origin::Signed(USER.to_vec());
        self.chain.submit(user, BOARD, &Note::LetsGo).unwrap();
    }

    fn keeps(&self, blob: &BlobId) -> Custody {
        match (self.blobs.contains_key(blob), self.chain.keeps_blob(blob)) {
            (true, _) => Custody::Bundle,
            (false, true) => Custody::Asker,
            (false, false) => Custody::Nobody,
        }
    }

    fn offers(&mut self, body: &[u8]) -> BlobId {
        let blob = self.holds("pack", body);
        let offer = Op::Offer {
            link: LINK,
            port: PACKS.into(),
            blobs: vec![(blob, body.len() as u64)],
        };
        self.by_board(&offer).unwrap();
        blob
    }

    fn received(&self) -> usize {
        let told = self.posts();
        let received = |told: &String| told.contains("Received");
        assert!(told.iter().all(received), "{told:?}");
        told.len()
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

/// Who has this network keep a blob: a bundle its relay put, else the program that asked, else none.
#[derive(Debug, PartialEq, Eq)]
enum Custody {
    Bundle,
    Asker,
    Nobody,
}

fn places(op: &Op) -> Vec<Place> {
    let rows = older::rows(op, LINK).map(|(_, rows)| rows.rows);
    let rows = rows.unwrap_or_default();
    rows.iter().filter_map(|row| Place::of(&row.key)).collect()
}

fn delivers(op: &Op) -> bool {
    let packet = |place: &Place| matches!(place, Place::Packet { .. });
    places(op).iter().any(packet)
}

fn relay(key: &[u8]) -> Relay {
    Relay {
        key: key.to_vec(),
        at: "relay.example:9100".into(),
    }
}

fn meets_at() -> halo::Coordinators {
    halo::Coordinators {
        list: vec![halo::Coordinator {
            key: vec![9; 32],
            at: "coordinator.example:9100".into(),
        }],
        ..halo::Coordinators::default()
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
    node: Vec<u8>,
    host: MockHost,
    parked: Option<Suspended>,
    calls: VecDeque<Called>,
    ends: Vec<halo::StreamId>,
    handed: Option<halo::StreamId>,
    follow: Option<u32>,
    writes: Writes,
}

/// The rows an event hands, as halo keeps them of a run that leaves them open.
fn written(event: &halo::Event) -> Writes {
    match event {
        halo::Event::Seeded { entries, .. } => (entries.iter().cloned())
            .map(|(key, row)| (key, Some(row)))
            .collect(),
        halo::Event::Changed { writes, .. } | halo::Event::Unanswered { writes, .. } => {
            writes.iter().cloned().collect()
        }
        _ => Writes::new(),
    }
}

struct Followed {
    ask: halo::FollowAsk,
    handed: Option<State>,
    left: Option<Writes>,
}

impl Followed {
    fn work(&mut self, rows: State, height: u64) -> Vec<halo::Event> {
        let (id, since) = (self.ask.id, height - 1);
        let mut work = Vec::new();
        if let Some(left) = self.left.take() {
            work.push(halo::Event::Unanswered {
                id,
                since,
                height,
                why: String::new(),
                writes: left.into_iter().collect(),
            });
        }
        let kept = |(key, row): (&Vec<u8>, &Vec<u8>)| (key.clone(), row.clone());
        match &self.handed {
            None => work.push(halo::Event::Seeded {
                id,
                since,
                height,
                entries: rows.iter().map(kept).collect(),
                after: halo::Seeding::Load,
            }),
            Some(handed) if *handed != rows => {
                let moved = handed.changed(&rows);
                work.push(halo::Event::Changed {
                    id,
                    since,
                    height,
                    writes: moved
                        .map(|(key, row)| (key.clone(), row.cloned()))
                        .collect(),
                });
            }
            Some(_) => {}
        }
        self.handed = Some(rows);
        work
    }
}

struct Arriving {
    stream: halo::StreamId,
    side: usize,
    to: Vec<u8>,
    lane: String,
    from: Vec<u8>,
    meta: Vec<u8>,
}

struct Rig {
    sides: Vec<Side>,
    ends: Vec<End>,
    runs: Vec<Run>,
    follows: BTreeMap<(usize, Vec<u8>), BTreeMap<u32, Followed>>,
    silent: BTreeSet<Vec<u8>>,
    cut: BTreeSet<Vec<u8>>,
    away: BTreeSet<Vec<u8>>,
    pools: BTreeSet<usize>,
    proves_later: BTreeSet<usize>,
    proves_none: BTreeSet<usize>,
    waits: BTreeSet<usize>,
    loses: BTreeSet<usize>,
    breaks: BTreeSet<usize>,
    keeps_none: BTreeSet<usize>,
    keeps_later: BTreeSet<usize>,
    signs_for_crosspond_alone: BTreeSet<usize>,
    hears_later: BTreeSet<usize>,
    on_their_way: Vec<Arriving>,
    wrote: Vec<(usize, Letter)>,
    sent: Vec<usize>,
    failed: Vec<(usize, Error)>,
    paged: usize,
    opened: usize,
    outlived: usize,
}

const STREAMS: usize = 64;
/// What a node keeps open for one session, and a halo has one for all its programs.
const OPEN_AT_ONCE: usize = 200;
const HERE: usize = 0;
const THERE: usize = 1;

impl Rig {
    async fn linked(context: &Context) -> Rig {
        let mut rig = Rig {
            sides: Vec::new(),
            ends: Vec::new(),
            runs: Vec::new(),
            follows: BTreeMap::new(),
            silent: BTreeSet::new(),
            cut: BTreeSet::new(),
            away: BTreeSet::new(),
            pools: BTreeSet::new(),
            proves_later: BTreeSet::new(),
            proves_none: BTreeSet::new(),
            waits: BTreeSet::new(),
            loses: BTreeSet::new(),
            breaks: BTreeSet::new(),
            keeps_none: BTreeSet::new(),
            keeps_later: BTreeSet::new(),
            signs_for_crosspond_alone: BTreeSet::new(),
            hears_later: BTreeSet::new(),
            on_their_way: Vec::new(),
            wrote: Vec::new(),
            sent: Vec::new(),
            failed: Vec::new(),
            paged: 0,
            opened: 0,
            outlived: 0,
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
            chain: seated(id, &seeds),
            seeds,
            key: Vec::new(),
            others: Vec::new(),
            log,
            closed: State::default(),
            proven: 0,
            height: 1,
            blobs: Kept::default(),
            bundles: Vec::new(),
            locks: BTreeMap::new(),
            holding: BTreeMap::new(),
            refuses: |_| false,
            refused: Vec::new(),
            landed: Vec::new(),
            pool: Vec::new(),
            older: None,
            predates_letters: false,
            speaks: BTreeMap::new(),
            every_link: BTreeMap::new(),
        };
        side.halos(&[0x40 + number; 32]);
        self.sides.push(side);
    }

    fn link(&self, from: usize, to: usize, peer: LinkId) -> LinkId {
        let link = self.links(from, to, Some(peer));
        let here = &self.sides[from];
        let ported = here.ports().get(PORT).cloned().unwrap_or_default();
        for role in [PORT, PACKS] {
            here.vote(&Op::Port {
                role: role.into(),
                from: [ported.clone(), vec![link]].concat(),
            });
        }
        link
    }

    fn links(&self, from: usize, to: usize, peer: Option<LinkId>) -> LinkId {
        let (here, there) = (&self.sides[from], &self.sides[to]);
        let opened = here.vote(&Op::Open {
            network: there.id,
            name: there.name.into(),
            epoch_length: EPOCH_LENGTH,
            epoch: 0,
            kind: CertificateKind::Ed25519SimplexFinalize,
            validators: seat_keys(&there.seeds),
            peer,
        });
        let link: LinkId = abi::decode(&opened).unwrap();
        here.vote(&Op::Relays {
            link,
            relays: vec![relay(&there.key)],
        });
        link
    }

    /// Links here that are over: each was closed before it had another end, and there is none to tell.
    fn leaves_over(&self, to: usize, count: usize) {
        for _ in 0..count {
            let link = self.links(HERE, to, None);
            let here = &self.sides[HERE];
            here.vote(&Op::Close { link });
            let ours = Origin::Signed(here.key.clone());
            let unpaired = Op::Unpaired { link };
            here.chain.submit(ours, CROSSPOND, &unpaired).unwrap();
        }
    }

    async fn close(&mut self, side: usize) {
        self.close_with(side, 0).await;
    }

    async fn close_with(&mut self, side: usize, others: u64) {
        let opening = (self.sides[side].height / EPOCH_LENGTH + 1) * EPOCH_LENGTH;
        self.close_at(side, opening, others).await;
    }

    async fn close_at(&mut self, side: usize, opening: u64, others: u64) {
        let side = &mut self.sides[side];
        side.chain.at(opening, opening * 1_000);
        side.height = opening;
        let now = side.state();
        let mut writes = Writes::new();
        for (key, value) in side.closed.changed(&now) {
            writes.insert(key.clone(), value.cloned());
        }
        for other in 0..others {
            let key = format!("zz/{opening}/{other}").into_bytes();
            writes.insert(key, Some(Vec::new()));
        }
        side.log.close(opening, &writes).await;
        side.closed = now;
        side.proven = opening - 1;
    }

    async fn head(&mut self, side: usize) {
        let height = {
            let side = &mut self.sides[side];
            side.height += 1;
            side.chain.at(side.height, side.height * 1_000);
            side.height
        };
        self.sides[side].as_older();
        self.opened = 0;
        if self.sides[side].predates_letters {
            return;
        }
        let mut nodes = self.sides[side].nodes();
        nodes.retain(|node| !self.sides[side].holding.contains_key(node));
        for node in &nodes {
            let place = (side, node.clone());
            let placed = self.follows.contains_key(&place);
            if !placed {
                self.follows.insert(place, BTreeMap::new());
                self.spawn(side, node.clone(), &halo::Event::Placed { id: 1 }, None);
            }
        }
        self.pump().await;
        let mut hears: fn(&Followed) -> bool = |_| true;
        while self.hands(side, &nodes, height, hears) {
            self.pump().await;
            hears = |followed| followed.handed.is_none();
        }
    }

    fn hands(
        &mut self,
        side: usize,
        nodes: &[Vec<u8>],
        height: u64,
        hears: fn(&Followed) -> bool,
    ) -> bool {
        let mut work = Vec::new();
        for node in nodes {
            let of = &self.sides[side];
            let follows = self.follows.get_mut(&(side, node.clone())).unwrap();
            for (id, followed) in follows.iter_mut().filter(|(_, followed)| hears(followed)) {
                let rows = of.followed(&followed.ask);
                let events = followed.work(rows, height).into_iter();
                work.extend(events.map(|event| (node.clone(), event, *id)));
            }
        }
        let any = !work.is_empty();
        for (node, event, id) in work {
            self.spawn(side, node, &event, Some(id));
        }
        any
    }

    async fn beats(&mut self, count: usize) {
        for _ in 0..count {
            for side in 0..self.sides.len() {
                let next = self.sides[side].height + 1;
                assert_ne!(next % EPOCH_LENGTH, 0, "the epoch ran out of blocks");
                self.close_at(side, next, 0).await;
            }
            for side in 0..self.sides.len() {
                self.head(side).await;
            }
        }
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

    fn spawn(
        &mut self,
        side: usize,
        node: Vec<u8>,
        event: &halo::Event,
        follow: Option<u32>,
    ) -> usize {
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
            node,
            host,
            parked: None,
            calls: VecDeque::new(),
            ends: Vec::new(),
            handed: None,
            follow,
            writes: written(event),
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
            Step::Done(ended) => {
                let (place, follow) = ((run.side, run.node.clone()), run.follow);
                if let Err(error) = ended {
                    let writes = std::mem::take(&mut run.writes);
                    let handed = follow.and_then(|id| self.follows.get_mut(&place)?.get_mut(&id));
                    if let Some(followed) = handed {
                        followed.left.get_or_insert_default().extend(writes);
                    }
                    let failed = error.code != program::code::NOT_YET;
                    self.failed.extend(failed.then_some((place.0, error)));
                }
                self.ended(at);
            }
        }
    }

    fn ended(&mut self, at: usize) {
        let run = &mut self.runs[at];
        run.parked = None;
        run.calls.clear();
        let ends = std::mem::take(&mut run.ends);
        let side = &mut self.sides[run.side];
        side.locks.retain(|_, holder| *holder != at);
        side.holding.retain(|_, holder| *holder != at);
        for end in ends {
            let far_half_is_finished = self.ends[end as usize].finished;
            self.other(end).finished = true;
            if !far_half_is_finished {
                self.outlives(end ^ 1);
            }
        }
    }

    fn outlives(&mut self, handed: halo::StreamId) {
        let of_it = |run: &Run| run.handed == Some(handed) && run.parked.is_some();
        let on_their_way = self.on_their_way.len();
        (self.on_their_way).retain(|arriving| arriving.stream + 1 != handed);
        self.outlived += on_their_way - self.on_their_way.len();
        if let Some(at) = self.runs.iter().position(of_it) {
            self.outlived += 1;
            self.ended(at);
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
        let node = self.runs[at].node.clone();
        let payload = &call.payload;
        let side = &mut self.sides[of];
        Some(match call.target.as_str() {
            halo::FOLLOW => {
                let ask: halo::FollowAsk = abi::decode(payload).unwrap();
                let follows = self.follows.entry((of, node)).or_default();
                let asked_already = follows.get(&ask.id).is_some_and(|held| held.ask == ask);
                if !asked_already {
                    follows.remove(&ask.id);
                }
                let names_too_many = ask.prefixes.len() > halo::MAX_PAGE as usize;
                let is_refused = names_too_many || follows.len() >= OPEN_AT_ONCE;
                if !asked_already && !is_refused {
                    let asked = Followed {
                        ask,
                        handed: None,
                        left: None,
                    };
                    follows.insert(asked.ask.id, asked);
                }
                Ok(abi::encode(&()))
            }
            halo::LAND if self.pools.contains(&of) => return None,
            halo::LAND => {
                let (program, op): (String, Vec<u8>) = abi::decode(payload).unwrap();
                side.runs(node, program, &op)
            }
            halo::SUBMIT => {
                let (program, op): (String, Vec<u8>) = abi::decode(payload).unwrap();
                let reaches = program == CROSSPOND || !self.signs_for_crosspond_alone.contains(&of);
                if !reaches {
                    return Some(Err(program::unauthorized("its grants name no such target")));
                }
                match self.pools.contains(&of) {
                    true => side.pool.push((node, program, op)),
                    false => drop(side.runs(node, program, &op)),
                }
                Ok(Vec::new())
            }
            halo::PROVE if self.proves_later.contains(&of) => return None,
            halo::PROVE if self.proves_none.contains(&of) => {
                Err(program::wrong_state("nothing is closed yet"))
            }
            halo::PROVE => {
                let asked: Prove = abi::decode(payload).unwrap();
                let further = asked.rows.iter().filter(|row| row.before.is_some());
                self.paged += further.count();
                let proved = side.log.proved(asked).await;
                proved
                    .map(|proved| abi::encode(&proved))
                    .ok_or_else(|| program::wrong_state("nothing is closed yet"))
            }
            halo::PROVE_FROM if !self.waits.contains(&of) => Err(Error::new(
                abi::reason::UNSUPPORTED,
                "a placed program's host serves no prove.from",
            )),
            halo::PROVE_FROM => {
                let floor: u64 = abi::decode(payload).unwrap();
                if side.proven < floor {
                    return None;
                }
                Ok(abi::encode(&side.proven))
            }
            halo::PROVE_CHANGES => Ok(abi::encode(&Changes {
                changes: Vec::new(),
                next: None,
            })),
            halo::PLACEMENT => Ok(abi::encode(&halo::Placement {
                id: 1,
                node,
                program: CROSSPOND.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: 0,
                since: 0,
            })),
            halo::HOLD => {
                side.holding.insert(node, at);
                Ok(abi::encode(&()))
            }
            halo::LOCK => match abi::decode(payload).unwrap() {
                halo::LockAsk::Take { name } => {
                    let name = (node, name);
                    let busy = side.locks.contains_key(&name);
                    side.locks.entry(name).or_insert(at);
                    Ok(abi::encode(&match busy {
                        true => halo::Lock::Busy,
                        false => halo::Lock::Taken,
                    }))
                }
                halo::LockAsk::Release { name } => {
                    side.locks.remove(&(node, name));
                    Ok(abi::encode(&()))
                }
            },
            halo::QUERY => {
                let asked: halo::QueryAsk = abi::decode(payload).unwrap();
                let of_its_code = match abi::decode(&asked.query) {
                    Ok(Query::Speaking { role }) => {
                        Some(Reply::Spoken(side.speaks.get(&role).cloned()))
                    }
                    Ok(Query::EveryLink { role }) => {
                        Some(Reply::EveryLink(side.every_link.get(&role).cloned()))
                    }
                    Ok(Query::Record { .. }) => Some(Reply::Record(None)),
                    _ => None,
                };
                let roles = side.chain.env(CROSSPOND).roles;
                let of_halo = |of: &[u8]| side.chain.query_bytes(role::HALO, of);
                let followed = match asked.program.as_str() {
                    role::PROGRAMS => {
                        followed_trait::mock::roster(role::PROGRAMS, &asked.query, &roles)
                    }
                    role::HALO => followed_trait::mock::answered(role::HALO, &asked.query, of_halo),
                    _ => None,
                };
                if let Some(answered) = followed {
                    return Some(Ok(answered));
                }
                match (asked.program.as_str(), of_its_code) {
                    (BLOBS, _) => Ok(side.held(&asked.query)),
                    (CROSSPOND, Some(reply)) => Ok(abi::encode(&reply)),
                    (program, _) => side.chain.query_bytes(program, &asked.query),
                }
            }
            halo::BLOBS_PUT if self.keeps_later.contains(&of) => return None,
            halo::BLOBS_PUT if self.keeps_none.contains(&of) => {
                Err(program::wrong_state("the node keeps no blob"))
            }
            halo::BLOBS_PUT => {
                let ask: halo::BlobsAsk = abi::decode(payload).unwrap();
                let bundle = side.bundles.len() as u64;
                let put = ask.blobs.iter().map(|(kind, body)| side.holds(kind, body));
                let put = halo::BlobsPut {
                    blobs: put.collect(),
                    bundle: Some(bundle),
                };
                Ok(abi::encode(&put))
            }
            halo::LANE => return self.lane(at, abi::decode(payload).unwrap()),
            other => panic!("the relay called {other}, which this rig answers nothing for"),
        })
    }

    fn ends(&mut self, from: usize, to: usize, carries_letters: bool) -> halo::StreamId {
        let mine = self.ends.len() as u64;
        for side in [from, to] {
            self.ends.push(End {
                side,
                inbox: VecDeque::new(),
                finished: false,
                carries_letters,
            });
        }
        mine
    }

    fn arrives(
        &mut self,
        mine: halo::StreamId,
        side: usize,
        to: Vec<u8>,
        lane: String,
        from: Vec<u8>,
        meta: Vec<u8>,
    ) {
        if self.hears_later.contains(&side) {
            self.on_their_way.push(Arriving {
                stream: mine,
                side,
                to,
                lane,
                from,
                meta,
            });
            return;
        }
        let arrived = halo::Arrived::Opened {
            stream: mine + 1,
            from,
            meta,
        };
        let there = self.spawn(side, to, &halo::Event::Lane { lane, arrived }, None);
        match self.runs[there].parked.is_some() {
            true => {
                self.runs[there].ends.push(mine + 1);
                self.runs[there].handed = Some(mine + 1);
            }
            false => self.ends[mine as usize].finished = true,
        }
    }

    fn lane(&mut self, at: usize, ask: halo::LaneAsk) -> Option<Result<Vec<u8>, Error>> {
        Some(match ask {
            halo::LaneAsk::Open { lane, to, meta, .. } => {
                if self.silent.contains(&to) {
                    return None;
                }
                if self.away.contains(&to) {
                    let gone = "its coordinator holds no link to it";
                    return Some(Err(Error::new(code::AWAY, gone)));
                }
                let from = self.runs[at].side;
                let node = self.runs[at].node.clone();
                let reached = (self.sides.iter()).position(|side| side.nodes().contains(&to));
                let unreached = self.cut.contains(&node);
                let side = match reached.filter(|_| !unreached) {
                    Some(side) => side,
                    None => return Some(Err(program::wrong_state("no node answers at that key"))),
                };
                self.opened += 1;
                let ends = self.opened < STREAMS;
                assert!(
                    ends,
                    "one head has the relays answer each other without end"
                );
                assert!(meta.len() <= usize::from(u16::MAX), "{}", meta.len());
                let first = match abi::decode(&meta) {
                    Ok(Meta::Message { .. }) => Some(Vec::new()),
                    Ok(Meta::Letters { first, .. }) => Some(first),
                    _ => None,
                };
                let carries_letters = first.is_some();
                if let Some(first) = first {
                    self.sent.push(from);
                    self.reads(from, &first);
                }
                let mine = self.ends(from, side, carries_letters);
                self.runs[at].ends.push(mine);
                let names_formats = matches!(abi::decode(&meta), Ok(Meta::Versions { .. }));
                let one_way = carries_letters || names_formats;
                let never_said = names_formats && self.sides[from].older.is_some();
                let lost = never_said || (one_way && self.loses.contains(&side));
                let opening = match lost {
                    true => Opening::Drops,
                    false => self.sides[side].opening(&meta),
                };
                if !matches!(opening, Opening::Reads) {
                    self.ends[mine as usize].finished = true;
                }
                match opening {
                    Opening::Reads => self.arrives(mine, side, to, lane, node, meta),
                    Opening::Drops => {}
                    Opening::Names => {
                        let back = self.ends(side, from, false);
                        let known = &crate::versions::VERSIONS[..=BEFORE_LETTERS_WERE_SAID_ONCE];
                        let named = Meta::Versions {
                            link: LINK,
                            known: known.to_vec(),
                        };
                        self.arrives(back, from, node, lane, to, abi::encode(&named));
                    }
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
                let to = self.other(stream).side;
                if self.breaks.contains(&to) {
                    self.other(stream).finished = true;
                    return Some(Err(program::wrong_state("the stream broke")));
                }
                if letters {
                    self.reads(by, &bytes);
                }
                self.other(stream).inbox.push_back(bytes);
                Ok(Vec::new())
            }
            halo::LaneAsk::Finish { stream } => {
                match std::mem::replace(&mut self.other(stream).finished, true) {
                    true => Err(program::not_found("no such stream is open")),
                    false => Ok(Vec::new()),
                }
            }
            halo::LaneAsk::Keep { .. } => Ok(Vec::new()),
            other => panic!("the relay asked its lane {other:?}"),
        })
    }

    async fn blocks_land(&mut self, side: usize) {
        self.pools.remove(&side);
        let of = &mut self.sides[side];
        for (node, program, op) in std::mem::take(&mut of.pool) {
            drop(of.runs(node, program, &op));
        }
        self.pump().await;
    }

    async fn one_block_lands(&mut self, side: usize) {
        self.pools.remove(&side);
        for (node, program, op) in std::mem::take(&mut self.sides[side].pool) {
            drop(self.sides[side].runs(node, program, &op));
        }
        let mut landing = Vec::new();
        for (at, run) in self.runs.iter_mut().enumerate() {
            if run.side != side {
                continue;
            }
            let calls = std::mem::take(&mut run.calls).into_iter();
            let (lands, others): (VecDeque<Called>, _) =
                calls.partition(|call| call.target == halo::LAND);
            run.calls = others;
            landing.extend(lands.into_iter().map(|call| (at, call)));
        }
        for (at, call) in landing {
            let landed = self.answer(at, &call).await.unwrap();
            self.resume(at, call.ticket, landed);
        }
        self.pools.insert(side);
        self.pump().await;
    }

    async fn letters_arrive(&mut self) {
        self.hears_later.clear();
        for arriving in std::mem::take(&mut self.on_their_way) {
            let Arriving {
                stream,
                side,
                to,
                lane,
                from,
                meta,
            } = arriving;
            self.arrives(stream, side, to, lane, from, meta);
            self.pump().await;
        }
    }

    async fn opens(&mut self, from: usize, to: usize) -> halo::StreamId {
        let newest = *crate::versions::VERSIONS.last().unwrap();
        self.opens_in(newest, from, to, false).await
    }

    async fn opens_in(
        &mut self,
        version: Version,
        from: usize,
        to: usize,
        collects: bool,
    ) -> halo::StreamId {
        let meta = Meta::Message {
            link: LINK,
            collects,
            version,
        };
        let mine = self.ends(from, to, true);
        let (node, by) = (self.sides[to].key.clone(), self.sides[from].key.clone());
        let lane = crate::LANE.to_owned();
        self.arrives(mine, to, node, lane, by, abi::encode(&meta));
        self.pump().await;
        mine
    }

    async fn asks(&mut self, from: usize, to: usize, ask: &Ask) -> Told {
        let mine = self.ends(from, to, false);
        let theirs = self.other(mine);
        theirs.inbox.push_back(crate::wire::framed(ask));
        theirs.finished = true;
        let (node, by) = (self.sides[to].key.clone(), self.sides[from].key.clone());
        let lane = crate::LANE.to_owned();
        self.arrives(mine, to, node, lane, by, abi::encode(&Meta::Link(LINK)));
        self.pump().await;
        let mut frames = Frames::default();
        for bytes in self.ends[mine as usize].inbox.drain(..) {
            frames.push(&bytes);
        }
        frames.next::<Told>().unwrap().unwrap()
    }

    async fn predates_letters(&mut self) {
        let formats = store::Map::<LinkId, crosspond_contract::Letters>::new("letters/");
        self.sides[HERE].forgets(&formats.key(&LINK));
        let there = &mut self.sides[THERE];
        there.predates_letters = true;
        let kept_since = [b"formats-told/".as_slice(), b"letters/", b"wrote/"];
        let predates = |key: &Vec<u8>| !kept_since.iter().any(|row| key.starts_with(row));
        let crosspond = there.chain.host(CROSSPOND).clone();
        crosspond.borrow_mut().state.retain(|key, _| predates(key));
        self.asks(THERE, HERE, &Ask::Link).await;
        self.round().await;
    }

    fn reads(&mut self, by: usize, bytes: &[u8]) {
        let mut frames = Frames::default();
        frames.push(bytes);
        while let Some(letter) = frames.next::<Letter>().unwrap() {
            self.wrote.push((by, letter));
        }
    }

    fn says(&mut self, stream: halo::StreamId, letter: &Letter) {
        let framed = crate::wire::framed(letter);
        self.other(stream).inbox.push_back(framed);
    }

    fn brings(&mut self, stream: halo::StreamId, request: u64, body: &[u8], sent: usize) {
        let blob = Letter::Blob {
            request,
            kind: "pack".into(),
            len: body.len() as u64,
        };
        self.says(stream, &blob);
        self.says(stream, &Letter::Part(body[..sent].to_vec()));
    }

    fn waiting(&self, at: usize) -> usize {
        let of = self.runs.iter().filter(|run| run.side == at);
        of.filter(|run| run.parked.is_some()).count()
    }

    fn forgets_what_was_said(&mut self) {
        self.wrote.clear();
        self.sent.clear();
        for side in &mut self.sides {
            side.landed.clear();
        }
    }

    fn letters(&self, by: usize) -> usize {
        self.sent.iter().filter(|side| **side == by).count()
    }

    fn says_nothing(&self) {
        assert!(self.sent.is_empty(), "{:.800?}", self.wrote);
        for side in &self.sides {
            assert!(
                side.landed.is_empty(),
                "{} {:.400?}",
                side.name,
                side.landed
            );
        }
    }

    async fn settles(&mut self) {
        self.round().await;
        self.beats(8).await;
    }

    async fn stays_silent(&mut self) {
        self.forgets_what_was_said();
        self.beats(3).await;
        self.rounds(3).await;
        self.says_nothing();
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

fn asks_for_blobs((_, letter): &(usize, Letter)) -> bool {
    matches!(letter, Letter::Carries(_))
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
fn two_ends_carry_a_packet_and_its_ack_and_then_say_nothing_however_many_epochs_pass() {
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
        rig.stays_silent().await;
    });
}

#[test]
fn a_network_no_row_of_which_moves_starts_no_run_however_many_epochs_pass() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].post(LINK, "the last word");
        rig.settles().await;
        assert_eq!(rig.sides[THERE].posts(), ["the last word"]);
        rig.round().await;
        let started = rig.runs.len();
        rig.stays_silent().await;
        assert_eq!(rig.runs.len(), started);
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
        rig.stays_silent().await;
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
        let mut kinds: Vec<Place> = Vec::new();
        for (_, letter) in &rig.wrote {
            if let Letter::Land(op) = letter {
                assert!(crate::served::landable(op, LINK), "{op:.80?}");
                let kind = |place: &Place| std::mem::discriminant(place);
                for place in places(op) {
                    let known = kinds.iter().any(|known| kind(known) == kind(&place));
                    if !known {
                        kinds.push(place);
                    }
                }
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
        with_an_older_end(&mut rig);
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        rig.rounds(2).await;
        assert!(!rig.sides[THERE].link(LINK).closed);
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("no letter that says a link closed")));
        let told = store::Map::<LinkId, Version>::new("formats-told/").key(&LINK);
        rig.sides[THERE].forgets(&told);
        rig.sides[THERE].older = None;
        rig.rounds(4).await;
        assert!(rig.sides[THERE].link(LINK).closed);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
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
        assert!(refused.is_some_and(|why| why.contains("packet 1 refused")));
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

impl Rig {
    /// A link HERE opened that has not heard yet of the one THERE opened back.
    fn unheard(&self) -> [LinkId; 2] {
        let here = self.links(HERE, THERE, None);
        [here, self.links(THERE, HERE, Some(here))]
    }

    async fn both_end(&mut self, links: [LinkId; 2]) {
        self.rounds(6).await;
        for (side, other) in [(HERE, THERE), (THERE, HERE)] {
            let link = self.sides[side].link(links[side]);
            assert_eq!((link.closed, link.peer), (true, Some(links[other])));
            assert!(self.sides[side].untold().is_empty());
        }
        self.stays_silent().await;
        self.unrefused();
    }
}

#[test]
fn a_link_closed_by_either_end_or_both_before_the_first_heard_of_the_second_ends_at_both() {
    for closes in [vec![HERE], vec![THERE], vec![HERE, THERE]] {
        run(async move |mut rig: Rig| {
            rig.settles().await;
            let links = rig.unheard();
            for side in closes {
                rig.sides[side].vote(&Op::Close { link: links[side] });
            }
            rig.both_end(links).await;
        });
    }
}

#[test]
fn a_closed_link_hears_of_an_other_end_that_was_not_proven_yet_as_it_asked() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.waits.insert(THERE);
        let links = rig.unheard();
        rig.sides[HERE].vote(&Op::Close { link: links[HERE] });
        rig.head(HERE).await;
        assert_eq!(rig.sides[HERE].link(links[HERE]).peer, None);
        let next = rig.sides[THERE].height + 1;
        rig.close_at(THERE, next, 0).await;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].link(links[HERE]).peer, Some(links[THERE]));
        rig.waits.clear();
        rig.both_end(links).await;
    });
}

#[test]
fn a_closed_link_paired_with_none_asks_no_more_until_a_letter_shows_that_one_is() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let here = rig.links(HERE, THERE, None);
        rig.sides[HERE].vote(&Op::Close { link: here });
        rig.rounds(2).await;
        assert!(rig.sides[HERE].untold().is_empty());
        rig.stays_silent().await;
        let there = rig.links(THERE, HERE, Some(here));
        rig.both_end([here, there]).await;
    });
}

#[test]
fn a_closed_link_whose_relays_were_taken_away_asks_nobody_whatever_letters_come() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let [here, there] = rig.unheard();
        rig.sides[HERE].vote(&Op::Close { link: here });
        rig.sides[HERE].vote(&Op::Relays {
            link: here,
            relays: Vec::new(),
        });
        rig.rounds(3).await;
        let asks = |op: &&Op| matches!(op, Op::End { link } if *link == here);
        assert_eq!(rig.sides[HERE].landed.iter().filter(asks).count(), 0);
        assert!(rig.sides[HERE].untold().is_empty());
        assert!(!rig.sides[THERE].link(there).closed);
    });
}

#[test]
fn a_closing_the_other_end_never_took_is_said_once_an_epoch_until_that_end_closed_too() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let watch = Op::Watch {
            link: LINK,
            port: PACKS.into(),
            told: abi::encode(&Note::Post("the link closed".into())),
        };
        rig.sides[THERE].by_board(&watch).unwrap();
        rig.loses.insert(THERE);
        rig.sides[HERE].vote(&Op::Close { link: LINK });
        rig.forgets_what_was_said();
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 1);
        rig.round().await;
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 2);
        assert!(!rig.sides[THERE].link(LINK).closed);
        rig.loses.clear();
        rig.round().await;
        rig.beats(1).await;
        assert!(rig.sides[THERE].link(LINK).closed);
        assert_eq!(rig.sides[THERE].posts(), ["the link closed"]);
        rig.rounds(2).await;
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_link_that_closes_as_either_end_moves_its_halos_is_told_to_the_other_end() {
    for moves in [HERE, THERE] {
        run(async move |mut rig: Rig| {
            rig.rounds(4).await;
            rig.sides[moves].halos(&[0x61; 32]);
            rig.sides[HERE].vote(&Op::Close { link: LINK });
            rig.rounds(5).await;
            assert!(rig.sides[THERE].link(LINK).closed, "{moves}");
            rig.stays_silent().await;
        });
    }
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

fn a_network_that_never_answers_holds_up_no_other_link(
    links_between: usize,
    rounds_between: usize,
) {
    Clocked::default().start(move |context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "beyond", 3).await;
        rig.leaves_over(2, links_between);
        let slow = rig.link(HERE, 2, 1);
        let shares_a_follow = crate::follows::share_of(slow) == crate::follows::share_of(LINK);
        assert_eq!(shares_a_follow, links_between > 0);
        rig.link(2, HERE, slow);
        rig.rounds(2).await;
        let beyond = rig.sides[2].key.clone();
        rig.silent.insert(beyond);
        rig.sides[HERE].post(slow, "to one that never answers");
        rig.rounds(rounds_between).await;
        rig.sides[HERE].post(LINK, "to one that does");
        rig.rounds(4).await;
        assert_eq!(rig.sides[THERE].posts(), ["to one that does"]);
    });
}

#[test]
fn a_network_that_never_answers_holds_up_its_own_link_alone() {
    a_network_that_never_answers_holds_up_no_other_link(0, 2);
}

#[test]
fn a_network_that_never_answers_holds_up_no_link_that_shares_its_follow() {
    a_network_that_never_answers_holds_up_no_other_link(63, 2);
}

#[test]
fn a_network_that_never_answers_holds_up_no_link_of_its_share_written_to_in_that_block() {
    a_network_that_never_answers_holds_up_no_other_link(63, 0);
}

#[test]
fn a_network_linked_after_two_hundred_links_that_are_over_is_written_to() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "gone", 3).await;
        rig.found(&context, "newest", 4).await;
        rig.leaves_over(2, OPEN_AT_ONCE);
        rig.rounds(2).await;
        let newest = rig.link(HERE, 3, 1);
        rig.link(3, HERE, newest);
        rig.sides[HERE].post(newest, "to the newest one");
        rig.rounds(6).await;
        assert_eq!(rig.sides[3].posts(), ["to the newest one"]);
    });
}

#[test]
fn a_link_its_share_has_no_room_for_is_written_to_and_silences_none_of_that_share() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "gone", 3).await;
        rig.found(&context, "newest", 4).await;
        for peer in 1..=3 {
            rig.leaves_over(2, 63);
            rig.links(HERE, 2, Some(peer));
        }
        rig.leaves_over(2, 63);
        rig.sides[2].key = vec![0; 32];
        let newest = rig.link(HERE, 3, 1);
        let shares: Vec<u32> = (0..5)
            .map(|nth| crate::follows::share_of(LINK + nth * 64))
            .collect();
        assert_eq!(newest, LINK + 4 * 64);
        assert_eq!(shares, [crate::follows::share_of(LINK); 5]);
        rig.link(3, HERE, newest);
        rig.sides[HERE].post(newest, "to the fifth");
        rig.sides[HERE].post(LINK, "to the first");
        rig.rounds(6).await;
        assert_eq!(rig.sides[3].posts(), ["to the fifth"]);
        assert_eq!(rig.sides[THERE].posts(), ["to the first"]);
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
            assert_eq!(side.formats().met, newest);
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
        assert!(refused.is_some_and(|why| why.contains("none of its computers answered")));
        assert_eq!(rig.sides[HERE].stuck(LINK), Some(Way::Writing));
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
        rig.sides[THERE].key = there;
        rig.rounds(4).await;
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        assert_eq!(rig.sides[THERE].posts(), ["to nobody yet"]);
    });
}

#[test]
fn a_network_is_away_only_where_one_it_meets_at_says_so_of_each_of_its_relays() {
    Clocked::default().start(|context| async move {
        const FAR: usize = 2;
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "far", 3).await;
        let over = rig.link(HERE, FAR, LINK);
        assert_eq!(rig.link(FAR, HERE, over), LINK);
        assert_ne!(over, LINK, "each end has a number of its own for the link");
        rig.rounds(3).await;
        let (here, far) = (rig.sides[HERE].key.clone(), rig.sides[FAR].key.clone());
        rig.away.insert(far);
        rig.sides[HERE].post(over, "to nobody yet");
        rig.beats(3).await;
        let unknown = "it named no coordinator, so none would know of it";
        assert_eq!(rig.sides[HERE].stuck(over), Some(Way::Writing), "{unknown}");
        rig.sides[HERE].hears_where_the_other_end_meets(over);
        rig.round().await;
        rig.beats(6).await;
        assert_eq!(rig.sides[HERE].stuck(over), Some(Way::Away));
        rig.away.clear();
        rig.cut.insert(here);
        rig.round().await;
        rig.beats(6).await;
        let on = "it is back on, and this end does not get through to it";
        assert_eq!(rig.sides[HERE].stuck(over), Some(Way::Writing), "{on}");
        rig.cut.clear();
        rig.round().await;
        rig.beats(6).await;
        assert_eq!(rig.sides[FAR].posts(), ["to nobody yet"]);
        assert_eq!(rig.sides[HERE].link(over).refused, None);
    });
}

const FAR: usize = 2;

/// A third network, which no link joins with the first and which knows as little of it.
fn apart(test: impl AsyncFnOnce(Rig)) {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "far", 3).await;
        for side in &rig.sides {
            side.knows_its_genesis();
        }
        rig.settles().await;
        test(rig).await;
    });
}

fn looks(rig: &Rig, from: usize) -> usize {
    let looked = |run: &&Run| run.side == HERE && run.follow == Some(crate::follows::SOUGHT);
    rig.runs[from..].iter().filter(looked).count()
}

#[test]
fn two_networks_given_each_others_address_meet_though_the_first_looks_reach_nobody() {
    apart(async |mut rig: Rig| {
        let far = rig.sides[FAR].id;
        let here = rig.sides[HERE].key.clone();
        rig.cut.insert(here);
        let address = rig.sides[FAR].address();
        rig.sides[HERE].connects(address);
        rig.beats(3).await;
        assert_eq!(rig.sides[HERE].stage(far), Some(Stage::Finding));
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
        rig.cut.clear();
        rig.beats(3).await;
        let found = rig.sides[HERE].stage(far);
        assert!(matches!(found, Some(Stage::Asking { .. })), "{found:?}");
        let address = rig.sides[HERE].address();
        rig.sides[FAR].connects(address);
        rig.beats(6).await;
        rig.round().await;
        rig.beats(6).await;
        for (side, other) in [(HERE, FAR), (FAR, HERE)] {
            let connected = rig.sides[side].connection(rig.sides[other].id);
            assert!(connected.link.is_some(), "{connected:?}");
            assert_eq!((connected.connecting, connected.stuck), (None, None));
        }
    });
}

/// As the vote opens it with `Open` or `Reach`, which ask the other network for nothing.
#[test]
fn a_network_linked_with_no_ask_joins_on_the_stream_the_other_end_holds_for_it() {
    apart(async |mut rig: Rig| {
        let links = [(HERE, FAR), (FAR, HERE)].map(|(from, to)| (from, rig.links(from, to, None)));
        rig.beats(6).await;
        rig.round().await;
        rig.beats(6).await;
        for (side, link) in links {
            let stands = rig.sides[side].link(link);
            assert!(stands.peer.is_some(), "{stands:?}");
        }
    });
}

#[test]
fn a_network_no_computer_of_which_answers_is_looked_for_a_while_and_then_only_when_asked() {
    apart(async |mut rig: Rig| {
        let far = rig.sides[FAR].id;
        let here = rig.sides[HERE].key.clone();
        rig.cut.insert(here);
        let address = rig.sides[FAR].address();
        rig.sides[HERE].connects(address);
        rig.beats(3).await;
        assert_eq!(rig.sides[HERE].stage(far), Some(Stage::Finding));
        rig.rounds(2).await;
        rig.beats(2).await;
        let at = "relay.example:9100: no node answers at that key";
        let why = format!("none of its computers answered: {at}");
        assert_eq!(rig.sides[HERE].stage(far), Some(Stage::Unreached { why }));
        let started = rig.runs.len();
        rig.beats(3).await;
        assert_eq!(looks(&rig, started), 0);
        rig.cut.clear();
        rig.sides[HERE].vote(&Op::LookAgain { network: far });
        rig.beats(3).await;
        let found = rig.sides[HERE].stage(far);
        assert!(matches!(found, Some(Stage::Asking { .. })), "{found:?}");
    });
}

#[test]
fn a_network_whose_computers_are_all_off_or_are_anothers_is_given_up_at_the_first_look() {
    apart(async |mut rig: Rig| {
        let far = rig.sides[FAR].id;
        let ends = |rig: &Rig, why: &str| {
            let why = why.to_owned();
            assert_eq!(rig.sides[HERE].stage(far), Some(Stage::Unreached { why }));
        };
        let meeting = store::Item::<()>::new("meeting").key();
        rig.sides[FAR].keeps_row(meeting, &meets_at());
        let key = rig.sides[FAR].key.clone();
        rig.away.insert(key);
        let address = rig.sides[FAR].address();
        rig.sides[HERE].connects(address);
        rig.beats(2).await;
        ends(&rig, "none of its computers is on right now");

        let another = rig.sides[THERE].key.clone();
        rig.sides[FAR].keeps_row(crosspond_contract::halos_key(), &vec![relay(&another)]);
        let address = rig.sides[FAR].address();
        rig.sides[HERE].connects(address);
        rig.beats(2).await;
        ends(
            &rig,
            "the computer at that address speaks for another network",
        );
    });
}

#[test]
fn a_letter_the_other_end_never_took_is_written_once_an_epoch_until_it_does() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.loses.insert(THERE);
        rig.sides[HERE].post(LINK, "said again");
        rig.forgets_what_was_said();
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 1);
        rig.round().await;
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 2);
        rig.loses.clear();
        rig.round().await;
        rig.beats(1).await;
        assert_eq!(rig.sides[THERE].posts(), ["said again"]);
        rig.beats(3).await;
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_letter_cut_while_it_is_written_gives_its_reason_until_one_is_written_whole() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.breaks.insert(THERE);
        let long = "long".repeat(20_000);
        rig.sides[HERE].post(LINK, &long);
        rig.beats(2).await;
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("the stream broke")));
        assert_eq!(rig.sides[HERE].stuck(LINK), Some(Way::Writing));
        rig.breaks.clear();
        rig.round().await;
        assert_eq!(rig.sides[THERE].posts(), [long]);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
    });
}

fn a_link_waits_between_epochs_and_catches_up_in_the_next(goes: fn(&mut Rig)) {
    run(async move |mut rig: Rig| {
        rig.rounds(4).await;
        goes(&mut rig);
        let missed = "missed".repeat(20_000);
        rig.sides[HERE].post(LINK, &missed);
        rig.beats(8).await;
        for _ in 0..3 {
            let started = rig.runs.len();
            rig.beats(10).await;
            assert_eq!(rig.runs.len(), started);
            rig.round().await;
            assert!(rig.runs.len() > started);
            rig.beats(8).await;
        }
        assert_eq!(rig.sides[THERE].posts(), Vec::<String>::new());
        rig.cut.clear();
        rig.loses.clear();
        rig.breaks.clear();
        rig.round().await;
        rig.beats(5).await;
        assert_eq!(rig.sides[THERE].posts(), [missed]);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        rig.stays_silent().await;
    });
}

#[test]
fn a_network_whose_relays_were_not_reached_has_what_it_missed_in_the_epoch_after_it_is_back() {
    a_link_waits_between_epochs_and_catches_up_in_the_next(|rig| {
        let here = rig.sides[HERE].key.clone();
        rig.cut.insert(here);
    });
}

#[test]
fn a_network_whose_relays_took_no_letter_has_what_it_missed_in_the_epoch_after_it_takes_one() {
    a_link_waits_between_epochs_and_catches_up_in_the_next(|rig| {
        rig.loses.insert(THERE);
    });
}

#[test]
fn a_network_every_letter_to_which_broke_has_what_it_missed_in_the_epoch_after_one_holds() {
    a_link_waits_between_epochs_and_catches_up_in_the_next(|rig| {
        rig.breaks.insert(THERE);
    });
}

#[test]
fn a_hundred_links_whose_other_end_is_gone_each_start_one_run_an_epoch() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "gone", 3).await;
        let mut gone = Vec::new();
        for peer in 1..=50 {
            gone.push(rig.links(HERE, 2, Some(peer)));
            gone.push(rig.links(HERE, 2, None));
        }
        let mut each: Vec<_> = (gone.into_iter())
            .map(|link| (HERE, Some(crate::follows::share_of(link))))
            .collect();
        each.sort_unstable();
        let nobody = std::mem::replace(&mut rig.sides[2].key, vec![0; 32]);
        rig.rounds(3).await;
        rig.settles().await;
        rig.round().await;
        rig.beats(6).await;
        for answers_at_once in [true, true, false, false, false] {
            if !answers_at_once {
                rig.silent.insert(nobody.clone());
            }
            let started = rig.runs.len();
            rig.beats(6).await;
            assert_eq!(rig.runs.len(), started);
            rig.round().await;
            rig.beats(6).await;
            let ran = rig.runs[started..].iter();
            let mut ran: Vec<_> = ran.map(|run| (run.side, run.follow)).collect();
            ran.sort_unstable();
            assert_eq!(ran, each);
        }
    });
}

#[test]
fn what_is_sent_while_an_end_that_was_gone_is_tried_again_reaches_it_too() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let (here, there) = (rig.sides[HERE].key.clone(), rig.sides[THERE].key.clone());
        rig.cut.insert(here);
        rig.sides[HERE].post(LINK, "missed");
        rig.beats(3).await;
        rig.cut.clear();
        rig.silent.insert(there);
        rig.round().await;
        assert_eq!(rig.waiting(HERE), 1);
        rig.sides[HERE].post(LINK, "sent meanwhile");
        rig.beats(3).await;
        let started = rig.runs.len();
        rig.beats(3).await;
        assert_eq!(rig.runs.len(), started);
        rig.silent.clear();
        rig.beats(5).await;
        assert_eq!(rig.sides[THERE].posts(), ["missed", "sent meanwhile"]);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        rig.stays_silent().await;
    });
}

#[test]
fn a_letter_this_networks_own_node_held_up_is_written_at_the_head_it_proves_again() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.proves_none.insert(HERE);
        rig.sides[HERE].post(LINK, "held up here");
        rig.beats(5).await;
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("nothing is closed yet")));
        rig.proves_none.clear();
        rig.beats(1).await;
        assert_eq!(rig.sides[THERE].posts(), ["held up here"]);
        rig.beats(3).await;
        rig.stays_silent().await;
    });
}

#[test]
fn a_reason_letters_were_not_written_ends_once_nothing_is_owed() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let there = rig.sides[THERE].key.clone();
        rig.sides[THERE].key = vec![0; 32];
        let request = rig.sides[HERE].asks(LINK, BlobId::Sha256([9; 32]), 9);
        rig.beats(3).await;
        assert!(rig.sides[HERE].link(LINK).refused.is_some());
        rig.sides[HERE].by_board(&Op::Cancel { request }).unwrap();
        rig.beats(2).await;
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        rig.sides[THERE].key = there;
        rig.stays_silent().await;
    });
}

#[test]
fn what_a_role_speaks_is_said_once_an_epoch_until_the_other_end_heard_it() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.loses.insert(THERE);
        rig.sides[HERE].speaks(PACKS, vec![[5; 32]]);
        rig.forgets_what_was_said();
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 1);
        assert_eq!(rig.sides[THERE].heard(PACKS), None);
        rig.round().await;
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 2);
        rig.loses.clear();
        rig.round().await;
        rig.beats(2).await;
        assert_eq!(rig.sides[THERE].heard(PACKS), Some(vec![[5; 32]]));
        rig.beats(2).await;
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_role_the_other_end_does_not_hear_is_told_with_no_reason_left_there() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let unheard = "crosspond/unheard";
        rig.sides[HERE].speaks(unheard, vec![[5; 32]]);
        rig.rounds(3).await;
        assert_eq!(rig.sides[THERE].heard(unheard), None);
        assert_eq!(rig.sides[THERE].link(LINK).refused, None);
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_role_its_program_comes_to_take_from_every_link_is_written_down_by_a_halo() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.sides[HERE].refuses = |op| matches!(op, Op::Spoken { .. });
        rig.sides[HERE].speaks(PACKS, vec![[5; 32]]);
        rig.beats(3).await;
        rig.unrefused();
        let open = EveryLink {
            program: BOARD.into(),
            told: vec![1],
        };
        rig.sides[HERE].every_link.insert(PACKS.into(), open);
        rig.sides[HERE].speaks(PACKS, vec![[5; 32], [6; 32]]);
        rig.beats(3).await;
        let written = Op::Spoken { role: PACKS.into() };
        let refused = &rig.sides[HERE].refused;
        assert!(refused.iter().any(|(op, _)| *op == written), "{refused:?}");
    });
}

#[test]
fn a_role_an_earlier_build_kept_without_its_height_is_told_once_more() {
    run(async |mut rig: Rig| {
        let gone = "crosspond/gone";
        rig.sides[THERE].vote(&Op::Port {
            role: gone.into(),
            from: vec![LINK],
        });
        rig.rounds(5).await;
        assert_eq!(rig.sides[THERE].heard(gone), None);
        let none: Vec<Version> = Vec::new();
        let spoken = crosspond_contract::spoken_key(gone);
        let crosspond = rig.sides[HERE].chain.host(CROSSPOND);
        crosspond
            .borrow_mut()
            .state
            .insert(spoken, abi::encode(&none));
        rig.follows.clear();
        rig.rounds(4).await;
        assert_eq!(rig.sides[THERE].heard(gone), Some(none));
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn an_ack_settled_after_its_standing_was_said_anew_is_told_once() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.loses.insert(HERE);
        let waits = rig.sides[HERE].send(LINK, &Note::Later("waits".into()));
        let settles = rig.sides[HERE].send(LINK, &Note::Later("settles".into()));
        rig.beats(3).await;
        rig.loses.clear();
        rig.round().await;
        rig.beats(3).await;
        let told = rig.sides[THERE].posts();
        let message = told[1].trim_end_matches(" settles").parse().unwrap();
        let by_its_program = Origin::Signed(USER.to_vec());
        let there = &rig.sides[THERE].chain;
        there
            .submit(by_its_program, BOARD, &Note::Settle(message))
            .unwrap();
        rig.beats(4).await;
        let status = |seq| rig.sides[HERE].status(LINK, seq);
        assert!(matches!(status(settles), Some(Status::Done(Ok(_)))));
        assert!(matches!(status(waits), Some(Status::Pending)));
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn an_answer_lost_on_its_way_back_is_said_anew_once_an_epoch_until_it_is_heard() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.loses.insert(HERE);
        let seq = rig.sides[HERE].post(LINK, "answered in the end");
        rig.beats(1).await;
        assert_eq!(rig.sides[THERE].posts(), ["answered in the end"]);
        rig.forgets_what_was_said();
        rig.beats(5).await;
        assert!(rig.letters(THERE) <= 2, "{}", rig.letters(THERE));
        for _ in 0..3 {
            rig.round().await;
            rig.forgets_what_was_said();
            rig.beats(5).await;
            assert!(rig.letters(THERE) <= 2, "{}", rig.letters(THERE));
        }
        rig.loses.clear();
        rig.round().await;
        rig.beats(3).await;
        let status = rig.sides[HERE].status(LINK, seq);
        assert!(matches!(status, Some(Status::Done(Ok(_)))), "{status:?}");
        rig.stays_silent().await;
        rig.unrefused();
    });
}

fn with_an_older_end(rig: &mut Rig) {
    rig.sides[HERE].reads_only(crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE]);
    rig.sides[THERE].rolls_back();
}

#[test]
fn an_end_rolled_back_to_older_code_is_written_in_what_it_reads_once_it_writes() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.sides[THERE].rolls_back();
        rig.sides[HERE].post(LINK, "to an end rolled back");
        rig.rounds(4).await;
        rig.beats(4).await;
        assert_eq!(rig.sides[THERE].posts(), ["to an end rolled back"]);
        let older = crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE];
        assert_eq!(rig.sides[HERE].formats().met, Some(older));
        rig.sides[THERE].set_forward();
        rig.sides[HERE].post(LINK, "to an end set forward again");
        rig.rounds(4).await;
        let posts = rig.sides[THERE].posts();
        assert_eq!(posts.last().unwrap(), "to an end set forward again");
        let newest = crate::versions::VERSIONS.last().copied();
        for side in &rig.sides {
            assert_eq!(side.formats().met, newest);
        }
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn two_ends_that_read_the_newest_format_meet_in_it_whichever_holds_the_other_at_an_older_one() {
    for held in [vec![HERE], vec![THERE], vec![HERE, THERE]] {
        run(async move |mut rig: Rig| {
            rig.settles().await;
            for side in &held {
                rig.sides[*side].reads_only(crate::versions::VERSIONS[3]);
            }
            rig.settles().await;
            let newest = crate::versions::VERSIONS.last().copied();
            for side in &rig.sides {
                assert_eq!(side.formats().met, newest, "{held:?}");
            }
            rig.stays_silent().await;
            rig.unrefused();
        });
    }
}

#[test]
fn an_end_that_reads_its_answer_on_the_stream_it_wrote_is_told_there_what_is_owed_and_the_formats()
{
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.forgets_what_was_said();
        rig.sides[THERE].post(LINK, "owed to it");
        rig.close(THERE).await;
        let older = crate::versions::VERSIONS[BEFORE_LETTERS_WERE_SAID_ONCE];
        let asked = rig.opens_in(older, HERE, THERE, true).await;
        rig.other(asked).finished = true;
        rig.pump().await;
        assert!(rig.ends[asked as usize].finished);
        assert_eq!(rig.letters(THERE), 0);
        let owed =
            |(_, letter): &&(usize, Letter)| matches!(letter, Letter::Land(op) if delivers(op));
        assert_eq!(rig.wrote.iter().filter(owed).count(), 1);
        let formats = Letter::Knows(crate::versions::VERSIONS.to_vec());
        assert_eq!(rig.wrote.last(), Some(&(THERE, formats)));
        rig.rounds(2).await;
        assert_eq!(rig.sides[HERE].posts(), ["owed to it"]);
        rig.unrefused();
    });
}

#[test]
fn two_ends_that_name_no_address_each_write_on_whatever_the_other_has_yet_to_answer() {
    run(async |mut rig: Rig| {
        for side in &rig.sides {
            side.names_no_address();
        }
        rig.settles().await;
        rig.proves_later.insert(THERE);
        let first = rig.sides[HERE].post(LINK, "first");
        rig.beats(1).await;
        let second = rig.sides[HERE].post(LINK, "second");
        rig.beats(1).await;
        assert_eq!(rig.sides[THERE].posts(), ["first", "second"]);
        rig.proves_later.clear();
        rig.pump().await;
        rig.beats(6).await;
        for seq in [first, second] {
            let status = rig.sides[HERE].status(LINK, seq);
            assert!(matches!(status, Some(Status::Done(Ok(_)))), "{status:?}");
        }
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_packet_crosses_once_the_block_after_its_own_is_final_with_no_head_between() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.waits.insert(HERE);
        rig.sides[HERE].post(LINK, "as soon as it is proven");
        rig.head(HERE).await;
        assert!(rig.sides[THERE].posts().is_empty());
        let links_lock = |(_, name): &(Vec<u8>, Vec<u8>)| name.starts_with(b"relay/");
        assert!(!rig.sides[HERE].locks.keys().any(links_lock));
        let next = rig.sides[HERE].height + 1;
        rig.close_at(HERE, next, 0).await;
        rig.pump().await;
        assert_eq!(rig.sides[THERE].posts(), ["as soon as it is proven"]);
        rig.unrefused();
    });
}

#[test]
fn a_relay_whose_halo_cannot_wait_for_a_proof_writes_the_packet_at_the_next_head() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.sides[HERE].post(LINK, "a head later");
        rig.head(HERE).await;
        let next = rig.sides[HERE].height + 1;
        rig.close_at(HERE, next, 0).await;
        rig.pump().await;
        assert!(rig.sides[THERE].posts().is_empty());
        rig.head(HERE).await;
        assert_eq!(rig.sides[THERE].posts(), ["a head later"]);
        rig.unrefused();
    });
}

#[test]
fn a_letter_is_said_once_though_no_block_holds_its_record_yet_and_the_next_one_goes_beside_it() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.forgets_what_was_said();
        rig.pools.insert(HERE);
        rig.sides[HERE].post(LINK, "said once");
        rig.beats(3).await;
        assert_eq!(rig.letters(HERE), 1);
        rig.sides[HERE].post(LINK, "beside it");
        rig.beats(3).await;
        assert_eq!(rig.letters(HERE), 2);
        assert_eq!(rig.sides[THERE].posts(), ["said once", "beside it"]);
        rig.blocks_land(HERE).await;
        rig.beats(6).await;
        rig.stays_silent().await;
    });
}

#[test]
fn a_letter_cut_while_another_link_waits_on_its_open_is_said_again_as_the_next_epoch_opens() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "beyond", 3).await;
        let slow = rig.link(HERE, 2, 1);
        rig.link(2, HERE, slow);
        rig.rounds(4).await;
        let beyond = rig.sides[2].key.clone();
        rig.silent.insert(beyond);
        rig.sides[HERE].post(slow, "to one that never answers");
        rig.breaks.insert(THERE);
        let long = "long".repeat(20_000);
        rig.sides[HERE].post(LINK, &long);
        rig.beats(1).await;
        assert!(rig.waiting(HERE) > 0);
        rig.breaks.clear();
        rig.round().await;
        assert_eq!(rig.sides[THERE].posts(), [long]);
    });
}

#[test]
fn an_end_that_named_no_format_is_written_to_in_an_opening_every_end_reads() {
    run(async |mut rig: Rig| {
        rig.rounds(6).await;
        let formats = store::Map::<LinkId, crosspond_contract::Letters>::new("letters/");
        rig.sides[HERE].forgets(&formats.key(&LINK));
        rig.sides[THERE].rolls_back();
        rig.sides[HERE].post(LINK, "to an end not heard of");
        rig.close(HERE).await;
        rig.head(HERE).await;
        rig.head(HERE).await;
        assert_eq!(rig.sides[THERE].posts(), ["to an end not heard of"]);
    });
}

#[test]
fn an_end_that_predates_letters_is_written_none_and_has_what_it_asks_for_until_it_writes() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.predates_letters().await;
        rig.forgets_what_was_said();
        for _ in 0..4 {
            rig.round().await;
            rig.asks(THERE, HERE, &Ask::Link).await;
        }
        rig.says_nothing();
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        let seq = rig.sides[HERE].post(LINK, "to an end that asks");
        rig.rounds(4).await;
        assert_eq!(rig.letters(HERE), 0);
        let refused = rig.sides[HERE].link(LINK).refused;
        assert!(refused.is_some_and(|why| why.contains("reads no letter")));
        let stuck = |op: &&Op| matches!(op, Op::Stuck { .. });
        assert_eq!(rig.sides[HERE].landed.iter().filter(stuck).count(), 1);
        let started = rig.runs.len();
        rig.rounds(3).await;
        assert_eq!(
            rig.runs.len(),
            started + 3,
            "a wait only the other end can end starts one run an epoch"
        );
        let theirs = Box::new(rig.sides[THERE].link(LINK));
        let told = rig.asks(THERE, HERE, &Ask::Deliveries { theirs }).await;
        let Told::Due(Some(due)) = told else {
            panic!("an end that asks is owed its packet, not {told:?}");
        };
        let relay = Origin::Signed(rig.sides[THERE].key.clone());
        rig.sides[THERE]
            .chain
            .submit(relay, CROSSPOND, &*due)
            .unwrap();
        assert_eq!(rig.sides[THERE].posts(), ["to an end that asks"]);
        rig.sides[THERE].predates_letters = false;
        rig.rounds(6).await;
        let status = rig.sides[HERE].status(LINK, seq);
        assert!(matches!(status, Some(Status::Done(Ok(_)))), "{status:?}");
        let newest = crate::versions::VERSIONS.last().copied();
        assert_eq!(rig.sides[HERE].formats().met, newest);
        assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn what_is_asked_of_an_end_that_predates_letters_is_named_as_waiting_until_it_writes() {
    let asks_a_blob = |side: &Side| {
        side.asks(LINK, BlobId::Sha256([9; 32]), 9);
    };
    let asks_what_it_speaks = |side: &Side| {
        let learn = Op::Learn {
            link: LINK,
            role: "crosspond/asked".into(),
        };
        let user = Origin::Signed(USER.to_vec());
        side.chain.submit(user, CROSSPOND, &learn).unwrap();
    };
    for asks in [asks_a_blob as fn(&Side), asks_what_it_speaks] {
        run(async |mut rig: Rig| {
            rig.rounds(3).await;
            rig.sides[HERE].joined_by(&[0x4a; 32]);
            rig.rounds(3).await;
            rig.predates_letters().await;
            assert_eq!(rig.sides[HERE].link(LINK).refused, None);
            asks(&rig.sides[HERE]);
            rig.forgets_what_was_said();
            rig.rounds(4).await;
            assert_eq!(rig.letters(HERE), 0);
            let refused = rig.sides[HERE].link(LINK).refused;
            let named = refused
                .as_ref()
                .is_some_and(|why| why.contains("asked of it waits"));
            assert!(named, "{refused:?}");
            rig.sides[THERE].predates_letters = false;
            rig.rounds(6).await;
            assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        });
    }
}

#[test]
fn an_older_end_that_calls_each_epoch_news_is_answered_and_both_fall_silent() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        with_an_older_end(&mut rig);
        rig.round().await;
        rig.beats(6).await;
        rig.forgets_what_was_said();
        rig.beats(3).await;
        rig.says_nothing();
        rig.sides[HERE].post(LINK, "to an older end");
        rig.round().await;
        rig.beats(8).await;
        assert_eq!(rig.sides[THERE].posts(), ["to an older end"]);
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn an_older_end_that_repeats_what_it_said_is_answered_again_in_the_same_epoch() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        with_an_older_end(&mut rig);
        rig.round().await;
        rig.beats(6).await;
        let seq = rig.sides[THERE].post(LINK, "from an older end");
        rig.beats(1).await;
        assert_eq!(rig.sides[HERE].posts(), ["from an older end"]);
        rig.loses.insert(THERE);
        rig.beats(4).await;
        rig.loses.clear();
        rig.beats(6).await;
        let status = rig.sides[THERE].status(LINK, seq);
        assert!(matches!(status, Some(Status::Done(Ok(_)))), "{status:?}");
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_link_one_halo_cannot_reach_is_carried_by_the_other_and_names_no_reason() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        let apart = [0x4a; 32];
        rig.sides[HERE].joined_by(&apart);
        rig.rounds(3).await;
        rig.beats(3).await;
        rig.cut.insert(apart.to_vec());
        rig.forgets_what_was_said();
        rig.sides[HERE].post(LINK, "by the one that can");
        for _ in 0..6 {
            rig.beats(1).await;
            assert_eq!(rig.sides[HERE].link(LINK).refused, None);
        }
        assert_eq!(rig.sides[THERE].posts(), ["by the one that can"]);
        let stuck = |op: &&Op| matches!(op, Op::Stuck { .. });
        let told = rig.sides[HERE].landed.iter().filter(stuck).count();
        assert!(told <= 2, "{told}");
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn streams_that_say_nothing_leave_one_run_waiting_however_many_a_linked_end_opens() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let silent = rig.opens(HERE, THERE).await;
        for _ in 0..3 {
            rig.opens(HERE, THERE).await;
        }
        rig.sides[HERE].post(LINK, "past the one that waits");
        rig.beats(4).await;
        assert_eq!(rig.waiting(THERE), 1);
        assert_eq!(rig.sides[THERE].posts(), ["past the one that waits"]);
        rig.other(silent).finished = true;
        rig.pump().await;
        assert_eq!(rig.waiting(THERE), 0);
        rig.stays_silent().await;
        rig.unrefused();
    });
}

#[test]
fn a_letter_longer_than_its_stream_opening_holds_is_read_whole() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let long = "long".repeat(20_000);
        rig.sides[HERE].post(LINK, &long);
        rig.sides[HERE].post(LINK, "short");
        rig.beats(4).await;
        assert_eq!(rig.sides[THERE].posts(), [long.as_str(), "short"]);
        rig.unrefused();
    });
}

#[test]
fn a_letter_is_taken_while_a_blob_asked_of_its_link_is_still_coming() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        rig.loses.insert(THERE);
        let body = b"a pack in two parts".to_vec();
        let offering = &rig.sides[THERE].chain;
        let blob = offering.put_blob("pack", body.clone()).unwrap();
        let request = rig.sides[HERE].asks(LINK, blob, body.len());
        rig.beats(2).await;
        rig.loses.clear();
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, request, &body, 7);
        rig.pump().await;
        rig.sides[THERE].post(LINK, "beside the pack");
        rig.beats(3).await;
        assert_eq!(rig.sides[HERE].posts(), ["beside the pack"]);
        rig.says(coming, &Letter::Part(body[7..].to_vec()));
        rig.other(coming).finished = true;
        rig.pump().await;
        let told = rig.sides[HERE].posts();
        assert!(
            told.iter().any(|told| told.contains("Received")),
            "{told:?}"
        );
        rig.unrefused();
    });
}

#[test]
fn two_halos_that_ask_for_different_things_each_write_a_lost_letter_once() {
    run(async |mut rig: Rig| {
        rig.rounds(3).await;
        rig.sides[HERE].joined_by(&[0x4a; 32]);
        rig.rounds(3).await;
        rig.loses.insert(THERE);
        rig.sides[HERE].asks(LINK, BlobId::Sha256([9; 32]), 9);
        rig.sides[HERE].post(LINK, "told by both");
        rig.beats(3).await;
        rig.forgets_what_was_said();
        rig.beats(5).await;
        assert_eq!(rig.letters(HERE), 0);
        rig.loses.clear();
        rig.rounds(2).await;
        assert_eq!(rig.sides[THERE].posts(), ["told by both"]);
    });
}

#[test]
fn a_linked_end_ends_no_request_asked_of_another() {
    Clocked::default().start(|context| async move {
        let mut rig = Rig::linked(&context).await;
        rig.found(&context, "beyond", 3).await;
        let elsewhere = rig.link(HERE, 2, 1);
        rig.link(2, HERE, elsewhere);
        rig.rounds(4).await;
        rig.loses.insert(2);
        let request = rig.sides[HERE].asks(elsewhere, BlobId::Sha256([9; 32]), 9);
        rig.beats(2).await;
        let stream = rig.opens(THERE, HERE).await;
        rig.says(
            stream,
            &Letter::Unserved {
                request,
                why: "not mine to say".into(),
            },
        );
        rig.other(stream).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].posts(), Vec::<String>::new());
    });
}

#[test]
fn a_packet_the_newest_close_lacks_is_not_sought_through_the_log_before_it() {
    run(async |mut rig: Rig| {
        rig.rounds(6).await;
        rig.close_with(HERE, 3 * PAGE).await;
        rig.sides[HERE].post(LINK, "after the close");
        rig.forgets_what_was_said();
        rig.paged = 0;
        rig.head(HERE).await;
        assert_eq!(rig.paged, 0);
        assert_eq!(rig.letters(HERE), 0);
        rig.beats(1).await;
        assert_eq!(rig.sides[THERE].posts(), ["after the close"]);
        rig.unrefused();
    });
}

#[test]
fn a_blob_asked_again_while_it_is_on_its_way_arrives_and_is_not_failed() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let body = b"a pack on its way";
        let blob = rig.sides[THERE].offers(body);
        rig.sides[HERE].asks(LINK, blob, body.len());
        let here = rig.sides[HERE].key.clone();
        rig.silent.insert(here);
        rig.rounds(3).await;
        assert!(rig.letters(HERE) > 1);
        assert_eq!(rig.sides[HERE].received(), 0);
        rig.silent.clear();
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
    });
}

#[test]
fn a_long_blob_arrives_though_each_writer_lets_its_letter_go_once_written() {
    run(async |mut rig: Rig| {
        rig.rounds(4).await;
        let body = vec![7; 200_000];
        let blob = rig.sides[THERE].offers(&body);
        rig.sides[HERE].asks(LINK, blob, body.len());
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
        assert_eq!(rig.outlived, 0);
        rig.unrefused();
    });
}

#[test]
fn a_short_blob_arrives_though_its_reader_starts_after_it_was_written() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let body = b"a small picture";
        let blob = rig.sides[THERE].offers(body);
        rig.settles().await;
        rig.hears_later.insert(HERE);
        rig.sides[HERE].asks(LINK, blob, body.len());
        rig.beats(2).await;
        rig.letters_arrive().await;
        rig.beats(2).await;
        assert_eq!(rig.outlived, 0);
        assert_eq!(rig.sides[HERE].received(), 1);
        rig.unrefused();
    });
}

#[test]
fn a_packet_arrives_though_its_reader_starts_after_its_writer_recorded_it() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.hears_later.insert(THERE);
        rig.sides[HERE].post(LINK, "read late");
        rig.beats(2).await;
        rig.letters_arrive().await;
        assert_eq!(rig.outlived, 0);
        assert_eq!(rig.sides[THERE].posts(), ["read late"]);
        rig.unrefused();
    });
}

#[test]
fn a_blob_whose_stream_is_cut_on_its_way_is_asked_for_again() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let body = b"a pack cut on its way";
        let blob = rig.sides[THERE].offers(body);
        rig.settles().await;
        rig.loses.insert(THERE);
        let request = rig.sides[HERE].asks(LINK, blob, body.len());
        rig.beats(2).await;
        rig.loses.clear();
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, request, body, 7);
        rig.pump().await;
        rig.beats(2).await;
        rig.outlives(coming ^ 1);
        assert_eq!(rig.outlived, 1);
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
    });
}

#[test]
fn a_blob_cut_after_it_was_served_is_served_again_and_arrives() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let body = vec![7; 200_000];
        let blob = rig.sides[THERE].offers(&body);
        rig.breaks.insert(HERE);
        rig.sides[HERE].asks(LINK, blob, body.len());
        rig.rounds(3).await;
        let served = |(by, letter): &(usize, Letter)| match letter {
            Letter::Blob { .. } => *by == THERE,
            _ => false,
        };
        assert!(rig.wrote.iter().any(served));
        assert_eq!(rig.sides[HERE].received(), 0);
        rig.breaks.clear();
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
    });
}

#[test]
fn a_letter_cut_among_its_blobs_keeps_those_that_came_and_the_rest_are_asked_for_again() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let bodies: [&[u8]; 3] = [b"the first pack", b"the second pack", b"the third pack"];
        let blobs = bodies.map(|body| rig.sides[THERE].offers(body));
        rig.loses.insert(THERE);
        let requests = [0, 1, 2].map(|at| rig.sides[HERE].asks(LINK, blobs[at], bodies[at].len()));
        rig.beats(2).await;
        rig.loses.clear();
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, requests[0], bodies[0], bodies[0].len());
        rig.brings(coming, requests[1], bodies[1], 7);
        rig.other(coming).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].received(), 1);
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 3);
    });
}

#[test]
fn a_link_is_asked_for_no_blob_while_it_is_still_bringing_one() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let (first, second) = (b"the first pack", b"the second pack");
        let blobs = [
            rig.sides[THERE].offers(first),
            rig.sides[THERE].offers(second),
        ];
        rig.loses.insert(THERE);
        let request = rig.sides[HERE].asks(LINK, blobs[0], first.len());
        rig.sides[HERE].asks(LINK, blobs[1], second.len());
        rig.beats(2).await;
        rig.loses.clear();
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, request, first, 7);
        rig.pump().await;
        rig.forgets_what_was_said();
        rig.rounds(2).await;
        assert!(!rig.wrote.iter().any(asks_for_blobs));
        rig.says(coming, &Letter::Part(first[7..].to_vec()));
        rig.other(coming).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].received(), 1);
        rig.rounds(2).await;
        assert_eq!(rig.sides[HERE].received(), 2);
    });
}

#[test]
fn blobs_two_letters_bring_at_once_all_arrive_and_none_is_asked_for_again() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let bodies: [&[u8]; 2] = [b"the first pack", b"the second pack"];
        let blobs = bodies.map(|body| rig.sides[THERE].offers(body));
        rig.settles().await;
        rig.loses.insert(THERE);
        let requests = [0, 1].map(|at| rig.sides[HERE].asks(LINK, blobs[at], bodies[at].len()));
        rig.beats(2).await;
        rig.loses.clear();
        rig.forgets_what_was_said();
        rig.keeps_later.insert(HERE);
        for (request, body) in requests.into_iter().zip(bodies) {
            let coming = rig.opens(THERE, HERE).await;
            rig.brings(coming, request, body, body.len());
            rig.other(coming).finished = true;
            rig.pump().await;
        }
        rig.beats(2).await;
        rig.keeps_later.clear();
        rig.pump().await;
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 2);
        assert!(!rig.wrote.iter().any(asks_for_blobs));
    });
}

#[test]
fn a_link_is_asked_for_no_blob_until_the_last_of_the_letters_that_bring_one_ends() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let (first, second) = (b"the first pack", b"the second pack");
        let blobs = [
            rig.sides[THERE].offers(first),
            rig.sides[THERE].offers(second),
        ];
        rig.loses.insert(THERE);
        let first_asked = rig.sides[HERE].asks(LINK, blobs[0], first.len());
        let second_asked = rig.sides[HERE].asks(LINK, blobs[1], second.len());
        rig.beats(2).await;
        rig.loses.clear();
        rig.forgets_what_was_said();
        let brings_first = rig.opens(THERE, HERE).await;
        rig.brings(brings_first, first_asked, first, 7);
        rig.pump().await;
        let brings_second = rig.opens(THERE, HERE).await;
        rig.brings(brings_second, second_asked, second, 7);
        rig.pump().await;
        rig.says(brings_first, &Letter::Part(first[7..].to_vec()));
        rig.other(brings_first).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].received(), 1);
        let refuses_second = rig.opens(THERE, HERE).await;
        rig.says(
            refuses_second,
            &Letter::Unserved {
                request: second_asked,
                why: "served already".into(),
            },
        );
        rig.other(refuses_second).finished = true;
        rig.pump().await;
        rig.rounds(2).await;
        assert!(!rig.wrote.iter().any(asks_for_blobs));
        rig.says(brings_second, &Letter::Part(second[7..].to_vec()));
        rig.other(brings_second).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].received(), 2);
    });
}

#[test]
fn blobs_requested_in_one_block_are_claimed_in_one_and_asked_for_in_one_letter() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let bodies: [&[u8]; 3] = [b"the first pack", b"the second pack", b"the third pack"];
        let blobs = bodies.map(|body| rig.sides[THERE].offers(body));
        rig.settles().await;
        rig.forgets_what_was_said();
        rig.pools.insert(HERE);
        for (blob, body) in blobs.iter().zip(bodies) {
            rig.sides[HERE].asks(LINK, *blob, body.len());
        }
        rig.head(HERE).await;
        rig.one_block_lands(HERE).await;
        let claims = |op: &&Op| matches!(op, Op::Claim { .. });
        assert_eq!(rig.sides[HERE].landed.iter().filter(claims).count(), 3);
        rig.blocks_land(HERE).await;
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 3);
        assert_eq!(
            rig.wrote
                .iter()
                .filter(|wrote| asks_for_blobs(wrote))
                .count(),
            1
        );
    });
}

#[test]
fn an_ask_proven_in_an_epoch_the_other_end_left_is_not_answered_and_the_next_one_is() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let body = b"a pack asked for late";
        let blob = rig.sides[THERE].offers(body);
        rig.loses.insert(HERE);
        rig.sides[HERE].asks(LINK, blob, body.len());
        rig.beats(3).await;
        let asked = rig.wrote.iter().find(|wrote| asks_for_blobs(wrote));
        let (_, late) = asked.cloned().expect("the blob was asked for");
        rig.sides[HERE].post(LINK, "proven in a later epoch");
        rig.rounds(2).await;
        rig.loses.clear();
        rig.forgets_what_was_said();
        rig.failed.clear();
        let stream = rig.opens(HERE, THERE).await;
        rig.says(stream, &late);
        rig.other(stream).finished = true;
        rig.pump().await;
        assert_eq!(rig.letters(THERE), 0);
        let (at, why) = rig.failed.pop().expect("the run names what it left unsaid");
        assert_eq!(at, THERE);
        assert!(why.message.contains("refused as stale"), "{why:?}");
        rig.rounds(2).await;
        assert_eq!(rig.sides[HERE].received(), 1);
    });
}

#[test]
fn a_blob_its_node_could_not_keep_is_asked_for_again() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let body = b"a pack with nowhere to go";
        let blob = rig.sides[THERE].offers(body);
        rig.keeps_none.insert(HERE);
        rig.sides[HERE].asks(LINK, blob, body.len());
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 0);
        rig.keeps_none.clear();
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
    });
}

const PACK: &[u8] = b"a pack its asker keeps";

#[test]
fn a_blob_a_letter_brought_is_kept_by_its_asker_alone() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let blob = rig.sides[THERE].offers(PACK);
        rig.sides[HERE].asks(LINK, blob, PACK.len());
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Asker);
        rig.sides[HERE].lets_go_of_what_came();
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Nobody);
        assert_eq!(rig.sides[THERE].keeps(&blob), Custody::Bundle);
        rig.unrefused();
    });
}

#[test]
fn a_blob_this_node_had_put_before_a_restart_is_kept_by_its_asker_alone() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let blob = rig.sides[HERE].holds("pack", PACK);
        rig.forgets_what_was_said();
        rig.sides[HERE].asks(LINK, blob, PACK.len());
        rig.beats(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
        assert!(!rig.wrote.iter().any(asks_for_blobs));
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Asker);
        rig.unrefused();
    });
}

#[test]
fn a_blob_its_asker_does_not_hold_stays() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let blob = rig.sides[THERE].offers(PACK);
        rig.sides[HERE].asks_told(TOLD_CARRIED_AND_NOT_HELD, LINK, blob, PACK.len());
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 1);
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Bundle);
        rig.unrefused();
    });
}

#[test]
fn a_blob_whose_request_is_cancelled_as_it_is_put_is_let_go() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.failed.clear();
        let blob = rig.sides[THERE].offers(PACK);
        rig.keeps_later.insert(HERE);
        let request = rig.sides[HERE].asks(LINK, blob, PACK.len());
        rig.beats(2).await;
        rig.sides[HERE].cancels(request);
        rig.keeps_later.clear();
        rig.pump().await;
        assert_eq!(rig.sides[HERE].bundles, [blob]);
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Nobody);
        assert_eq!(rig.sides[HERE].posts(), ["carried Cancelled"]);
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
    });
}

#[test]
fn a_blob_whose_request_is_cancelled_on_its_way_is_not_put() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.failed.clear();
        let blob = rig.sides[THERE].offers(PACK);
        rig.loses.insert(THERE);
        let request = rig.sides[HERE].asks(LINK, blob, PACK.len());
        rig.beats(2).await;
        rig.loses.clear();
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, request, PACK, 7);
        rig.pump().await;
        rig.sides[HERE].cancels(request);
        rig.says(coming, &Letter::Part(PACK[7..].to_vec()));
        rig.other(coming).finished = true;
        rig.pump().await;
        assert!(rig.sides[HERE].bundles.is_empty());
        assert!(rig.failed.is_empty(), "{:?}", rig.failed);
    });
}

#[test]
fn the_letter_that_brought_a_blob_alone_ends_its_request() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let blob = rig.sides[THERE].offers(PACK);
        rig.loses.insert(THERE);
        let request = rig.sides[HERE].asks(LINK, blob, PACK.len());
        rig.beats(2).await;
        rig.loses.clear();
        rig.pools.insert(HERE);
        let coming = rig.opens(THERE, HERE).await;
        rig.brings(coming, request, PACK, PACK.len());
        rig.other(coming).finished = true;
        rig.pump().await;
        assert_eq!(rig.sides[HERE].bundles, [blob]);
        rig.head(HERE).await;
        rig.one_block_lands(HERE).await;
        assert_eq!(rig.sides[HERE].received(), 1);
        rig.blocks_land(HERE).await;
        assert_eq!(rig.sides[HERE].keeps(&blob), Custody::Asker);
        rig.unrefused();
    });
}

#[test]
fn a_node_that_may_not_sign_to_blobs_brings_them_as_before() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        rig.failed.clear();
        rig.signs_for_crosspond_alone.insert(HERE);
        let there = &mut rig.sides[THERE];
        let blobs = [there.offers(PACK), there.offers(b"another pack")];
        rig.sides[HERE].asks(LINK, blobs[0], PACK.len());
        rig.rounds(3).await;
        rig.sides[HERE].asks(LINK, blobs[1], b"another pack".len());
        rig.rounds(3).await;
        assert_eq!(rig.sides[HERE].received(), 2);
        let refused = |(_, error): &(usize, Error)| error.code == program::code::UNAUTHORIZED;
        assert!(rig.failed.iter().all(refused), "{:?}", rig.failed);
        for blob in &blobs {
            assert_eq!(rig.sides[HERE].keeps(blob), Custody::Bundle);
        }
    });
}

#[test]
fn a_link_whose_relays_were_taken_away_starts_no_run_until_one_is_named() {
    run(async |mut rig: Rig| {
        rig.settles().await;
        let relays: Vec<Relay> = (rig.sides[HERE].relays(LINK).iter())
            .map(|key| relay(key))
            .collect();
        let named = |relays| Op::Relays { link: LINK, relays };
        rig.sides[HERE].vote(&named(Vec::new()));
        rig.sides[HERE].post(LINK, "held until a relay is named");
        rig.rounds(2).await;
        let started = rig.runs.len();
        rig.beats(3).await;
        assert_eq!(rig.runs.len(), started);
        assert_eq!(rig.sides[THERE].posts(), Vec::<String>::new());
        rig.sides[HERE].vote(&named(relays));
        rig.rounds(2).await;
        assert_eq!(rig.sides[THERE].posts(), ["held until a relay is named"]);
    });
}
