//! forge-sync over a `MockHost` whose forge, crosspond, programs, halo and identity roles answer as
//! scripted: a mirror made, walked page by page and part by part, moved and ended, and live packs.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::awaiting::{self, Step};
use ::program::implements::Called;
use ::program::{
    AccountNumber, Cause, Env, Error, MessageId, MockHost, Outcome, Principal, Program, code,
    not_found,
};
use abi::Roles;
use abi::open::Open;
use crosspond_role::Unlinked;
use crosspond_trait::mock;
use crosspond_trait::{
    Carried, Carrying, Delivery, Here, Links, Op as Crosses, OpenedBy, Packet, Wanted, Which,
    Withdrawn,
};
use forge_contract::{Bounds, Received, RefDecided, Repo, Settings};
use forge_sync_protocol::{Answer, Code, PAGE, Ref};
use halo_role::{Computer, Later, Lent, Placement, Share, Terms, Working};
use identity_role::mock::HostIdentity;
use identity_role::{Kind, Profile};
use programs_role::Holder;
use protocol::{Delivered, Envelope, Peer, Protocol, Version};

use crate::{
    BlobId, ForgeSync, HashKind, Mirror, NetworkId, Op, PROGRAM, Pack, Query, Reply, Shared,
    Syncing,
};

mod copies;
mod offered;
mod published;
mod sharing;

const HOLDER: AccountNumber = 21;
const STRANGER: AccountNumber = 99;
const OWN: AccountNumber = 900;
const HERE: AccountNumber = abi::FOREIGN | 4;
const THEIRS: AccountNumber = 40;
const LINK: u64 = 3;
const OTHER_LINK: u64 = 4;
const LOCAL: &str = "upstream-programs";
const REPO: &str = "programs";
const OTHER_REPO: &str = "core";
const MAIN: &str = "refs/heads/main";
const CROSSPOND: &str = "crosspond";
const FORGE: &str = "ducktape-industries/forge";
const AWAITS: &str = "awaits";
const SUBSCRIPTIONS: &str = "ducktape-industries/subscriptions";
const APPROVALS: &str = "ducktape-industries/approvals";
const THEM: NetworkId = [9; 32];
const NODE: [u8; 32] = [5; 32];
const OTHER_NODE: [u8; 32] = [6; 32];
const FIRST: BlobId = BlobId::Sha256([7; 32]);
const SECOND: BlobId = BlobId::Sha256([8; 32]);
const LEN: u64 = 5;
const BY_ITS_ROLE: u64 = 6;
const BY_AN_ACCOUNT: u64 = 7;
const BOUNDS: Bounds = Bounds {
    max_objects: 100,
    max_delta_depth: 8,
    max_object_size: 1 << 20,
    push_walk: 100,
    fetch_walk: 100,
    merge_cost: 100,
    page_size: 64,
    log_walk: 100,
    tree_walk: 100,
    diff_bytes: 1 << 20,
    blob_bytes: 1 << 20,
    record_bytes: 1 << 20,
};

struct World {
    local: Option<Repo>,
    held: Vec<(&'static str, char)>,
    archived: bool,
    closed: bool,
    shut: bool,
    opened_by: OpenedBy,
    /// A network offered to this one that no link is open to yet.
    unlinked: Option<Unlinked>,
    links_held_by: crosspond_trait::Holder,
    placed: Vec<[u8; 32]>,
    spoken: Vec<Version>,
}

type TheWorld = Rc<RefCell<World>>;

fn oid(digit: char) -> String {
    digit.to_string().repeat(40)
}

fn roles() -> Roles {
    MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([
            (abi::role::CROSSPOND.to_owned(), CROSSPOND.into()),
            (forge_contract::ROLE.to_owned(), FORGE.into()),
            (subscriptions_trait::NAME.to_owned(), SUBSCRIPTIONS.into()),
            (approvals_trait::NAME.to_owned(), APPROVALS.into()),
        ])
        .collect()
}

/// Where crosspond says that the link closed.
fn closes() -> String {
    crosspond_trait::announced_at(&CROSSPOND.into(), LINK).unwrap()
}

fn base() -> Env {
    Env {
        roles: roles(),
        ..MockHost::env(PROGRAM)
    }
}

fn signed(account: AccountNumber) -> Env {
    base().signed(vec![account as u8; 32], Some(account))
}

fn by_node(node: [u8; 32]) -> Env {
    base().signed(node.to_vec(), None)
}

fn from_crosspond() -> Env {
    base().from_program(CROSSPOND, None)
}

fn delivered() -> Env {
    base().from_program(CROSSPOND, Some(HERE))
}

fn decoded<T: borsh::BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(::program::kernel::error_from)
}

fn unsupported(asked: impl std::fmt::Debug) -> Error {
    Error::new(code::UNSUPPORTED, format!("{asked:?}"))
}

fn repo_owned_by(owner: AccountNumber, hash: HashKind) -> Repo {
    Repo {
        hash,
        owner: Principal::Account(owner),
        settings: Settings {
            head: MAIN.into(),
            allow_force: true,
            allow_delete: true,
        },
        refs_count: 0,
        last_activity: 0,
    }
}

fn held_refs<'w>(world: &'w World, repo: &str) -> Result<&'w [(&'static str, char)], Error> {
    match repo {
        REPO | OTHER_REPO => Ok(&[(MAIN, 'a')]),
        LOCAL => Ok(&world.held),
        _ => Err(not_found(format!("no repository {repo}"))),
    }
}

fn named((name, digit): &(&str, char)) -> forge_contract::RefName {
    forge_contract::RefName {
        name: (*name).into(),
        target: oid(*digit),
    }
}

fn forge_role(world: &World, env: &Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    use forge_contract::{PageResponse, Query, RefInfo, RefName, Reply, RepoInfo};
    let height = env.height;
    let reply = match decoded::<Query>(request)? {
        Query::Repo { repo: name } => {
            let repo = match name.as_str() {
                REPO | OTHER_REPO => Some(repo_owned_by(HOLDER, HashKind::Sha1)),
                LOCAL => world.local.clone(),
                _ => None,
            };
            let repo = repo.ok_or_else(|| not_found(format!("no repository {name}")))?;
            Reply::Repo {
                height,
                repo: RepoInfo { name, repo },
                bounds: BOUNDS,
            }
        }
        Query::Archived { .. } => Reply::Archived {
            height,
            archived: world.archived,
        },
        Query::RefNames { repo, prefix, .. } => Reply::RefNames {
            height,
            page: PageResponse {
                height,
                items: held_refs(world, &repo)?
                    .iter()
                    .filter(|(name, _)| name.starts_with(&prefix))
                    .map(named)
                    .collect(),
                next: None,
            },
        },
        Query::RefsAfter { repo, after, limit } => {
            let mut rows = held_refs(world, &repo)?
                .iter()
                .filter(|(name, _)| after.as_deref().is_none_or(|after| *name > after))
                .map(named);
            let refs: Vec<RefName> = rows.by_ref().take(limit as usize).collect();
            let more = rows.next().is_some();
            Reply::RefsAfter { height, refs, more }
        }
        Query::RefsNamed { repo, names } => {
            let held = held_refs(world, &repo)?;
            let named = names.into_iter().filter_map(|name| {
                let stands = held.iter().find(|(held, _)| held.as_bytes() == name)?;
                let target = oid(stands.1);
                Some(RefInfo { name, target })
            });
            Reply::RefsNamed(named.collect())
        }
        other => return Err(unsupported(other)),
    };
    Ok(abi::encode(&reply))
}

fn crosspond_role(world: &World, request: &[u8]) -> Result<Vec<u8>, Error> {
    use crosspond_trait::{Query, Reply};
    let reply = match mock::asked(request) {
        Some(Query::Sender { message, .. }) => {
            Reply::Sender((message == BY_ITS_ROLE).then_some(LINK))
        }
        Some(Query::Link { .. }) => Reply::Link(Some(linked(world))),
        Some(Query::Links { which, .. }) => {
            let is_one = match which {
                Which::Heard { .. } => !(world.shut | world.closed),
                Which::To(network) => network == THEM && world.unlinked.is_none(),
                Which::Called(_) => false,
            };
            Reply::Links(Links {
                links: is_one.then_some(LINK).into_iter().collect(),
                next: None,
            })
        }
        Some(Query::Here) => Reply::Here(Here {
            holder: world.links_held_by.clone(),
            ..mock::home([4; 32])
        }),
        None => match decoded::<crosspond_contract::Query>(request)? {
            crosspond_contract::Query::RoleFrom { .. } => {
                let stands = crosspond_contract::RoleFrom {
                    open: (!world.shut).then_some(LINK),
                    decided: false,
                };
                return Ok(abi::encode(&crosspond_contract::Reply::RoleFrom(stands)));
            }
            crosspond_contract::Query::Unlinked { .. } => {
                let unlinked = world.unlinked.as_ref().map(Open::of);
                return Ok(abi::encode(&::crosspond_role::Reply::Unlinked(unlinked)));
            }
            other => return Err(unsupported(other)),
        },
    };
    Ok(abi::encode(&reply))
}

fn linked(world: &World) -> crosspond_trait::Linked {
    let row = crosspond_trait::Link {
        closed: world.closed,
        ..mock::confirmed(THEM, "sealpond", 1)
    };
    crosspond_trait::Linked {
        opened_by: Some(world.opened_by).filter(|_| !world.shut),
        ..mock::linked(row, Some(world.spoken.clone()))
    }
}

fn programs_role(_: Env, request: &[u8]) -> Result<Vec<u8>, Error> {
    match decoded::<programs_role::Query>(request)? {
        programs_role::Query::Names { names, .. } => {
            let held = programs_role::mock::held(names, Some(Holder::Account(HOLDER)));
            Ok(abi::encode(&held))
        }
        programs_role::Query::Program(_) => Ok(abi::encode(&programs_role::Reply::Program {
            height: 1,
            entry: None,
        })),
        other => Err(unsupported(other)),
    }
}

fn placed(node: Vec<u8>) -> Open<Working> {
    Open::of(&Working {
        placement: Placement {
            id: 1,
            node,
            program: PROGRAM.into(),
            code: BlobId::Sha256([1; 32]),
            grants: Vec::new(),
            folder: None,
            by: HOLDER,
            since: 1,
        },
        terms: Terms::default(),
    })
}

fn listed(key: Vec<u8>) -> Open<Computer> {
    let lent = Lent {
        share: Open::of(&Share::default()),
        most: None,
        anyone: Later(false),
    };
    Open::of(&Computer {
        key,
        owner: Some(1),
        since: 1,
        beside: None,
        runs: None,
        lent: Open::of(&lent),
    })
}

fn halo_role(world: &World, request: &[u8]) -> Result<Vec<u8>, Error> {
    use halo_role::{Query, Reply, Which};
    let next = None;
    let reply = match decoded::<Query>(request)? {
        Query::Computers {
            which: Which::Keys(keys),
            ..
        } => Reply::Computers {
            computers: keys.into_iter().map(listed).collect(),
            next,
        },
        Query::Slots { node, .. } => {
            let runs = world.placed.iter().map(|placed| placed.to_vec());
            let asked = runs.filter(|placed| node.as_ref().is_none_or(|node| node == placed));
            Reply::Slots {
                slots: asked.map(placed).collect(),
                next,
            }
        }
        other => return Err(unsupported(other)),
    };
    Ok(abi::encode(&reply))
}

/// One where the network over the link may copy everything.
fn host() -> (MockHost, TheWorld) {
    let (host, world) = sharing_nothing();
    let every = Op::Share {
        network: THEM,
        repos: Shared::All,
        asked: None,
    };
    run(&host, signed(HOLDER), every).unwrap();
    host.take_emitted();
    (host, world)
}

fn sharing_nothing() -> (MockHost, TheWorld) {
    let world = Rc::new(RefCell::new(World {
        local: Some(repo_owned_by(OWN, HashKind::Sha1)),
        held: vec![(MAIN, 'b'), ("refs/heads/old", 'c'), ("refs/tags/v1", 'd')],
        archived: false,
        closed: false,
        shut: false,
        opened_by: OpenedBy::Name,
        unlinked: None,
        links_held_by: crosspond_trait::Holder::Account(HOLDER),
        placed: vec![NODE, OTHER_NODE],
        spoken: forge_sync_protocol::Op::VERSIONS.to_vec(),
    }));
    let host = MockHost::default();
    host.identity(vec![
        Profile {
            number: HOLDER,
            name: "dana".to_owned(),
            kind: Kind::User,
        },
        Profile {
            number: OWN,
            name: "forge-sync".to_owned(),
            kind: Kind::System(PROGRAM.into()),
        },
        Profile {
            number: HERE,
            name: "sealpond/forge-sync".to_owned(),
            kind: Kind::Foreign {
                link: LINK,
                account: THEIRS,
            },
        },
    ]);
    {
        let mut mock = host.borrow_mut();
        mock.siblings
            .insert("programs".into(), Box::new(programs_role));
        let of = world.clone();
        mock.siblings.insert(
            CROSSPOND.into(),
            Box::new(move |_, request| crosspond_role(&of.borrow(), request)),
        );
        let of = world.clone();
        mock.siblings.insert(
            FORGE.into(),
            Box::new(move |env, request| forge_role(&of.borrow(), &env, request)),
        );
        let of = world.clone();
        mock.siblings.insert(
            "halo".into(),
            Box::new(move |_, request| halo_role(&of.borrow(), request)),
        );
        for blob in [FIRST, SECOND] {
            let kind = "pack".to_owned();
            let body = vec![0; LEN as usize];
            mock.blobs.insert(blob, abi::Blob { kind, body });
        }
    }
    (host, world)
}

fn ran(host: &MockHost, env: Env, payload: &[u8]) -> Result<(), Error> {
    host.attempt(
        || match awaiting::start::<ForgeSync>(host.exec(env), payload) {
            Step::Done(done) => done,
            Step::Parked(_) => panic!("{payload:?} waits for an answer"),
        },
    )
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    ran(host, env, &abi::encode(&op))
}

fn replied(host: &MockHost, target: &str, seq: u64, outcome: Outcome) {
    let id = MessageId {
        program: target.into(),
        seq,
    };
    ForgeSync::reply(&host.exec(base()), &id, &outcome).unwrap();
}

fn applied(host: &MockHost, target: &str, seq: u64, output: Vec<u8>) {
    replied(host, target, seq, Outcome::Applied { output });
}

fn peer() -> Peer {
    Peer {
        link: LINK,
        account: THEIRS,
        here: HERE,
        version: *forge_sync_protocol::Op::VERSIONS.last().unwrap(),
    }
}

fn comes_over_the_link(
    host: &MockHost,
    message: u64,
    op: &forge_sync_protocol::Op,
) -> Result<(), Error> {
    let envelope = Envelope {
        version: peer().version,
        op: abi::encode(op),
    };
    let delivered_op = Delivered {
        via: Some(forge_sync_protocol::Op::ROLE.to_owned()),
        op: abi::encode(&envelope),
    };
    let env = Env {
        cause: Cause::Message(MessageId {
            program: CROSSPOND.into(),
            seq: message,
        }),
        ..delivered()
    };
    ran(host, env, &abi::encode(&delivered_op))
}

struct Sent {
    crosspond: Vec<(u64, Crosses)>,
    forge: Vec<(u64, forge_contract::Op)>,
    booked: usize,
    ended: Vec<awaits_role::WorkEnd>,
    subscribed: Vec<String>,
    subscribed_at_roles: Vec<(String, Vec<String>)>,
    unsubscribed: Vec<String>,
    settled: Vec<approvals_trait::Op>,
    withdrawn: Vec<u64>,
}

fn sent(host: &MockHost) -> Sent {
    let mut sent = Sent {
        crosspond: Vec::new(),
        forge: Vec::new(),
        booked: 0,
        subscribed: Vec::new(),
        subscribed_at_roles: Vec::new(),
        unsubscribed: Vec::new(),
        ended: Vec::new(),
        settled: Vec::new(),
        withdrawn: Vec::new(),
    };
    for (seq, emitted) in (0..).zip(host.take_emitted()) {
        let payload = &emitted.message.payload;
        match emitted.message.target.as_str() {
            CROSSPOND => sent.crosspond.push((seq, mock::told(payload).unwrap())),
            SUBSCRIPTIONS => match Called::opened::<subscriptions_trait::Op, _>(payload).unwrap() {
                subscriptions_trait::Op::Subscribe {
                    at: subscriptions_trait::Place::Address(address),
                    ..
                } => sent.subscribed.push(address),
                subscriptions_trait::Op::Subscribe {
                    at: subscriptions_trait::Place::Role { role, tail },
                    ..
                } => sent.subscribed_at_roles.push((role, tail)),
                subscriptions_trait::Op::Unsubscribe {
                    at: subscriptions_trait::Place::Address(address),
                } => sent.unsubscribed.push(address),
                op => panic!("{op:?}"),
            },
            APPROVALS => match Called::opened::<approvals_trait::Op, _>(payload) {
                Some(told) => sent.settled.push(told),
                None => match decoded(payload).unwrap() {
                    approvals_contract::Op::Withdraw { n } => sent.withdrawn.push(n),
                    op => panic!("{op:?}"),
                },
            },
            FORGE => sent.forge.push((seq, decoded(payload).unwrap())),
            AWAITS => match decoded(payload).unwrap() {
                awaits_role::Op::End { outcome, .. } => sent.ended.push(outcome),
                op => panic!("{op:?}"),
            },
            _ => sent.booked += 1,
        }
    }
    sent
}

fn said(op: &Crosses) -> forge_sync_protocol::Op {
    let Crosses::Send(Packet { op, role, .. }) = op else {
        panic!("{op:?} is no send");
    };
    assert_eq!(role, forge_sync_protocol::Op::ROLE);
    let envelope: Envelope = decoded(op).unwrap();
    decoded(&envelope.op).unwrap()
}

fn answer(host: &MockHost, ask: u64, answer: Answer) {
    answered(host, ask, Ok(abi::encode(&answer)));
}

fn answered(host: &MockHost, ask: u64, result: Result<Vec<u8>, abi::Refusal>) {
    let delivery = Delivery {
        to: LINK,
        seq: 1,
        result,
    };
    let op = Op::Answered {
        local: LOCAL.into(),
        ask,
        delivery,
    };
    run(host, from_crosspond(), op).unwrap();
}

fn mirror(host: &MockHost) -> Mirror {
    let asked = Query::Mirror {
        local: LOCAL.into(),
    };
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::Mirror(Some(row)) => row,
        other => panic!("{other:?}"),
    }
}

fn pack_row(host: &MockHost, n: u64) -> Option<Pack> {
    match ForgeSync::query(&host.query(base()), Query::Pack { n }).unwrap() {
        Reply::Pack(row) => row,
        other => panic!("{other:?}"),
    }
}

fn mirror_op() -> Op {
    Op::Mirror {
        local: LOCAL.into(),
        link: LINK,
        repo: REPO.into(),
    }
}

fn sync_op() -> Op {
    Op::Sync {
        local: LOCAL.into(),
    }
}

fn compare_op() -> Op {
    Op::Compare {
        local: LOCAL.into(),
    }
}

fn take_op() -> Op {
    Op::Take {
        local: LOCAL.into(),
    }
}

fn unstage_op() -> Op {
    Op::Unstage {
        local: LOCAL.into(),
    }
}

fn proven(name: &str, digit: char) -> Ref {
    Ref {
        name: name.into(),
        oid: oid(digit),
    }
}

fn code_of(blob: BlobId) -> Code {
    Code { blob, len: LEN }
}

fn is(hash: HashKind) -> Answer {
    Answer::Repo {
        hash,
        head: MAIN.into(),
    }
}

fn main_moved() -> Answer {
    Answer::Refs {
        refs: vec![proven(MAIN, 'e')],
        next: None,
    }
}

fn reading(host: &MockHost) {
    run(host, signed(HOLDER), mirror_op()).unwrap();
    answer(host, 1, is(HashKind::Sha1));
    assert!(matches!(
        mirror(host).state,
        Syncing::Reading { ask: 2, .. }
    ));
}

fn packing(host: &MockHost) {
    reading(host);
    answer(host, 2, main_moved());
    run(host, signed(STRANGER), compare_op()).unwrap();
    assert!(matches!(
        mirror(host).state,
        Syncing::Packing { ask: 3, .. }
    ));
    sent(host);
}

fn landing(host: &MockHost) {
    packing(host);
    told_parts(host, 3, &[FIRST]).unwrap();
    requested(host, FIRST, 77);
    carried(host, 77, FIRST);
    assert!(matches!(mirror(host).state, Syncing::Landing { .. }));
}

fn told_parts(host: &MockHost, ask: u64, blobs: &[BlobId]) -> Result<(), Error> {
    told_parts_cut(host, ask, blobs, &[])
}

fn told_parts_cut(
    host: &MockHost,
    ask: u64,
    blobs: &[BlobId],
    cut: &[String],
) -> Result<(), Error> {
    let parts = blobs.iter().map(|blob| code_of(*blob)).collect();
    host.attempt(|| {
        <ForgeSync as forge_sync_protocol::ForgeSync>::parts(
            &host.exec(delivered()),
            &peer(),
            ask,
            parts,
            cut.to_vec(),
        )
    })
}

fn told_unpackable(host: &MockHost, ask: u64) {
    host.attempt(|| {
        <ForgeSync as forge_sync_protocol::ForgeSync>::unpackable(
            &host.exec(delivered()),
            &peer(),
            ask,
            "gone".into(),
        )
    })
    .unwrap();
}

fn requested(host: &MockHost, wanted: BlobId, request: u64) {
    let sent = sent(host).crosspond;
    let (seq, Crosses::Request(Wanted { blob, len, .. })) = &sent[0] else {
        panic!("{sent:?}");
    };
    assert_eq!((*blob, *len), (wanted, LEN));
    applied(host, CROSSPOND, *seq, abi::encode(&request));
}

fn lets_go(op: &Crosses, request: u64) -> bool {
    matches!(op, Crosses::Withdraw(Withdrawn::Asked(asked)) if asked.number() == request)
}

fn carried(host: &MockHost, request: u64, blob: BlobId) {
    let op = Op::Carried {
        local: LOCAL.into(),
        carried: Carried {
            request: crosspond_trait::mock::numbered(request),
            blob,
            state: Carrying::Received,
        },
    };
    run(host, from_crosspond(), op).unwrap();
}

struct Run {
    seq: u64,
    pack: Option<(BlobId, u64)>,
    moves: Vec<String>,
    cut: Vec<String>,
}

fn a_run_booked(host: &MockHost) -> Run {
    let booking = sent(host);
    assert_eq!((booking.booked, booking.forge.len()), (1, 0));
    a_run(host)
}

fn a_run(host: &MockHost) -> Run {
    let run = a_run_cut(host);
    assert_eq!(run.cut, Vec::<String>::new());
    run
}

fn a_run_cut(host: &MockHost) -> Run {
    run(host, signed(STRANGER), take_op()).unwrap();
    let (seq, op) = sent(host).forge.remove(0);
    let forge_contract::Op::Receive {
        repo,
        pack,
        shallow,
        refs,
    } = op
    else {
        panic!("{op:?} is no run of a push");
    };
    assert_eq!(repo, LOCAL);
    let or_none = |oid: Option<String>| oid.unwrap_or_else(|| self::oid('0'));
    let moves = refs.into_iter().map(|moved| {
        let name = String::from_utf8(moved.name).unwrap();
        format!("{} {} {name}", or_none(moved.old), or_none(moved.new))
    });
    Run {
        seq,
        pack: pack.map(|from| (from.pack, from.from)),
        moves: moves.collect(),
        cut: shallow,
    }
}

fn received(host: &MockHost, seq: u64, moved: &[&str], next: Option<u64>) {
    let refs = moved.iter().map(|name| RefDecided {
        name: name.as_bytes().to_vec(),
        refused: None,
    });
    let received = Received {
        refs: refs.collect(),
        next,
    };
    applied(host, FORGE, seq, abi::encode(&received));
}

fn gives_up_stages(op: &forge_contract::Op) -> bool {
    matches!(op, forge_contract::Op::Unstage { repo } if repo == LOCAL)
}

fn ask_pack(host: &MockHost, repo: &str, ask: u64) -> Result<u64, Error> {
    ask_pack_as(host, &peer(), repo, ask)
}

fn ask_pack_as(host: &MockHost, asker: &Peer, repo: &str, ask: u64) -> Result<u64, Error> {
    host.attempt(|| {
        <ForgeSync as forge_sync_protocol::ForgeSync>::pack(
            &host.exec(delivered()),
            asker,
            repo.into(),
            vec![oid('a')],
            Vec::new(),
            ask,
        )
    })
}

fn let_go(host: &MockHost, repo: &str, ask: u64) {
    host.attempt(|| {
        <ForgeSync as forge_sync_protocol::ForgeSync>::let_go(
            &host.exec(delivered()),
            &peer(),
            repo.into(),
            ask,
        )
    })
    .unwrap();
}

fn part_op(n: u64, blob: BlobId) -> Op {
    Op::Part {
        n,
        part: code_of(blob),
    }
}

fn build(host: &MockHost, n: u64, blobs: &[BlobId]) {
    run(host, by_node(NODE), Op::Begin { n }).unwrap();
    for blob in blobs {
        run(host, by_node(NODE), part_op(n, *blob)).unwrap();
    }
    run(host, by_node(NODE), Op::Built { n }).unwrap();
}

fn withdrawn(sent: &Sent) -> Vec<BlobId> {
    sent.crosspond
        .iter()
        .filter_map(|(_, op)| match op {
            Crosses::Withdraw(Withdrawn::Offered { blobs, .. }) => Some(blobs.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

fn failed_for(host: &MockHost, why: &str) {
    let state = mirror(host).state;
    let told = matches!(&state, Syncing::Failed { why: said } if said.contains(why));
    assert!(told, "{state:?} says no {why:?}");
}

#[test]
fn a_mirror_takes_its_hash_and_head_from_the_other_repository_and_starts_its_first_sync() {
    let (host, world) = host();
    world.borrow_mut().local = None;
    let refused = run(&host, signed(STRANGER), mirror_op()).unwrap_err();
    assert!(refused.message.contains("which holds the name"));
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    let asked = sent(&host).crosspond;
    assert_eq!(
        said(&asked[0].1),
        forge_sync_protocol::Op::Repo { repo: REPO.into() }
    );
    answer(
        &host,
        1,
        Answer::Repo {
            hash: HashKind::Sha256,
            head: "refs/heads/dev".into(),
        },
    );
    let made = sent(&host).forge;
    let [(seq, forge_contract::Op::Create { repo, hash })] = made.as_slice() else {
        panic!("{made:?}");
    };
    assert_eq!((repo.as_str(), *hash), (LOCAL, HashKind::Sha256));
    let waiting = run(&host, signed(HOLDER), sync_op()).unwrap_err();
    assert!(waiting.message.contains("waits on forge"));
    applied(&host, FORGE, *seq, Vec::new());
    let sent = sent(&host);
    let (_, forge_contract::Op::Configure { repo, settings }) = &sent.forge[0] else {
        panic!("{:?}", sent.forge);
    };
    assert_eq!(repo, LOCAL);
    let follows = Settings {
        head: "refs/heads/dev".into(),
        allow_force: true,
        allow_delete: true,
    };
    assert_eq!(*settings, follows);
    let network = ducklink::ChainId::of("sealpond", &[9; 32]).unwrap();
    let original = ducklink::mint(&network.authority(), FORGE, &[REPO]);
    let (_, forge_contract::Op::LivesAt { repo, at }) = &sent.forge[1] else {
        panic!("{:?}", sent.forge);
    };
    assert_eq!((repo.as_str(), at), (LOCAL, &original));
    assert!(original.is_some());
    assert!(matches!(
        said(&sent.crosspond[0].1),
        forge_sync_protocol::Op::Refs { after: None, .. }
    ));
    let again = run(&host, signed(HOLDER), mirror_op()).unwrap_err();
    assert!(again.message.contains("exists already"));
}

fn repoint_op() -> Op {
    Op::Repoint {
        local: LOCAL.into(),
        link: LINK,
        repo: OTHER_REPO.into(),
    }
}

#[test]
fn no_sync_starts_while_the_role_is_shut_to_the_link_and_whoever_asks_hears_what_opens_it() {
    let (host, world) = host();
    let refused_for = |op: Op, why: &str| {
        for sender in [STRANGER, HOLDER] {
            let refused = run(&host, signed(sender), op.clone()).unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE);
            assert!(refused.message.contains(why), "{}", refused.message);
        }
        assert!(sent(&host).crosspond.is_empty());
    };
    let opens = "the role crosspond/forge-sync is shut here to";
    world.borrow_mut().shut = true;
    refused_for(mirror_op(), opens);
    world.borrow_mut().shut = false;
    packing(&host);
    world.borrow_mut().shut = true;
    refused_for(sync_op(), opens);
    refused_for(repoint_op(), opens);
    world.borrow_mut().closed = true;
    refused_for(sync_op(), "is closed for good");
    refused_for(repoint_op(), "is closed for good");
    let end = Op::End {
        local: LOCAL.into(),
    };
    run(&host, signed(HOLDER), end).unwrap();
}

#[test]
fn a_role_shut_during_a_sync_fails_it_before_it_waits_for_a_pack_that_cannot_come() {
    let (host, world) = host();
    reading(&host);
    answer(&host, 2, main_moved());
    sent(&host);
    world.borrow_mut().shut = true;
    run(&host, signed(STRANGER), compare_op()).unwrap();
    failed_for(&host, "the role crosspond/forge-sync is shut here");
    assert!(sent(&host).crosspond.is_empty());
    world.borrow_mut().shut = false;
    run(&host, signed(STRANGER), sync_op()).unwrap();
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 4 });
}

#[test]
fn a_mirror_never_takes_another_accounts_repository_nor_objects_of_another_hash() {
    let (host, world) = host();
    world.borrow_mut().local = Some(repo_owned_by(HOLDER, HashKind::Sha1));
    let refused = run(&host, signed(HOLDER), mirror_op()).unwrap_err();
    assert!(refused.message.contains("another account's repository"));
    world.borrow_mut().local = Some(repo_owned_by(OWN, HashKind::Sha1));
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    answer(&host, 1, is(HashKind::Sha256));
    failed_for(&host, "holds sha1 objects");
}

#[test]
fn a_repository_forge_refuses_to_make_fails_the_sync_and_the_next_one_tries_again() {
    let (host, world) = host();
    world.borrow_mut().local = None;
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    sent(&host);
    answer(&host, 1, is(HashKind::Sha1));
    let (seq, _) = sent(&host).forge.remove(0);
    replied(
        &host,
        FORGE,
        seq,
        Outcome::Rejected(not_found("no room for it")),
    );
    failed_for(&host, "no room for it");
    run(&host, signed(STRANGER), sync_op()).unwrap();
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 2 });
}

#[test]
fn a_network_is_asked_whatever_it_is_heard_to_speak_and_what_it_refuses_fails_the_sync() {
    let versions = forge_sync_protocol::Op::VERSIONS;
    for spoken in [&versions[..0], &versions[..1]] {
        let (host, world) = host();
        world.borrow_mut().spoken = spoken.to_vec();
        run(&host, signed(HOLDER), mirror_op()).unwrap();
        let asked = sent(&host).crosspond;
        let repo = forge_sync_protocol::Op::Repo { repo: REPO.into() };
        assert_eq!(said(&asked[0].1), repo);
        let why = "no program fills the crosspond/forge-sync role on this network";
        let refusal = abi::Refusal::new(code::UNSUPPORTED, why);
        answered(&host, 1, Err(refusal));
        failed_for(&host, why);
    }
}

#[test]
fn a_sync_walks_both_sides_a_page_at_a_time_and_lands_each_page_part_by_part_and_run_by_run() {
    let (host, _) = host();
    reading(&host);
    sent(&host);
    let busy = run(&host, signed(STRANGER), sync_op()).unwrap_err();
    assert!(busy.message.contains("which holds the name"));
    answer(
        &host,
        2,
        Answer::Refs {
            refs: vec![proven("refs/heads/feature", 'f'), proven(MAIN, 'e')],
            next: Some(MAIN.into()),
        },
    );
    assert_eq!(sent(&host).booked, 1);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let asked = sent(&host).crosspond;
    let forge_sync_protocol::Op::PackRefs {
        repo,
        refs,
        haves,
        ask,
    } = said(&asked[0].1)
    else {
        panic!("{asked:?}");
    };
    assert_eq!(repo, REPO);
    assert_eq!(refs, ["refs/heads/feature", MAIN]);
    assert_eq!(
        haves,
        vec![oid('b'), oid('c'), oid('d')],
        "a page tells what the mirror holds outside it too"
    );
    answer(&host, ask, Answer::Packing { n: 9 });
    told_parts(&host, ask, &[FIRST, SECOND]).unwrap();
    requested(&host, FIRST, 77);
    carried(&host, 77, FIRST);
    assert_eq!(
        host.borrow().lines.len(),
        1,
        "the part is held while it is taken"
    );
    let first = a_run_booked(&host);
    assert_eq!((first.pack, first.moves), (Some((FIRST, 0)), Vec::new()));
    received(&host, first.seq, &[], Some(3));
    let second = a_run_booked(&host);
    assert_eq!(second.pack, Some((FIRST, 3)), "from where forge ended");
    received(&host, second.seq, &[], None);
    requested(&host, SECOND, 78);
    carried(&host, 78, SECOND);
    let landing = sent(&host);
    assert_eq!(landing.booked, 1);
    assert_eq!(
        said(&landing.crosspond[0].1),
        forge_sync_protocol::Op::LetGo {
            repo: REPO.into(),
            ask
        }
    );
    let zero = oid('0');
    let made = format!("{zero} {} refs/heads/feature", oid('f'));
    let moved = format!("{} {} {MAIN}", oid('b'), oid('e'));
    let last = a_run(&host);
    assert_eq!(last.pack, Some((SECOND, 0)));
    assert_eq!(last.moves, [made, moved.clone()]);
    received(&host, last.seq, &["refs/heads/feature"], None);
    let refs_left = a_run_booked(&host);
    assert_eq!(
        (refs_left.pack, refs_left.moves),
        (None, vec![moved]),
        "the pack is in, one ref is left"
    );
    received(&host, refs_left.seq, &[MAIN], None);
    assert!(host.borrow().lines.is_empty(), "no part stays held");
    let next = sent(&host).crosspond;
    assert!(matches!(
        said(&next[0].1),
        forge_sync_protocol::Op::Refs { after: Some(after), .. } if after == MAIN
    ));
    answer(
        &host,
        4,
        Answer::Refs {
            refs: vec![proven("refs/tags/v1", 'd')],
            next: None,
        },
    );
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let push = a_run_booked(&host);
    let deleted = vec![format!("{} {zero} refs/heads/old", oid('c'))];
    assert_eq!((push.pack, push.moves), (None, deleted));
    received(&host, push.seq, &["refs/heads/old"], None);
    let synced = mirror(&host);
    assert_eq!(synced.state, Syncing::Idle);
    assert_eq!(synced.synced, Some(1));
}

#[test]
fn a_new_name_for_what_the_mirror_holds_already_is_pushed_with_no_pack() {
    let (host, _) = host();
    reading(&host);
    let refs = vec![
        proven("refs/heads/branched", 'd'),
        proven(MAIN, 'b'),
        proven("refs/heads/old", 'c'),
        proven("refs/tags/v1", 'd'),
    ];
    answer(&host, 2, Answer::Refs { refs, next: None });
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let landing = a_run_booked(&host);
    let named = format!("{} {} refs/heads/branched", oid('0'), oid('d'));
    assert_eq!((landing.pack, landing.moves), (None, vec![named]));
}

#[test]
fn a_name_the_mirror_holds_others_under_is_made_only_once_they_are_gone() {
    let (host, world) = host();
    world.borrow_mut().held = vec![
        (MAIN, 'b'),
        ("refs/heads/topic-1", 'c'),
        ("refs/heads/topic/deep", 'd'),
    ];
    reading(&host);
    let first = Answer::Refs {
        refs: vec![proven(MAIN, 'b'), proven("refs/heads/topic", 'c')],
        next: Some("refs/heads/topic".into()),
    };
    answer(&host, 2, first);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let last = Answer::Refs {
        refs: vec![proven("refs/heads/topic-1", 'c')],
        next: None,
    };
    answer(&host, 3, last);
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let push = a_run_booked(&host);
    let zero = oid('0');
    let gone = format!("{} {zero} refs/heads/topic/deep", oid('d'));
    let made = format!("{zero} {} refs/heads/topic", oid('c'));
    assert_eq!((push.pack, push.moves), (None, vec![gone, made]));
}

#[test]
fn a_page_after_a_name_that_waits_is_asked_shorter_so_that_one_pack_takes_every_want() {
    let (host, world) = host();
    world.borrow_mut().held = vec![(MAIN, 'b')];
    reading(&host);
    let first = Answer::Refs {
        refs: vec![proven(MAIN, 'b'), proven("refs/heads/topic", 'c')],
        next: Some("refs/heads/topic".into()),
    };
    answer(&host, 2, first);
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let forge_sync_protocol::Op::Refs { limit, .. } = said(&sent(&host).crosspond[0].1) else {
        panic!("the next page of refs is asked");
    };
    assert_eq!(limit, PAGE - 1);
    let refs = (1..=limit)
        .map(|at| Ref {
            name: format!("refs/heads/topics-{at:02}"),
            oid: format!("{at:040x}"),
        })
        .collect();
    answer(&host, 3, Answer::Refs { refs, next: None });
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let forge_sync_protocol::Op::PackRefs { refs, .. } = said(&sent(&host).crosspond[0].1) else {
        panic!("a pack is asked");
    };
    assert_eq!(refs.len(), PAGE as usize);
}

#[test]
fn a_network_that_reads_no_names_yet_is_asked_a_pack_by_the_objects_its_refs_stand_at() {
    let (host, world) = host();
    world.borrow_mut().spoken.truncate(2);
    reading(&host);
    answer(&host, 2, main_moved());
    sent(&host);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    let forge_sync_protocol::Op::Pack { wants, .. } = said(&sent(&host).crosspond[0].1) else {
        panic!("a pack is asked by ids");
    };
    assert_eq!(wants, [oid('e')]);
}

#[test]
fn a_ref_that_moved_since_its_page_was_read_is_set_to_what_the_pack_holds_and_one_gone_waits() {
    let (host, _) = host();
    reading(&host);
    let refs = vec![proven("refs/heads/gone", 'f'), proven(MAIN, 'e')];
    answer(&host, 2, Answer::Refs { refs, next: None });
    run(&host, signed(STRANGER), compare_op()).unwrap();
    sent(&host);
    let refs = vec![proven(MAIN, '9')];
    answer(&host, 3, Answer::PackingRefs { n: 9, refs });
    told_parts(&host, 3, &[FIRST]).unwrap();
    requested(&host, FIRST, 77);
    carried(&host, 77, FIRST);
    let landing = a_run_booked(&host);
    let to = format!("{} {} {MAIN}", oid('b'), oid('9'));
    assert!(landing.moves.contains(&to), "{:?}", landing.moves);
    let named_gone = landing.moves.iter().any(|moved| moved.contains("gone"));
    assert!(!named_gone, "{:?}", landing.moves);
}

#[test]
fn a_page_whose_every_ref_went_back_to_what_the_mirror_holds_lets_its_pack_go_and_is_over() {
    let (host, world) = host();
    world.borrow_mut().held = vec![(MAIN, 'b')];
    packing(&host);
    let refs = vec![proven(MAIN, 'b')];
    answer(&host, 3, Answer::PackingRefs { n: 9, refs });
    let let_go = forge_sync_protocol::Op::LetGo {
        repo: REPO.into(),
        ask: 3,
    };
    assert_eq!(said(&sent(&host).crosspond[0].1), let_go);
    assert_eq!(mirror(&host).state, Syncing::Idle);
}

#[test]
fn a_part_forge_refuses_fails_the_sync_and_lets_the_pack_go() {
    let (host, _) = host();
    packing(&host);
    told_parts(&host, 3, &[FIRST, SECOND]).unwrap();
    requested(&host, FIRST, 77);
    carried(&host, 77, FIRST);
    let part = a_run_booked(&host);
    replied(
        &host,
        FORGE,
        part.seq,
        Outcome::Rejected(not_found("names an object it lacks")),
    );
    failed_for(&host, "part of a pack: names an object it lacks");
    let let_go = sent(&host).crosspond;
    assert_eq!(
        said(&let_go[0].1),
        forge_sync_protocol::Op::LetGo {
            repo: REPO.into(),
            ask: 3
        }
    );
}

#[test]
fn a_sync_that_ends_after_staging_a_part_gives_its_stages_up_a_page_at_a_time() {
    let (host, _) = host();
    packing(&host);
    told_parts(&host, 3, &[FIRST, SECOND]).unwrap();
    requested(&host, FIRST, 77);
    carried(&host, 77, FIRST);
    let part = a_run_booked(&host);
    received(&host, part.seq, &[], None);
    requested(&host, SECOND, 78);
    told_unpackable(&host, 3);
    let (seq, op) = sent(&host).forge.remove(0);
    assert!(gives_up_stages(&op), "{op:?}");
    applied(&host, FORGE, seq, abi::encode(&true));
    let ended = sent(&host);
    assert!(
        ended.forge.is_empty(),
        "each page goes in a block of its own"
    );
    assert_eq!(ended.booked, 1);
    run(&host, signed(STRANGER), unstage_op()).unwrap();
    let (seq, op) = sent(&host).forge.remove(0);
    assert!(gives_up_stages(&op), "more were left: {op:?}");
    applied(&host, FORGE, seq, abi::encode(&false));
    run(&host, signed(STRANGER), unstage_op()).unwrap();
    let none_left = sent(&host);
    assert_eq!((none_left.forge.len(), none_left.booked), (0, 0));
}

#[test]
fn a_ref_forge_refuses_fails_the_sync_with_its_reason() {
    let (host, _) = host();
    landing(&host);
    let last = a_run_booked(&host);
    let received = Received {
        refs: vec![RefDecided {
            name: MAIN.into(),
            refused: Some("only its merge line moves it".into()),
        }],
        next: None,
    };
    applied(&host, FORGE, last.seq, abi::encode(&received));
    failed_for(
        &host,
        "forge refused refs/heads/main: only its merge line moves it",
    );
}

#[test]
fn a_sync_stops_between_two_runs_and_its_stages_go_however_the_next_one_ends() {
    let (host, _) = host();
    landing(&host);
    let part = a_run_booked(&host);
    let answering = run(&host, signed(HOLDER), sync_op()).unwrap_err();
    assert!(answering.message.contains("waits on forge"));
    let twice = run(&host, signed(STRANGER), take_op()).unwrap_err();
    assert!(twice.message.contains("waits on forge"));
    received(&host, part.seq, &[], Some(3));
    sent(&host);
    run(&host, signed(HOLDER), sync_op()).unwrap();
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 4 });
    assert!(host.borrow().lines.is_empty(), "no part stays held");
    let late = run(&host, signed(STRANGER), take_op()).unwrap_err();
    assert!(late.message.contains("nothing for forge to take"));
    let (seq, op) = sent(&host).forge.remove(0);
    assert!(gives_up_stages(&op), "{op:?}");
    applied(&host, FORGE, seq, abi::encode(&true));
    sent(&host);

    answer(&host, 4, is(HashKind::Sha1));
    answer(&host, 5, main_moved());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    sent(&host);
    told_parts(&host, 6, &[FIRST]).unwrap();
    requested(&host, FIRST, 78);
    carried(&host, 78, FIRST);
    let last = a_run_booked(&host);
    run(&host, signed(STRANGER), unstage_op()).unwrap();
    let storing = sent(&host);
    assert_eq!((storing.forge.len(), storing.booked), (0, 0));
    let moved = [MAIN, "refs/heads/old", "refs/tags/v1"];
    received(&host, last.seq, &moved, None);
    assert_eq!(mirror(&host).state, Syncing::Idle);
    let done = sent(&host);
    assert_eq!(done.booked, 1, "what the first one left goes on");
    assert_eq!(done.ended.len(), 1);
    assert_eq!(done.ended[0].went, awaits_role::WorkWent::Done);
    run(&host, signed(STRANGER), unstage_op()).unwrap();
    assert!(gives_up_stages(&sent(&host).forge[0].1));
}

#[test]
fn a_stuck_sync_restarts_cancelling_its_fetch_and_letting_its_pack_go_and_late_words_are_ignored() {
    let (host, _) = host();
    packing(&host);
    told_parts(&host, 3, &[FIRST]).unwrap();
    requested(&host, FIRST, 77);
    let refused = run(&host, signed(STRANGER), sync_op()).unwrap_err();
    assert!(refused.message.contains("which holds the name"));
    assert!(refused.message.contains("ends by itself"));
    run(&host, signed(HOLDER), sync_op()).unwrap();
    let restarted = sent(&host).crosspond;
    assert!(lets_go(&restarted[0].1, 77));
    assert_eq!(
        said(&restarted[1].1),
        forge_sync_protocol::Op::LetGo {
            repo: REPO.into(),
            ask: 3
        }
    );
    let asking = Syncing::Asking { ask: 4 };
    assert_eq!(mirror(&host).state, asking);
    carried(&host, 77, FIRST);
    answer(&host, 2, main_moved());
    assert_eq!(mirror(&host).state, asking);
    let stale = told_parts(&host, 3, &[FIRST]).unwrap_err();
    assert!(stale.message.contains("asked no pack 3"));

    answer(&host, 4, is(HashKind::Sha1));
    answer(&host, 5, main_moved());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    sent(&host);
    told_parts(&host, 6, &[FIRST]).unwrap();
    let (seq, _) = sent(&host).crosspond.remove(0);
    run(&host, signed(HOLDER), sync_op()).unwrap();
    let is_cancelled = |sent: &Sent| sent.crosspond.iter().any(|(_, op)| lets_go(op, 78));
    assert!(
        !is_cancelled(&sent(&host)),
        "a request not yet numbered is not cancelled"
    );
    applied(&host, CROSSPOND, seq, abi::encode(&78u64));
    assert!(is_cancelled(&sent(&host)));
}

#[test]
fn a_pack_the_other_network_drops_ends_the_sync_even_while_it_is_fetched() {
    let (host, _) = host();
    packing(&host);
    told_parts(&host, 3, &[FIRST]).unwrap();
    requested(&host, FIRST, 77);
    told_unpackable(&host, 3);
    failed_for(&host, "cannot pack it: gone");
    let ended = sent(&host).crosspond;
    let only_the_fetch = ended.len() == 1 && lets_go(&ended[0].1, 77);
    assert!(
        only_the_fetch,
        "{ended:?}: a pack dropped there is not let go again"
    );
}

#[test]
fn a_pack_told_in_no_parts_or_under_a_number_never_asked_lands_nothing() {
    let (host, _) = host();
    let refused = told_parts(&host, 42, &[FIRST]).unwrap_err();
    assert!(refused.message.contains("asked no pack 42"));
    packing(&host);
    told_parts(&host, 3, &[]).unwrap();
    failed_for(&host, "no parts");
}

#[test]
fn a_mirror_pointed_elsewhere_stops_its_sync_and_asks_the_new_repository() {
    let (host, _) = host();
    packing(&host);
    let to = || Op::Repoint {
        local: LOCAL.into(),
        link: OTHER_LINK,
        repo: OTHER_REPO.into(),
    };
    let refused = run(&host, signed(STRANGER), to()).unwrap_err();
    assert!(refused.message.contains("which holds the name"));
    run(&host, signed(HOLDER), to()).unwrap();
    let told = sent(&host).crosspond;
    assert_eq!(
        said(&told[0].1),
        forge_sync_protocol::Op::LetGo {
            repo: REPO.into(),
            ask: 3
        }
    );
    assert_eq!(
        said(&told[1].1),
        forge_sync_protocol::Op::Repo {
            repo: OTHER_REPO.into()
        }
    );
    let row = mirror(&host);
    assert_eq!((row.link, row.repo.as_str()), (OTHER_LINK, OTHER_REPO));
    assert_eq!(row.state, Syncing::Asking { ask: 4 });
}

#[test]
fn an_ended_mirror_leaves_an_archived_repository_a_later_one_of_its_name_takes_up_again() {
    let (host, world) = host();
    packing(&host);
    let end = || Op::End {
        local: LOCAL.into(),
    };
    let refused = run(&host, signed(STRANGER), end()).unwrap_err();
    assert!(refused.message.contains("which holds the name"));
    run(&host, signed(HOLDER), end()).unwrap();
    let ended = sent(&host);
    assert!(matches!(
        said(&ended.crosspond[0].1),
        forge_sync_protocol::Op::LetGo { ask: 3, .. }
    ));
    let archives = |sent: &Sent, to: bool| match &sent.forge[0].1 {
        forge_contract::Op::Archive { repo, archived } => repo == LOCAL && *archived == to,
        _ => false,
    };
    assert!(archives(&ended, true));
    let gone = run(&host, signed(STRANGER), sync_op()).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    answer(&host, 3, Answer::Packing { n: 1 });
    world.borrow_mut().archived = true;
    run(&host, signed(HOLDER), mirror_op()).unwrap();
    sent(&host);
    answer(&host, 4, is(HashKind::Sha1));
    assert!(archives(&sent(&host), false));
}

#[test]
fn a_closed_link_fails_the_mirror_that_waits_on_its_pack_and_lets_go_the_packs_it_asked() {
    let (host, world) = host();
    reading(&host);
    answer(&host, 2, main_moved());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    assert_eq!(sent(&host).subscribed, [closes()]);
    answer(&host, 3, Answer::Packing { n: 9 });
    let n = ask_pack(&host, REPO, 5).unwrap();
    assert_eq!(sent(&host).subscribed, [closes()]);
    build(&host, n, &[FIRST]);
    let closed = || Op::Closed { link: LINK };
    let early = run(&host, from_crosspond(), closed()).unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);
    world.borrow_mut().closed = true;
    run(&host, from_crosspond(), closed()).unwrap();
    failed_for(&host, "link 3 closed before the other network's pack came");
    assert_eq!(pack_row(&host, n), None);
    assert!(host.borrow().lines.is_empty(), "no part stays held");
    run(&host, signed(STRANGER), closed()).unwrap();
}

#[test]
fn a_mirror_over_a_closed_link_still_ends_and_says_nothing_there() {
    let (host, world) = host();
    packing(&host);
    world.borrow_mut().closed = true;
    let end = Op::End {
        local: LOCAL.into(),
    };
    run(&host, signed(HOLDER), end).unwrap();
    assert!(sent(&host).crosspond.is_empty());
}

#[test]
fn a_mirror_is_moved_or_ended_whatever_the_network_it_leaves_still_speaks() {
    let versions = forge_sync_protocol::Op::VERSIONS;
    for spoken in [&versions[..0], &versions[..1]] {
        for is_fetching in [false, true] {
            let (host, world) = host();
            packing(&host);
            if is_fetching {
                told_parts(&host, 3, &[FIRST]).unwrap();
                requested(&host, FIRST, 77);
            }
            world.borrow_mut().spoken = spoken.to_vec();
            let end = Op::End {
                local: LOCAL.into(),
            };
            run(&host, signed(HOLDER), end).unwrap();
            let left = sent(&host).crosspond;
            let [cancels @ .., (_, last)] = left.as_slice() else {
                panic!("the pack is let go");
            };
            let let_go = forge_sync_protocol::Op::LetGo {
                repo: REPO.into(),
                ask: 3,
            };
            assert_eq!(said(last), let_go);
            let cancelled = cancels.iter().all(|(_, op)| lets_go(op, 77));
            assert!(cancelled, "{left:?}");
            assert_eq!(cancels.len(), usize::from(is_fetching));
        }
    }
}

#[test]
fn a_link_closed_during_the_last_parts_fetch_fails_the_sync_that_needs_it_again() {
    let (host, world) = host();
    reading(&host);
    let page = Answer::Refs {
        refs: vec![proven(MAIN, 'e')],
        next: Some(MAIN.into()),
    };
    answer(&host, 2, page);
    run(&host, signed(STRANGER), compare_op()).unwrap();
    sent(&host);
    told_parts(&host, 3, &[FIRST]).unwrap();
    requested(&host, FIRST, 77);
    world.borrow_mut().closed = true;
    carried(&host, 77, FIRST);
    assert!(sent(&host).crosspond.is_empty());
    let last = a_run(&host);
    received(&host, last.seq, &[MAIN], None);
    failed_for(&host, "is closed");
    assert!(sent(&host).crosspond.is_empty());
}

#[test]
fn a_cancel_crosspond_refuses_holds_back_no_restart() {
    let (host, _) = host();
    packing(&host);
    told_parts(&host, 3, &[FIRST]).unwrap();
    requested(&host, FIRST, 77);
    run(&host, signed(HOLDER), sync_op()).unwrap();
    let emitted = host.take_emitted();
    let cancels = |payload: &[u8]| mock::told(payload).is_some_and(|op: Crosses| lets_go(&op, 77));
    let at = emitted
        .iter()
        .position(|emitted| cancels(&emitted.message.payload))
        .unwrap();
    assert!(emitted[at].message.reply, "a refusal comes back");
    let refused = Outcome::Rejected(not_found("request 77 ended already"));
    replied(&host, CROSSPOND, at as u64, refused);
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 4 });
}

#[test]
fn a_page_past_its_bound_or_out_of_name_order_fails_the_sync_and_a_pack_past_a_page_is_refused() {
    let (host, _) = host();
    reading(&host);
    let many = (0..=PAGE)
        .map(|at| proven(&format!("refs/heads/b{at:03}"), 'e'))
        .collect();
    let refs = |refs| Answer::Refs { refs, next: None };
    answer(&host, 2, refs(many));
    failed_for(&host, "past a page");
    run(&host, signed(STRANGER), sync_op()).unwrap();
    answer(&host, 3, is(HashKind::Sha1));
    let unordered = vec![proven(MAIN, 'e'), proven("refs/heads/feature", 'f')];
    answer(&host, 4, refs(unordered));
    failed_for(&host, "in name order");
    let past = (0..=PAGE).map(|at| format!("{at:040x}")).collect();
    let refused = host.attempt(|| {
        <ForgeSync as forge_sync_protocol::ForgeSync>::pack(
            &host.exec(delivered()),
            &peer(),
            REPO.into(),
            past,
            Vec::new(),
            9,
        )
    });
    assert!(refused.unwrap_err().message.contains("at most"));
    let unheld = ask_pack(&host, "nowhere", 9).unwrap_err();
    assert!(unheld.message.contains("no repository"));
}

#[test]
fn a_pack_is_held_part_by_part_by_the_node_that_began_it_and_told_once_built() {
    let (host, world) = host();
    let n = ask_pack(&host, REPO, 5).unwrap();
    let stranger = run(&host, signed(STRANGER), Op::Begin { n }).unwrap_err();
    assert!(stranger.message.contains("placed on"));
    run(&host, by_node(NODE), Op::Begin { n }).unwrap();
    let taken = run(&host, by_node(OTHER_NODE), Op::Begin { n }).unwrap_err();
    assert_eq!(taken.code, code::WRONG_STATE);
    let elsewhere = run(&host, by_node(OTHER_NODE), part_op(n, FIRST)).unwrap_err();
    assert!(elsewhere.message.contains("not begun by this node"));
    let empty = run(&host, by_node(NODE), Op::Built { n }).unwrap_err();
    assert!(empty.message.contains("no part yet"));
    run(&host, by_node(NODE), part_op(n, FIRST)).unwrap();
    assert_eq!(host.borrow().lines.len(), 1);
    world.borrow_mut().placed = vec![OTHER_NODE];
    run(&host, by_node(OTHER_NODE), Op::Begin { n }).unwrap();
    assert!(
        host.borrow().lines.is_empty(),
        "a node that leaves leaves no part held"
    );
    for blob in [FIRST, SECOND] {
        run(&host, by_node(OTHER_NODE), part_op(n, blob)).unwrap();
    }
    assert_eq!(host.borrow().lines.len(), 2);
    assert!(sent(&host).crosspond.is_empty());
    run(&host, by_node(OTHER_NODE), Op::Built { n }).unwrap();
    let told = sent(&host).crosspond;
    let Crosses::Offer { link, role, blobs } = &told[0].1 else {
        panic!("{told:?}");
    };
    assert_eq!(*link, LINK);
    assert_eq!(role, forge_sync_protocol::Op::ROLE);
    assert_eq!(*blobs, vec![(FIRST, LEN), (SECOND, LEN)]);
    assert_eq!(
        said(&told[1].1),
        forge_sync_protocol::Op::Parts {
            ask: 5,
            parts: vec![code_of(FIRST), code_of(SECOND)]
        }
    );
}

#[test]
fn a_built_pack_is_let_go_once_its_asker_says_so_and_only_under_its_ask() {
    let (host, _) = host();
    let n = ask_pack(&host, REPO, 5).unwrap();
    build(&host, n, &[FIRST, SECOND]);
    sent(&host);
    let_go(&host, REPO, 4);
    assert!(pack_row(&host, n).is_some());
    let_go(&host, REPO, 5);
    assert_eq!(withdrawn(&sent(&host)), vec![FIRST, SECOND]);
    assert_eq!(pack_row(&host, n), None);
    assert!(host.borrow().lines.is_empty());
    let_go(&host, REPO, 5);
}

#[test]
fn a_newer_ask_takes_the_live_packs_place_and_the_older_asker_is_told() {
    let (host, _) = host();
    let first = ask_pack(&host, REPO, 5).unwrap();
    run(&host, by_node(NODE), Op::Begin { n: first }).unwrap();
    let second = ask_pack(&host, REPO, 6).unwrap();
    let told = sent(&host).crosspond;
    assert!(matches!(
        said(&told[0].1),
        forge_sync_protocol::Op::Unpackable { ask: 5, why } if why.contains("took its place")
    ));
    let gone = run(&host, by_node(NODE), part_op(first, FIRST)).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    run(&host, by_node(NODE), Op::Begin { n: second }).unwrap();
    let why = "the node building it restarted".to_owned();
    let unpackable = Op::Unpackable {
        n: second,
        why: why.clone(),
    };
    run(&host, by_node(NODE), unpackable).unwrap();
    let told = sent(&host).crosspond;
    assert_eq!(
        said(&told[0].1),
        forge_sync_protocol::Op::Unpackable { ask: 6, why }
    );
    assert_eq!(pack_row(&host, second), None);
}

#[test]
fn a_blob_two_live_packs_share_is_withdrawn_only_with_the_last_of_them() {
    let (host, _) = host();
    let first = ask_pack(&host, REPO, 5).unwrap();
    let second = ask_pack(&host, OTHER_REPO, 6).unwrap();
    build(&host, first, &[FIRST]);
    build(&host, second, &[FIRST, SECOND]);
    sent(&host);
    let_go(&host, REPO, 5);
    assert!(withdrawn(&sent(&host)).is_empty());
    let_go(&host, OTHER_REPO, 6);
    assert_eq!(withdrawn(&sent(&host)), vec![FIRST, SECOND]);
}

#[test]
fn an_asker_heard_only_in_the_first_version_is_told_one_whole_pack_whatever_it_wrote_in() {
    let (host, world) = host();
    world.borrow_mut().spoken.truncate(1);
    let n = ask_pack(&host, REPO, 5).unwrap();
    assert!(pack_row(&host, n).unwrap().whole);
    run(&host, by_node(NODE), Op::Begin { n }).unwrap();
    run(&host, by_node(NODE), part_op(n, FIRST)).unwrap();
    let split = run(&host, by_node(NODE), part_op(n, SECOND)).unwrap_err();
    assert!(split.message.contains("as one blob"));
    run(&host, by_node(NODE), Op::Built { n }).unwrap();
    let told = sent(&host).crosspond;
    assert_eq!(
        said(&told[1].1),
        forge_sync_protocol::Op::Packed {
            ask: 5,
            pack: code_of(FIRST)
        }
    );
}

#[test]
fn a_pack_no_node_can_build_is_refused_and_one_built_for_a_closed_link_is_dropped() {
    let (host, world) = host();
    let placed = std::mem::take(&mut world.borrow_mut().placed);
    let refused = ask_pack(&host, REPO, 5).unwrap_err();
    assert!(refused.message.contains("under Repository mirrors"));
    world.borrow_mut().placed = placed;
    let n = ask_pack(&host, REPO, 5).unwrap();
    world.borrow_mut().closed = true;
    build(&host, n, &[FIRST]);
    assert!(sent(&host).crosspond.is_empty());
    assert_eq!(pack_row(&host, n), None);
    assert!(host.borrow().lines.is_empty());
}

#[test]
fn an_asker_heard_in_no_version_is_told_its_pack_as_the_version_it_wrote_in_has_it() {
    let (host, world) = host();
    world.borrow_mut().spoken.clear();
    let versions = forge_sync_protocol::Op::VERSIONS;
    for (version, whole) in [(versions[0], true), (versions[1], false)] {
        let asker = Peer { version, ..peer() };
        let n = ask_pack_as(&host, &asker, REPO, 5).unwrap();
        assert_eq!(pack_row(&host, n).unwrap().whole, whole);
        build(&host, n, &[FIRST]);
        let told = sent(&host).crosspond;
        let pack = said(&told.last().unwrap().1);
        let as_one = matches!(pack, forge_sync_protocol::Op::Packed { ask: 5, .. });
        assert_eq!(as_one, whole, "{pack:?}");
    }
}

#[test]
fn only_the_other_networks_forge_sync_asks_for_a_pack_and_says_what_became_of_one() {
    use forge_sync_protocol::Op as Wire;
    let (host, _) = host();
    packing(&host);
    let syncing = mirror(&host);
    let theirs = ask_pack(&host, REPO, 5).unwrap();
    let theirs = (theirs, pack_row(&host, theirs));
    sent(&host);
    let pack = |ask| Wire::Pack {
        repo: REPO.into(),
        wants: vec![oid('a')],
        haves: Vec::new(),
        ask,
    };
    let said = [
        Wire::Repo { repo: REPO.into() },
        Wire::Refs {
            repo: REPO.into(),
            after: None,
            limit: 1,
        },
        pack(6),
        Wire::Packed {
            ask: 3,
            pack: code_of(FIRST),
        },
        Wire::Parts {
            ask: 3,
            parts: vec![code_of(FIRST)],
        },
        Wire::Unpackable {
            ask: 3,
            why: "gone".into(),
        },
        Wire::LetGo {
            repo: REPO.into(),
            ask: 5,
        },
    ];
    for op in &said {
        let refused = comes_over_the_link(&host, BY_AN_ACCOUNT, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
    }
    assert_eq!(mirror(&host).state, syncing.state);
    assert_eq!(pack_row(&host, theirs.0), theirs.1);
    let parts = &said[4];
    comes_over_the_link(&host, BY_ITS_ROLE, parts).unwrap();
    assert_ne!(mirror(&host).state, syncing.state);
}

#[test]
fn a_repository_is_told_by_its_hash_and_head() {
    let (host, _) = host();
    let told = host
        .attempt(|| {
            <ForgeSync as forge_sync_protocol::ForgeSync>::repo(
                &host.exec(delivered()),
                &peer(),
                REPO.into(),
            )
        })
        .unwrap()
        .expect("a shared repository is told as it is asked for");
    assert_eq!((told.hash, told.head.as_str()), (HashKind::Sha1, MAIN));
}

#[test]
fn refs_answer_forges_refs_a_page_at_a_time_after_a_ref_name() {
    let (host, _) = host();
    let page = |after: Option<&str>, limit| {
        host.attempt(|| {
            <ForgeSync as forge_sync_protocol::ForgeSync>::refs(
                &host.exec(delivered()),
                &peer(),
                LOCAL.into(),
                after.map(str::to_owned),
                limit,
            )
        })
        .unwrap()
    };
    let first = page(None, 2);
    assert_eq!(
        first.refs,
        vec![
            proven("refs/heads/main", 'b'),
            proven("refs/heads/old", 'c')
        ]
    );
    assert_eq!(first.next.as_deref(), Some("refs/heads/old"));
    let rest = page(first.next.as_deref(), 2);
    assert_eq!(rest.refs, vec![proven("refs/tags/v1", 'd')]);
    assert_eq!(rest.next, None);
}
