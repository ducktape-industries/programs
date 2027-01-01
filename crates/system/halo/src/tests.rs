//! The program on a `MockChain`, with a real valset bound to the validators role: what the
//! validators' vote opens, sets and closes, and what the table refuses.

use std::cell::{Cell, RefCell};

use ::program::{Error, MockChain, Origin, code};
use valset::{Member, Motion, Valset, Voted};

use crate::{
    Capability, Class, Coordinator, Coordinators, Founded, Genesis, Grants, Halo, Lane, LaneId,
    MAX_NAME, Node, Op, PROGRAM, Placement, PlacementId, Query, Reply,
};

const VALIDATORS: [u8; 2] = [1, 2];

fn key(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn founding(name: &str, cap: Class, pinned: bool) -> Founded {
    Founded {
        name: name.into(),
        cap,
        pinned,
    }
}

fn seat_validators(chain: &mut MockChain) {
    chain.seat_awaiting::<Valset>(valset::PROGRAM);
    let validators = VALIDATORS
        .iter()
        .map(|n| Member {
            key: key(*n),
            address: None,
            halo: format!("node-{n}.example.org:9100"),
        })
        .collect();
    let seated = valset::Genesis {
        validators,
        member_cap: 8,
        queries: validators_role::QueryPolicy::Signed,
    };
    chain.init(valset::PROGRAM, &seated).unwrap();
}

fn chain() -> MockChain {
    founded_on(MockChain::default())
}

fn founded_on(mut chain: MockChain) -> MockChain {
    surplus::reset();
    identity_role::mock::answer_identity(&chain);
    seat_validators(&mut chain);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<Halo>(PROGRAM);
    chain.seat::<Roster>(abi::role::PROGRAMS);
    chain.seat::<Scheduler>(abi::role::SCHEDULER);
    let lanes = Genesis {
        lanes: vec![
            founding("blobs", Class::Critical, true),
            founding("live", Class::Client, false),
        ],
        grants: vec![(
            "compute".into(),
            Grants {
                grants: founded_grants(),
                targets: Vec::new(),
            },
        )],
        optional: vec![("workspace".into(), vec![Capability::Screen])],
        for_owners: Vec::new(),
    };
    chain.init(PROGRAM, &lanes).unwrap();
    chain
}

fn founded_code() -> abi::BlobId {
    abi::BlobId::Sha256([9; 32])
}

fn founded_grants() -> Vec<Capability> {
    vec![Capability::Process, Capability::Workdir]
}

const UNROSTERED: &str = "unrostered";

thread_local! {
    static RENAMED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    static ROSTER_ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    static COMPUTE_CODE: Cell<[u8; 32]> = const { Cell::new([9; 32]) };
}

fn roster_entry(program: &str) -> Option<programs_role::Entry> {
    let program = RENAMED.with_borrow(|renamed| {
        let moved = renamed.iter().find(|(from, _)| from == program);
        moved.map_or_else(|| program.to_owned(), |(_, to)| to.clone())
    });
    let digest = match program.as_str() {
        "compute" => COMPUTE_CODE.get(),
        UNROSTERED => return None,
        _ => [5; 32],
    };
    Some(programs_role::Entry {
        program,
        code: abi::BlobId::Sha256(digest),
        params: Vec::new(),
    })
}

struct Roster;

impl ::program::Program for Roster {
    const NAME: &'static str = abi::role::PROGRAMS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Roster: followed_trait));
    type Op = ();
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn query(
        ctx: &::program::QueryCtx,
        query: programs_role::Query,
    ) -> Result<programs_role::Reply, Error> {
        match query {
            programs_role::Query::Scheduled { .. } => surplus::scheduled(ctx.env().height),
            programs_role::Query::Changes {
                of: programs_role::Which::Waiting,
                ..
            } => surplus::waiting(),
            programs_role::Query::Changes {
                of: programs_role::Which::Landed,
                page,
            } => surplus::history(page),
            programs_role::Query::Names { names, .. } => Ok(programs_role::mock::held(names, None)),
            programs_role::Query::Carries {
                programs, sections, ..
            } => surplus::carries(ctx, programs, sections),
            programs_role::Query::Program(program) => {
                let entry = roster_entry(&program);
                if let Some(entry) = &entry {
                    ROSTER_ASKED.with_borrow_mut(|asked| asked.push(entry.program.clone()));
                }
                let height = ctx.env().height;
                Ok(programs_role::Reply::Program { height, entry })
            }
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the roster answers no {other:?}"),
            )),
        }
    }
}

thread_local! {
    static BOOKED: RefCell<Vec<scheduler_role::Op>> = const { RefCell::new(Vec::new()) };
}

struct Scheduler;

impl ::program::Program for Scheduler {
    const NAME: &'static str = abi::role::SCHEDULER;
    type Op = scheduler_role::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &::program::ExecCtx, op: scheduler_role::Op) -> Result<(), Error> {
        BOOKED.with_borrow_mut(|booked| booked.push(op));
        Ok(())
    }

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn lane(name: &str, id: LaneId, cap: Class, since: u64) -> Lane {
    Lane {
        name: name.into(),
        id,
        cap,
        enabled: true,
        pinned: false,
        since,
    }
}

fn founded() -> Vec<Lane> {
    let blobs = Lane {
        pinned: true,
        ..lane("blobs", 0, Class::Critical, 0)
    };
    vec![blobs, lane("live", 1, Class::Client, 0)]
}

fn lanes(chain: &MockChain) -> Vec<Lane> {
    match chain.query(PROGRAM, &Query::Lanes).unwrap() {
        Reply::Lanes(lanes) => lanes,
        other => panic!("{other:?}"),
    }
}

fn vote(chain: &MockChain, voter: u8, op: &Op) -> Result<Voted, Error> {
    vote_raw(chain, voter, abi::encode(op))
}

fn vote_raw(chain: &MockChain, voter: u8, op: Vec<u8>) -> Result<Voted, Error> {
    let motion = Motion::Role {
        role: abi::role::HALO.into(),
        op,
    };
    let output = chain.submit(
        Origin::Signed(key(voter)),
        valset::PROGRAM,
        &valset::Op::Vote(motion),
    )?;
    Ok(abi::decode(&output).unwrap())
}

fn pass(chain: &MockChain, op: &Op) {
    assert!(matches!(vote(chain, 1, op), Ok(Voted::Counted { .. })));
    assert_eq!(vote(chain, 2, op), Ok(Voted::Enacted));
}

fn enacted(chain: &MockChain, op: &Op) -> Result<(), Error> {
    let by_validators = Origin::Program(valset::PROGRAM.into());
    chain.submit(by_validators, PROGRAM, op).map(drop)
}

fn open(name: &str, cap: Class) -> Op {
    Op::Open {
        name: name.into(),
        cap,
    }
}

#[test]
fn founding_lists_its_lanes_in_order_from_id_0() {
    let chain = chain();
    assert_eq!(lanes(&chain), founded());
    let optional = Query::Optional {
        program: "workspace".into(),
    };
    assert_eq!(
        chain.query::<_, Reply>(PROGRAM, &optional).unwrap(),
        Reply::Optional(vec![Capability::Screen])
    );
    let asked = Query::Lane {
        name: "live".into(),
    };
    let Reply::Lane(live) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Lane answers Lane");
    };
    assert_eq!(live, Some(founded()[1].clone()));
}

#[test]
fn founding_refuses_a_repeated_name() {
    let mut chain = MockChain::default();
    chain.seat::<Halo>(PROGRAM);
    let repeated = Genesis {
        lanes: vec![
            founding("blobs", Class::Critical, true),
            founding("blobs", Class::Client, false),
        ],
        grants: Vec::new(),
        optional: Vec::new(),
        for_owners: Vec::new(),
    };
    let refused = chain.init(PROGRAM, &repeated).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
}

#[test]
fn the_validators_vote_opens_a_lane_at_the_next_id() {
    let chain = chain();
    chain.at(7, 0);
    pass(&chain, &open("chat", Class::Member));
    let opened = lane("chat", 2, Class::Member, 7);
    assert_eq!(lanes(&chain), [founded(), vec![opened]].concat());
}

#[test]
fn a_signed_frame_changes_no_lane() {
    let chain = chain();
    chain.hold(key(1), STRANGER);
    let refused = chain
        .submit(
            Origin::Signed(key(1)),
            PROGRAM,
            &open("chat", Class::Member),
        )
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(lanes(&chain), founded());
}

#[test]
fn a_listed_name_is_not_opened_twice_and_an_unlisted_one_is_not_changed() {
    let chain = chain();
    let twice = enacted(&chain, &open("live", Class::Member)).unwrap_err();
    assert_eq!(twice.code, code::ALREADY_EXISTS);
    let set = Op::Set {
        name: "chat".into(),
        cap: Class::Member,
        enabled: false,
    };
    let close = Op::Close {
        name: "chat".into(),
    };
    for unlisted in [set, close] {
        let refused = enacted(&chain, &unlisted).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND, "{unlisted:?}");
    }
    assert_eq!(lanes(&chain), founded());
}

#[test]
fn a_lane_is_named_by_1_to_max_name_printable_ascii_bytes() {
    let chain = chain();
    for unnamed in [
        String::new(),
        "a".repeat(MAX_NAME + 1),
        "two words".into(),
        "line\nbreak".into(),
        "é".into(),
    ] {
        let refused = enacted(&chain, &open(&unnamed, Class::Client)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{unnamed:?}");
    }
    enacted(&chain, &open(&"a".repeat(MAX_NAME), Class::Client)).unwrap();
}

#[test]
fn set_keeps_the_id_and_a_paused_lane_resumes_under_it() {
    let chain = chain();
    let pause = Op::Set {
        name: "live".into(),
        cap: Class::Member,
        enabled: false,
    };
    enacted(&chain, &pause).unwrap();
    let paused = Lane {
        cap: Class::Member,
        enabled: false,
        ..founded()[1].clone()
    };
    assert_eq!(lanes(&chain)[1], paused);
    let resume = Op::Set {
        name: "live".into(),
        cap: Class::Client,
        enabled: true,
    };
    enacted(&chain, &resume).unwrap();
    assert_eq!(lanes(&chain), founded());
}

#[test]
fn a_closed_name_reopens_at_a_fresh_id() {
    let chain = chain();
    let close = Op::Close {
        name: "live".into(),
    };
    enacted(&chain, &close).unwrap();
    assert_eq!(lanes(&chain), founded()[..1]);
    chain.at(4, 0);
    enacted(&chain, &open("live", Class::Client)).unwrap();
    let reopened = lane("live", 2, Class::Client, 4);
    assert_eq!(lanes(&chain), [&founded()[..1], &[reopened]].concat());
}

#[test]
fn a_pinned_lane_is_never_paused_or_closed_and_its_cap_still_moves() {
    let chain = chain();
    let pause = Op::Set {
        name: "blobs".into(),
        cap: Class::Critical,
        enabled: false,
    };
    let close = Op::Close {
        name: "blobs".into(),
    };
    for refused in [&pause, &close] {
        pass(&chain, refused);
        let enacted = enacted(&chain, refused).unwrap_err();
        assert_eq!(enacted.code, code::INVALID_INPUT, "{refused:?}");
    }
    assert_eq!(lanes(&chain), founded());
    assert_eq!(pending_halo_motions(&chain), []);
    let capped = Op::Set {
        name: "blobs".into(),
        cap: Class::Member,
        enabled: true,
    };
    pass(&chain, &capped);
    let moved = Lane {
        cap: Class::Member,
        ..founded()[0].clone()
    };
    assert_eq!(lanes(&chain)[0], moved);
}

#[test]
fn every_id_is_handed_out_once_and_then_lanes_are_reached_by_name() {
    let chain = chain();
    for n in 2..=LaneId::MAX {
        enacted(&chain, &open(&format!("lane-{n}"), Class::Client)).unwrap();
    }
    let close = Op::Close {
        name: "lane-255".into(),
    };
    enacted(&chain, &close).unwrap();
    for name in ["one-more", "another"] {
        enacted(&chain, &open(name, Class::Client)).unwrap();
        let held = lanes(&chain).into_iter().find(|lane| lane.name == name);
        assert_eq!(
            held.map(|lane| lane.id),
            Some(LaneId::MAX),
            "{name} is reached by its name"
        );
    }
}

fn pending_halo_motions(chain: &MockChain) -> Vec<Op> {
    let asked = valset::Query::Waiting {
        page: store::PageRequest::first(16),
    };
    let valset::Reply::Waiting { page, .. } = chain.query(valset::PROGRAM, &asked).unwrap() else {
        panic!("valset answers Waiting with Waiting");
    };
    page.items
        .into_iter()
        .map(|row| match row.read().unwrap().motion.read().unwrap() {
            Motion::Role { op, .. } => abi::decode(&op).unwrap(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_stale_motion_passes_its_vote_is_refused_by_halo_and_leaves_the_pending_set() {
    let chain = chain();
    let member = open("chat", Class::Member);
    assert!(matches!(
        vote(&chain, 1, &member),
        Ok(Voted::Counted { .. })
    ));
    pass(&chain, &open("chat", Class::Client));
    let opened = lane("chat", 2, Class::Client, 1);
    assert_eq!(lanes(&chain), [founded(), vec![opened.clone()]].concat());
    assert_eq!(pending_halo_motions(&chain), std::slice::from_ref(&member));
    assert_eq!(vote(&chain, 2, &member), Ok(Voted::Enacted));
    assert_eq!(lanes(&chain), [founded(), vec![opened]].concat());
    assert_eq!(pending_halo_motions(&chain), []);
    assert!(matches!(
        vote(&chain, 1, &member),
        Ok(Voted::Counted { votes: 1, .. })
    ));
    let garbage = b"not an op".to_vec();
    assert!(matches!(
        vote_raw(&chain, 1, garbage.clone()),
        Ok(Voted::Counted { .. })
    ));
    assert_eq!(vote_raw(&chain, 2, garbage), Ok(Voted::Enacted));
    assert_eq!(pending_halo_motions(&chain), [member]);
}

#[test]
fn an_op_is_described_by_its_lane() {
    let titles: Vec<String> = [
        open("chat", Class::Member),
        Op::Set {
            name: "chat".into(),
            cap: Class::Client,
            enabled: false,
        },
        Op::Close {
            name: "chat".into(),
        },
    ]
    .iter()
    .map(|op| crate::describe(op).title)
    .collect();
    assert_eq!(
        titles,
        ["Open lane · chat", "Set lane · chat", "Close lane · chat"]
    );
}

const PLACER: u64 = 40;
const STRANGER: u64 = 41;

fn as_key(n: u8) -> Origin {
    Origin::Signed(key(n))
}

fn owner_key(owner: u64) -> u8 {
    u8::try_from(owner - 10).unwrap()
}

fn asking(chain: &MockChain, n: u8, owner: u64) {
    chain
        .submit(as_key(n), PROGRAM, &Op::Register { owner })
        .unwrap();
}

fn claimed(chain: &MockChain, n: u8, by: u64) -> Result<(), Error> {
    chain.hold(key(owner_key(by)), by);
    let claim = Op::Claim { node: key(n) };
    chain
        .submit(as_key(owner_key(by)), PROGRAM, &claim)
        .map(drop)
}

fn owned_by(chain: &MockChain, n: u8, owner: u64) {
    asking(chain, n, owner);
    claimed(chain, n, owner).unwrap();
}

fn listed(chain: &MockChain, n: u8) -> Option<Node> {
    let asked = Query::Node { key: key(n) };
    let Reply::Node(listed) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Node answers Node");
    };
    listed
}

fn registered(chain: &MockChain, n: u8) {
    owned_by(chain, n, PLACER);
}

fn placements_on(
    chain: &MockChain,
    node: u8,
    after: Option<PlacementId>,
    limit: u32,
) -> (Vec<Placement>, Option<PlacementId>) {
    let asked = Query::Placements {
        node: key(node),
        after,
        limit: Some(limit),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Placements {
            placements, next, ..
        } => (placements, next),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_node_lists_itself_once_by_its_own_key() {
    let chain = chain();
    chain.at(5, 0);
    registered(&chain, 20);
    chain.at(6, 0);
    owned_by(&chain, 20, STRANGER);
    assert_eq!(
        listed(&chain, 20),
        Some(Node {
            key: key(20),
            owner: Some(STRANGER),
            asks: None,
            since: 5
        })
    );
    let register = Op::Register { owner: PLACER };
    let by_a_program = chain.submit(Origin::Program("chat".into()), PROGRAM, &register);
    assert_eq!(by_a_program.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn nodes_page_in_key_order_and_resume_after_next() {
    let chain = chain();
    for n in [24, 21, 23, 22] {
        registered(&chain, n);
    }
    let page = |after: Option<Vec<u8>>| match chain
        .query(
            PROGRAM,
            &Query::Nodes {
                after,
                limit: Some(3),
            },
        )
        .unwrap()
    {
        Reply::Nodes { nodes, next, .. } => (nodes, next),
        other => panic!("{other:?}"),
    };
    let (first, next) = page(None);
    let keys: Vec<Vec<u8>> = first.iter().map(|node| node.key.clone()).collect();
    assert_eq!(keys, [key(21), key(22), key(23)]);
    assert_eq!(next, Some(key(23)));
    let (rest, end) = page(next);
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].key, key(24));
    assert_eq!(end, None);
}

#[test]
fn an_owners_nodes_follow_each_register_and_leave() {
    let chain = chain();
    chain.at(4, 0);
    for n in [22, 21, 23] {
        registered(&chain, n);
    }
    owned_by(&chain, 23, STRANGER);
    let page = |owner: u64, after: Option<Vec<u8>>| match chain
        .query(
            PROGRAM,
            &Query::NodesOf {
                owner,
                after,
                limit: Some(1),
            },
        )
        .unwrap()
    {
        Reply::Nodes { nodes, next, .. } => (nodes, next),
        other => panic!("{other:?}"),
    };
    let (first, next) = page(PLACER, None);
    let node = Node {
        key: key(21),
        owner: Some(PLACER),
        asks: None,
        since: 4,
    };
    assert_eq!(first, [node]);
    assert_eq!(next, Some(key(21)));
    let (rest, end) = page(PLACER, next);
    assert_eq!(
        rest.iter().map(|node| node.key.clone()).collect::<Vec<_>>(),
        [key(22)]
    );
    assert_eq!(end, None);
    let (theirs, _) = page(STRANGER, None);
    assert_eq!(
        theirs
            .iter()
            .map(|node| node.key.clone())
            .collect::<Vec<_>>(),
        [key(23)]
    );
    chain.submit(as_key(21), PROGRAM, &Op::Leave).unwrap();
    let (left, _) = page(PLACER, None);
    assert_eq!(
        left.iter().map(|node| node.key.clone()).collect::<Vec<_>>(),
        [key(22)]
    );
}

#[test]
fn a_node_waits_with_the_account_it_asks_until_it_is_claimed_or_turned_away() {
    let chain = chain();
    let waits_for = |account: u64| {
        let asked = Query::Asking {
            account,
            after: None,
            limit: None,
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::Asking { nodes, next, .. } => {
                assert_eq!(next, None);
                let keys = nodes.iter().map(|node| node.read().unwrap().key);
                keys.collect::<Vec<_>>()
            }
            other => panic!("{other:?}"),
        }
    };
    for n in [22, 21, 23] {
        asking(&chain, n, PLACER);
    }
    assert_eq!(waits_for(PLACER), [key(21), key(22), key(23)]);
    asking(&chain, 23, STRANGER);
    assert_eq!(waits_for(PLACER), [key(21), key(22)]);
    assert_eq!(waits_for(STRANGER), [key(23)]);

    claimed(&chain, 21, PLACER).unwrap();
    asking(&chain, 21, PLACER);
    assert_eq!(waits_for(PLACER), [key(22)]);

    let turns_away = |by: u64, n: u8| {
        chain.hold(key(owner_key(by)), by);
        let unlist = Op::Unlist { node: key(n) };
        chain.submit(as_key(owner_key(by)), PROGRAM, &unlist)
    };
    let refused = turns_away(STRANGER, 22).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    turns_away(PLACER, 22).unwrap();
    assert!(waits_for(PLACER).is_empty());
    assert_eq!(listed(&chain, 22), None);

    asking(&chain, 21, STRANGER);
    let refused = turns_away(STRANGER, 21).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(
        waits_for(STRANGER),
        [key(23)],
        "21 is another's and waits for none"
    );
}

#[test]
fn a_program_changes_the_lanes_named_under_it_and_no_other() {
    let chain = chain();
    let huddle = Origin::Program("huddle".into());
    chain
        .submit(huddle.clone(), PROGRAM, &open("huddle/live", Class::Client))
        .unwrap();
    let set = Op::Set {
        name: "huddle/live".into(),
        cap: Class::Member,
        enabled: false,
    };
    chain.submit(huddle.clone(), PROGRAM, &set).unwrap();
    for foreign in ["blobs", "huddlex/live", "chat/live"] {
        let refused = chain
            .submit(huddle.clone(), PROGRAM, &open(foreign, Class::Client))
            .unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{foreign}");
    }
    let close = Op::Close {
        name: "huddle/live".into(),
    };
    chain.submit(huddle, PROGRAM, &close).unwrap();
    assert_eq!(lanes(&chain), founded());
}

#[test]
fn a_renamed_program_changes_the_lanes_named_under_the_name_it_had() {
    let chain = chain();
    let huddle = Origin::Program("huddle".into());
    chain
        .submit(huddle, PROGRAM, &open("huddle/live", Class::Client))
        .unwrap();
    let moved = ("huddle".to_owned(), "ducktape-industries/huddle".to_owned());
    RENAMED.with_borrow_mut(|renamed| renamed.push(moved));
    let renamed = Origin::Program("ducktape-industries/huddle".into());
    let set = Op::Set {
        name: "huddle/live".into(),
        cap: Class::Member,
        enabled: false,
    };
    chain.submit(renamed.clone(), PROGRAM, &set).unwrap();
    let refused = chain
        .submit(renamed.clone(), PROGRAM, &open("chat/live", Class::Client))
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let close = Op::Close {
        name: "huddle/live".into(),
    };
    chain.submit(renamed, PROGRAM, &close).unwrap();
    assert_eq!(lanes(&chain), founded());
}

mod accounts;
mod again;
mod commands;
mod confirming;
mod folders;
mod followed;
mod given;
mod guards;
mod in_its_name;
mod logs;
mod may;
mod older;
mod place;
mod read;
mod share;
mod slots;
mod surplus;
mod two_writers;
mod waiting;

fn coordinator(n: u8) -> Coordinator {
    Coordinator {
        key: key(n),
        at: format!("coordinator-{n}.example.org:9100"),
    }
}

fn coordinators(chain: &MockChain) -> Coordinators {
    match chain.query(PROGRAM, &Query::Coordinators).unwrap() {
        Reply::Coordinators(coordinators) => coordinators,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_vote_names_the_coordinators_whole_and_each_change_raises_the_sequence() {
    let chain = chain();
    assert_eq!(coordinators(&chain), Coordinators::default());
    let named = Op::Coordinators {
        list: vec![coordinator(7), coordinator(8)],
    };
    pass(&chain, &named);
    assert_eq!(
        coordinators(&chain),
        Coordinators {
            sequence: 1,
            list: vec![coordinator(7), coordinator(8)],
        }
    );
    enacted(&chain, &Op::Coordinators { list: Vec::new() }).unwrap();
    assert_eq!(
        coordinators(&chain),
        Coordinators {
            sequence: 2,
            list: Vec::new(),
        }
    );
    chain.hold(key(1), STRANGER);
    let refused = chain
        .submit(
            Origin::Signed(key(1)),
            PROGRAM,
            &Op::Coordinators {
                list: vec![coordinator(7)],
            },
        )
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(coordinators(&chain).sequence, 2);
}

#[test]
fn a_coordinator_needs_a_node_key_and_a_host_port_and_is_listed_once() {
    let chain = chain();
    let short = Coordinator {
        key: vec![7; 31],
        ..coordinator(7)
    };
    let portless = Coordinator {
        at: "coordinator.example.org".into(),
        ..coordinator(7)
    };
    for list in [
        vec![short],
        vec![portless],
        vec![coordinator(7), coordinator(7)],
    ] {
        let refused = enacted(&chain, &Op::Coordinators { list }).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(coordinators(&chain), Coordinators::default());
}

fn opens_by_link(chain: &MockChain) -> Vec<Vec<u8>> {
    match chain.query(PROGRAM, &Query::OpensByLink).unwrap() {
        Reply::OpensByLink(through) => through,
        other => panic!("{other:?}"),
    }
}

fn open_by_link(through: &[u8]) -> Op {
    Op::OpenByLink {
        through: through.iter().map(|n| key(*n)).collect(),
    }
}

#[test]
fn a_network_is_found_by_its_link_through_the_listed_coordinators_the_vote_chose_and_no_other() {
    let chain = chain();
    let list = vec![coordinator(7), coordinator(8)];
    enacted(&chain, &Op::Coordinators { list }).unwrap();
    assert!(opens_by_link(&chain).is_empty(), "to list one says nothing");
    for through in [&[9][..], &[7, 7]] {
        let refused = enacted(&chain, &open_by_link(through)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    enacted(&chain, &open_by_link(&[7, 8])).unwrap();
    assert_eq!(opens_by_link(&chain), [key(7), key(8)]);
    let off_the_list = Op::ChangeCoordinators {
        add: Vec::new(),
        remove: vec![key(7)],
    };
    enacted(&chain, &off_the_list).unwrap();
    assert_eq!(opens_by_link(&chain), [key(8)]);
    enacted(&chain, &open_by_link(&[])).unwrap();
    assert!(opens_by_link(&chain).is_empty());

    chain.hold(key(1), STRANGER);
    let one_alone = chain.submit(Origin::Signed(key(1)), PROGRAM, &open_by_link(&[8]));
    assert_eq!(one_alone.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_founding_that_hands_over_coordinators_goes_on_from_their_sequence() {
    let mut chain = MockChain::default();
    chain.seat::<Halo>(PROGRAM);
    let founded = Coordinators {
        sequence: 4,
        list: vec![coordinator(7)],
    };
    let genesis = Genesis {
        lanes: vec![founding("blobs", Class::Critical, true)],
        grants: Vec::new(),
        optional: Vec::new(),
        for_owners: vec![("workspace".into(), true)],
    };
    chain.init(PROGRAM, &(genesis, founded.clone())).unwrap();
    assert_eq!(coordinators(&chain), founded);
    let mut bare = MockChain::default();
    bare.seat::<Halo>(PROGRAM);
    let genesis = Genesis {
        lanes: Vec::new(),
        grants: Vec::new(),
        optional: Vec::new(),
        for_owners: Vec::new(),
    };
    bare.init(PROGRAM, &genesis).unwrap();
    assert_eq!(coordinators(&bare), Coordinators::default());
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
