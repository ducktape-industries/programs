//! The program on a `MockChain`, with a real valset bound to the validators role: what the
//! validators' vote opens, sets and closes, and what the table refuses.

use std::cell::RefCell;

use ::program::{Error, MockChain, Origin, code};
use programs_contract::CODE_KIND;
use valset::{Member, Motion, Valset, Voted};

use crate::{
    Capability, Class, Code, Founded, Genesis, Grants, Halo, Lane, LaneId, MAX_NAME, Node, Op,
    PROGRAM, Placement, PlacementId, Query, Reply,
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
    let chain = founded_unheld();
    kept(&chain, &founded_code());
    chain
}

fn founded_unheld() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Valset>(valset::PROGRAM);
    chain.seat::<Halo>(PROGRAM);
    chain.seat::<blobs::Blobs>(blobs::PROGRAM);
    chain.seat::<Roster>(programs_contract::PROGRAM);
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
        grants: vec![(
            "compute".into(),
            Grants {
                grants: founded_code().grants,
                targets: Vec::new(),
            },
        )],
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

const UNROSTERED: &str = "unrostered";

thread_local! {
    static RENAMED: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

struct Roster;

impl ::program::Program for Roster {
    const NAME: &'static str = programs_contract::PROGRAM;
    type Op = ();
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn query(
        ctx: &::program::QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        match query {
            programs_contract::Query::Program(program) => {
                let digest = match program.as_str() {
                    "compute" => Some([9; 32]),
                    UNROSTERED => None,
                    _ => Some([5; 32]),
                };
                let entry = digest.map(|digest| programs_contract::Entry {
                    program,
                    code: abi::BlobId::Sha256(digest),
                    params: Vec::new(),
                });
                let height = ctx.env().height;
                Ok(programs_contract::Reply::Program { height, entry })
            }
            programs_contract::Query::Renames(_) => {
                let renamed = RENAMED.with_borrow(Clone::clone);
                Ok(programs_contract::Reply::Renames(renamed))
            }
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the roster answers no {other:?}"),
            )),
        }
    }
}

const PUTTER: u8 = 60;

fn kept(chain: &MockChain, code: &Code) {
    kept_as(chain, code, CODE_KIND);
}

fn kept_as(chain: &MockChain, code: &Code, kind: &str) {
    chain.hold(key(PUTTER), u64::from(PUTTER));
    let entry = blob::contract::Entry {
        id: code.code,
        kind: kind.into(),
        len: code.len,
    };
    let put = blobs::Op::Put { blobs: vec![entry] };
    let output = chain.submit(as_key(PUTTER), blobs::PROGRAM, &put).unwrap();
    let bundle: u64 = abi::decode(&output).unwrap();
    for validator in VALIDATORS {
        let receipt = blobs::Op::Receipt { bundle };
        chain
            .submit(as_key(validator), blobs::PROGRAM, &receipt)
            .unwrap();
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
        grants: Vec::new(),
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
    let unheld = enacted(&chain, &set).unwrap_err();
    assert_eq!(unheld.code, code::NOT_FOUND);
    assert!(
        unheld.message.contains(&abi::hex(code.code.digest())),
        "{}",
        unheld.message
    );
    kept(&chain, &code);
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
fn approved_codes_page_after_next_until_none_remain() {
    let chain = chain();
    let code = Code {
        code: abi::BlobId::Sha256([3; 32]),
        len: 300,
        grants: vec![Capability::Http],
    };
    kept(&chain, &code);
    for program in ["model", "egress"] {
        let set = Op::Code {
            program: program.into(),
            code: Some(code.clone()),
        };
        enacted(&chain, &set).unwrap();
    }
    let page = |after: Option<String>| match chain
        .query(
            PROGRAM,
            &Query::Codes {
                after,
                limit: Some(2),
            },
        )
        .unwrap()
    {
        Reply::Codes { codes, next, .. } => (codes, next),
        other => panic!("{other:?}"),
    };
    let (first, next) = page(None);
    assert_eq!(first.len(), 2);
    assert_eq!(next.as_deref(), Some(first[1].program.as_str()));
    let (second, last) = page(next);
    assert_eq!(last, None);
    let mut listed: Vec<(String, Code)> = (first.into_iter().chain(second))
        .map(|approved| (approved.program, approved.code))
        .collect();
    listed.sort_by_key(|(program, _)| program.clone());
    let mut model = code.clone();
    model.grants.sort();
    assert_eq!(
        listed,
        vec![
            ("compute".to_owned(), founded_code()),
            ("egress".to_owned(), model.clone()),
            ("model".to_owned(), model),
        ]
    );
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

mod slots;
