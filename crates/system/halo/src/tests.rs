//! The program on a `MockChain`, with a real valset bound to the validators role: what the
//! validators' vote opens, sets and closes, and what the table refuses.

use ::program::{Error, MockChain, Origin, code};
use valset::{Member, Motion, Valset, Voted};

use crate::{
    Capability, Class, Code, Founded, Genesis, Halo, Lane, LaneId, MAX_NAME, Node, Op, PROGRAM,
    Placement, PlacementId, Port, Proto, Query, Reply,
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

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Valset>(valset::PROGRAM);
    chain.seat::<Halo>(PROGRAM);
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
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init(valset::PROGRAM, &seated).unwrap();
    let lanes = Genesis {
        lanes: vec![
            founding("blobs", Class::Critical, true),
            founding("live", Class::Client, false),
        ],
        codes: vec![("compute".into(), founded_code())],
    };
    chain.init(PROGRAM, &lanes).unwrap();
    chain
}

fn founded_code() -> Code {
    Code {
        code: abi::BlobId::Sha256([9; 32]),
        len: 900,
        grants: vec![Capability::Process, Capability::Workdir],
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
        codes: Vec::new(),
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
fn every_id_is_handed_out_once_and_then_no_lane_opens() {
    let chain = chain();
    for n in 2..=LaneId::MAX {
        enacted(&chain, &open(&format!("lane-{n}"), Class::Client)).unwrap();
    }
    let spent = enacted(&chain, &open("one-more", Class::Client)).unwrap_err();
    assert_eq!(spent.code, code::CAPACITY);
    let close = Op::Close {
        name: "lane-255".into(),
    };
    enacted(&chain, &close).unwrap();
    let still = enacted(&chain, &open("one-more", Class::Client)).unwrap_err();
    assert_eq!(
        still.code,
        code::CAPACITY,
        "a closed lane's id is not handed out again"
    );
}

fn pending_halo_motions(chain: &MockChain) -> Vec<Op> {
    let asked = valset::Query::Motions {
        page: store::PageRequest::first(16),
    };
    let valset::Reply::Motions { page, .. } = chain.query(valset::PROGRAM, &asked).unwrap() else {
        panic!("valset answers Motions with Motions");
    };
    page.items
        .into_iter()
        .map(|pending| match pending.motion {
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

fn place_on(chain: &MockChain, node: u8, by: u8) -> Result<(), Error> {
    place_as(chain, node, by, "compute")
}

fn place_as(chain: &MockChain, node: u8, by: u8, program: &str) -> Result<(), Error> {
    let op = Op::Place {
        node: key(node),
        program: program.into(),
        code: abi::BlobId::Sha256([9; 32]),
        grants: vec![Capability::Submit, Capability::Process, Capability::Submit],
        folder: None,
        listen: vec![],
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn tcp(port: u16) -> Port {
    Port {
        port,
        proto: Proto::Tcp,
    }
}

fn udp(port: u16) -> Port {
    Port {
        port,
        proto: Proto::Udp,
    }
}

fn place_listening(
    chain: &MockChain,
    node: u8,
    program: &str,
    grants: Vec<Capability>,
    listen: Vec<Port>,
) -> Result<(), Error> {
    let op = Op::Place {
        node: key(node),
        program: program.into(),
        code: abi::BlobId::Sha256([9; 32]),
        grants,
        folder: None,
        listen,
    };
    chain.submit(as_key(30), PROGRAM, &op).map(drop)
}

fn listening(chain: &MockChain, id: PlacementId) -> Vec<Port> {
    match chain.query(PROGRAM, &Query::Listening { id }).unwrap() {
        Reply::Listening(ports) => ports,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_port_binds_only_under_listen_and_once_a_node_until_its_placement_goes() {
    let chain = placed_chain();
    registered(&chain, 20);
    registered(&chain, 21);
    let listen = || vec![Capability::Process, Capability::Listen];
    let unlistened = place_listening(&chain, 20, "egress", vec![], vec![tcp(443)]).unwrap_err();
    assert_eq!(unlistened.code, code::INVALID_INPUT);
    place_listening(
        &chain,
        20,
        "egress",
        listen(),
        vec![udp(443), tcp(443), tcp(443)],
    )
    .unwrap();
    assert_eq!(listening(&chain, 0), [tcp(443), udp(443)]);
    let taken = place_listening(&chain, 20, "model", listen(), vec![tcp(443)]).unwrap_err();
    assert_eq!(taken.code, code::WRONG_STATE);
    place_listening(&chain, 21, "model", listen(), vec![tcp(443)]).unwrap();
    place_listening(&chain, 20, "egress", listen(), vec![tcp(443), tcp(8443)]).unwrap();
    assert_eq!(listening(&chain, 0), []);
    assert_eq!(listening(&chain, 2), [tcp(443), tcp(8443)]);
    place_listening(&chain, 20, "model", listen(), vec![udp(443)]).unwrap();
    chain
        .submit(as_key(30), PROGRAM, &Op::Unplace { id: 2 })
        .unwrap();
    assert_eq!(listening(&chain, 2), []);
    place_listening(&chain, 20, "compute", listen(), vec![tcp(443)]).unwrap();
    assert_eq!(lanes(&chain), founded());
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

fn placed_chain() -> MockChain {
    let chain = chain();
    chain.hold(key(30), PLACER);
    chain.hold(key(31), STRANGER);
    chain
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
fn a_programs_halo_code_is_the_votes_and_starts_as_founded() {
    let chain = chain();
    let asked = |program: &str| match chain
        .query(
            PROGRAM,
            &Query::Code {
                program: program.into(),
            },
        )
        .unwrap()
    {
        Reply::Code(code) => code,
        other => panic!("{other:?}"),
    };
    assert_eq!(asked("compute"), Some(founded_code()));
    assert_eq!(asked("model"), None);
    let code = Code {
        code: abi::BlobId::Sha256([3; 32]),
        len: 300,
        grants: vec![Capability::Secrets, Capability::Http, Capability::Http],
    };
    let set = Op::Code {
        program: "model".into(),
        code: Some(code.clone()),
    };
    let by_a_key = chain.submit(as_key(20), PROGRAM, &set);
    assert_eq!(by_a_key.unwrap_err().code, code::UNAUTHORIZED);
    enacted(&chain, &set).unwrap();
    let mut kept = code.grants.clone();
    kept.sort();
    kept.dedup();
    assert_eq!(asked("model").map(|code| code.grants), Some(kept));
    let clear = Op::Code {
        program: "model".into(),
        code: None,
    };
    enacted(&chain, &clear).unwrap();
    assert_eq!(asked("model"), None);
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
fn its_owner_places_on_a_listed_node_and_grants_are_kept_sorted_once() {
    let chain = placed_chain();
    let unlisted = place_on(&chain, 20, 30).unwrap_err();
    assert_eq!(unlisted.code, code::NOT_FOUND);
    registered(&chain, 20);
    chain.at(9, 0);
    place_on(&chain, 20, 30).unwrap();
    let (placed, next) = placements_on(&chain, 20, None, 10);
    assert_eq!(next, None);
    assert_eq!(
        placed,
        [Placement {
            id: 0,
            node: key(20),
            program: "compute".into(),
            code: abi::BlobId::Sha256([9; 32]),
            grants: vec![Capability::Process, Capability::Submit],
            folder: None,
            by: PLACER,
            since: 9,
        }]
    );
    let Reply::Placement(one) = chain.query(PROGRAM, &Query::Placement { id: 0 }).unwrap() else {
        panic!("Placement answers Placement");
    };
    assert_eq!(one.as_ref(), placed.first());
}

#[test]
fn only_a_nodes_owner_or_the_vote_places_on_it() {
    let chain = placed_chain();
    registered(&chain, 20);
    let by_a_stranger = place_on(&chain, 20, 31).unwrap_err();
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);
    let by_the_node_itself = place_on(&chain, 20, 20).unwrap_err();
    assert_eq!(by_the_node_itself.code, code::UNAUTHORIZED);
    chain.register(valset::PROGRAM, 50);
    let voted = Op::Place {
        node: key(20),
        program: "compute".into(),
        code: abi::BlobId::Sha256([9; 32]),
        grants: vec![],
        folder: Some("/srv/compute".into()),
        listen: vec![],
    };
    enacted(&chain, &voted).unwrap();
    asking(&chain, 20, STRANGER);
    let still_placed = claimed(&chain, 20, STRANGER).unwrap_err();
    assert_eq!(still_placed.code, code::WRONG_STATE);
    let [voted] = placements_on(&chain, 20, None, 10).0.try_into().unwrap();
    chain
        .submit(as_key(20), PROGRAM, &Op::Unplace { id: voted.id })
        .unwrap();
    claimed(&chain, 20, STRANGER).unwrap();
    place_on(&chain, 20, 31).unwrap();
    let [placed] = placements_on(&chain, 20, None, 10).0.try_into().unwrap();
    assert_eq!((placed.id, placed.by), (1, STRANGER));
}

#[test]
fn a_register_only_asks_and_the_asked_accounts_claim_binds_the_node() {
    let chain = placed_chain();
    chain.at(3, 0);
    asking(&chain, 20, PLACER);
    let asked = Node {
        key: key(20),
        owner: None,
        asks: Some(PLACER),
        since: 3,
    };
    assert_eq!(listed(&chain, 20), Some(asked));
    let unclaimed = place_on(&chain, 20, 30).unwrap_err();
    assert_eq!(unclaimed.code, code::UNAUTHORIZED);
    let by_another = claimed(&chain, 20, STRANGER).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    claimed(&chain, 20, PLACER).unwrap();
    place_on(&chain, 20, 30).unwrap();
    let owned = Node {
        key: key(20),
        owner: Some(PLACER),
        asks: None,
        since: 3,
    };
    assert_eq!(listed(&chain, 20), Some(owned));
    let again = claimed(&chain, 20, PLACER).unwrap_err();
    assert_eq!(
        again.code,
        code::UNAUTHORIZED,
        "a claim answers one Register"
    );
}

#[test]
fn a_node_asking_another_owner_keeps_its_owner_and_placements_until_that_owner_claims_it() {
    let chain = placed_chain();
    owned_by(&chain, 20, PLACER);
    place_on(&chain, 20, 30).unwrap();
    asking(&chain, 20, STRANGER);
    let owner = listed(&chain, 20).and_then(|node| node.owner);
    assert_eq!(owner, Some(PLACER), "a Register alone binds no one");
    let by_the_asked = place_on(&chain, 20, 31).unwrap_err();
    assert_eq!(by_the_asked.code, code::UNAUTHORIZED);
    let over_placements = claimed(&chain, 20, STRANGER).unwrap_err();
    assert_eq!(over_placements.code, code::WRONG_STATE);
    assert_eq!(placements_on(&chain, 20, None, 10).0.len(), 1);
    chain
        .submit(as_key(20), PROGRAM, &Op::Unplace { id: 0 })
        .unwrap();
    claimed(&chain, 20, STRANGER).unwrap();
    let nodes_of = |owner: u64| match chain
        .query(
            PROGRAM,
            &Query::NodesOf {
                owner,
                after: None,
                limit: None,
            },
        )
        .unwrap()
    {
        Reply::Nodes { nodes, .. } => nodes.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!((nodes_of(PLACER), nodes_of(STRANGER)), (0, 1));
}

#[test]
fn a_second_place_of_a_program_on_a_node_replaces_the_first_under_a_new_id() {
    let chain = placed_chain();
    registered(&chain, 20);
    place_on(&chain, 20, 30).unwrap();
    place_as(&chain, 20, 30, "model").unwrap();
    place_on(&chain, 20, 30).unwrap();
    let ids = |chain: &MockChain| -> Vec<PlacementId> {
        let placed = placements_on(chain, 20, None, 10).0;
        placed.iter().map(|placed| placed.id).collect()
    };
    assert_eq!(ids(&chain), [1, 2]);
    let Reply::Placement(replaced) = chain.query(PROGRAM, &Query::Placement { id: 0 }).unwrap()
    else {
        panic!("Placement answers Placement");
    };
    assert_eq!(replaced, None);
    chain
        .submit(as_key(30), PROGRAM, &Op::Unplace { id: 2 })
        .unwrap();
    place_on(&chain, 20, 30).unwrap();
    assert_eq!(ids(&chain), [1, 3]);
}

#[test]
fn placements_page_by_id_on_their_node_alone() {
    let chain = placed_chain();
    registered(&chain, 20);
    registered(&chain, 21);
    for (node, program) in [(20, "a"), (21, "b"), (20, "c"), (20, "d")] {
        place_as(&chain, node, 30, program).unwrap();
    }
    let (first, next) = placements_on(&chain, 20, None, 2);
    let ids: Vec<PlacementId> = first.iter().map(|placed| placed.id).collect();
    assert_eq!(ids, [0, 2]);
    assert_eq!(next, Some(2));
    let (rest, end) = placements_on(&chain, 20, next, 2);
    assert_eq!(rest.iter().map(|placed| placed.id).collect::<Vec<_>>(), [3]);
    assert_eq!(end, None);
    assert_eq!(placements_on(&chain, 21, None, 10).0.len(), 1);
}

#[test]
fn a_placement_is_taken_away_by_its_placer_its_node_or_the_vote_alone() {
    let chain = placed_chain();
    registered(&chain, 20);
    for program in ["a", "b", "c"] {
        place_as(&chain, 20, 30, program).unwrap();
    }
    let by_a_stranger = chain.submit(as_key(31), PROGRAM, &Op::Unplace { id: 0 });
    assert_eq!(by_a_stranger.unwrap_err().code, code::UNAUTHORIZED);
    chain
        .submit(as_key(30), PROGRAM, &Op::Unplace { id: 0 })
        .unwrap();
    chain
        .submit(as_key(20), PROGRAM, &Op::Unplace { id: 1 })
        .unwrap();
    enacted(&chain, &Op::Unplace { id: 2 }).unwrap();
    assert!(placements_on(&chain, 20, None, 10).0.is_empty());
    let gone = chain.submit(as_key(30), PROGRAM, &Op::Unplace { id: 0 });
    assert_eq!(gone.unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_node_leaves_only_once_nothing_is_placed_on_it() {
    let chain = placed_chain();
    registered(&chain, 20);
    place_on(&chain, 20, 30).unwrap();
    let still_placed = chain.submit(as_key(20), PROGRAM, &Op::Leave);
    assert_eq!(still_placed.unwrap_err().code, code::INVALID_INPUT);
    chain
        .submit(as_key(20), PROGRAM, &Op::Unplace { id: 0 })
        .unwrap();
    chain.submit(as_key(20), PROGRAM, &Op::Leave).unwrap();
    let Reply::Node(gone) = chain.query(PROGRAM, &Query::Node { key: key(20) }).unwrap() else {
        panic!("Node answers Node");
    };
    assert_eq!(gone, None);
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
fn a_node_registers_reads_its_listing_and_unplaces_through_the_carrier() {
    use ::program::{Env, MockHost, Program as _};
    use abi::carrier::{self, halo};
    let chain = chain();
    let store = chain.host(PROGRAM);
    let env = |origin| Env {
        origin,
        ..MockHost::env(PROGRAM)
    };
    let act = |act| store.attempt(|| crate::Halo::carrier(&store.exec(env(as_key(3))), act));
    let read = |read| {
        let answer = crate::Halo::read(&store.query(env(Origin::Root)), carrier::Read::Halo(read));
        match answer.unwrap() {
            carrier::Answer::Halo(answer) => answer,
            other => panic!("halo answered {other:?}"),
        }
    };
    let register = carrier::Act::Halo(halo::Act::Register { owner: PLACER });
    assert!(
        crate::Halo::carrier_access(&store.query(env(as_key(3))), &register)
            .unwrap()
            .is_empty()
    );
    act(register).unwrap();
    assert_eq!(
        read(halo::Read::Node { key: key(3) }),
        halo::Answer::Node(Some(halo::Listed {
            owner: None,
            asks: Some(PLACER)
        }))
    );
    claimed(&chain, 3, PLACER).unwrap();
    place_on(&chain, 3, owner_key(PLACER)).unwrap();
    let halo::Answer::Placements { placements, next } = read(halo::Read::Placements {
        node: key(3),
        after: None,
        limit: None,
    }) else {
        panic!("Placements answers Placements");
    };
    assert_eq!((placements.len(), next), (1, None));
    assert_eq!(read(halo::Read::Lanes), halo::Answer::Lanes(lanes(&chain)));
    let unplace = carrier::Act::Halo(halo::Act::Unplace {
        id: placements[0].id,
    });
    act(unplace).unwrap();
    let halo::Answer::Placements { placements, .. } = read(halo::Read::Placements {
        node: key(3),
        after: None,
        limit: None,
    }) else {
        panic!("Placements answers Placements");
    };
    assert!(placements.is_empty());
}
