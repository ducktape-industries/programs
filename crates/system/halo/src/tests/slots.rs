//! Slots: a node's owner, or on an attached node each program's placers and the vote, runs a
//! program within its grants row and the grants the node takes, rules its terms and takes it away.

use ::program::{Env, Error, MockChain, MockHost, Origin, Program as _, code};
use abi::carrier::{self, halo};
use abi::open::Later;
use identity_contract::mock::Profiles as _;
use identity_contract::{Kind, Profile};

use super::{
    BOOKED, COMPUTE_CODE, PLACER, ROSTER_ASKED, STRANGER, Scheduler, UNROSTERED, as_key, asking,
    chain, claimed, enacted, founded_code, founded_grants, key, listed, owned_by, pass,
    placements_on, registered,
};
use crate::{
    Capability, Genesis, Grants, Halo, Hosting, MAX_PAGE, Op, Open, PROGRAM, Placement,
    PlacementId, ProgramPlacers, Query, Removed, Reply, Running, Runs, Terms, Unrunnable,
};

pub(super) const DEPLOYER: u8 = 30;
pub(super) const OUTSIDER: u8 = 31;
pub(super) const OPERATOR: u64 = 43;
pub(super) const OPERATOR_KEY: u8 = 33;
const PROGRAMS: [&str; 3] = ["compute", "egress", "model"];
const ASK_THE_VOTE: &str = "Ask the person who manages each validator's computer, never the computer's own account, to send this op as a vote of the role halo";

pub(super) fn placed() -> MockChain {
    placed_over(chain())
}

fn placed_over(chain: MockChain) -> MockChain {
    let chain = placers_over(chain);
    for (program, grants) in GRANTED {
        let row = Grants {
            grants: grants.to_vec(),
            targets: Vec::new(),
        };
        enacted(&chain, &granting(program, Some(row))).unwrap();
    }
    chain
}

const GRANTED: [(&str, [Capability; 2]); 2] = [
    ("egress", [Capability::Http, Capability::Lane]),
    ("model", [Capability::Lane, Capability::Submit]),
];

fn placers_over(mut chain: MockChain) -> MockChain {
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.hold(key(DEPLOYER), PLACER);
    chain.hold(key(OUTSIDER), STRANGER);
    chain.register(valset::PROGRAM, 50);
    let acl = ownership::Op::Create {
        name: "placement ACL".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(as_key(DEPLOYER), ownership::PROGRAM, &acl)
        .unwrap();
    let policy: u64 = abi::decode(&made).unwrap();
    for program in PROGRAMS {
        let named = Op::PlacersOf {
            program: program.into(),
            policy: Some(policy),
        };
        enacted(&chain, &named).unwrap();
    }
    chain
}

pub(super) fn hosted(chain: &MockChain, node: u8) {
    owned_by(chain, node, OPERATOR);
    attach(chain, OPERATOR_KEY, node, true).unwrap();
}

fn attach(chain: &MockChain, by: u8, node: u8, attached: bool) -> Result<(), Error> {
    let op = Op::Attach {
        node: key(node),
        attached,
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn took(chain: &MockChain, by: u8, op: &Op) -> Result<Removed, Error> {
    let answer = chain.submit(as_key(by), PROGRAM, op)?;
    Ok(abi::decode(&answer).unwrap())
}

fn all_of(slots: &[PlacementId]) -> Removed {
    Removed {
        slots: slots.to_vec(),
        more: false,
    }
}

fn allow(chain: &MockChain, by: u8, node: u8, grants: Vec<Capability>) -> Result<Removed, Error> {
    let op = Op::Allow {
        node: key(node),
        grants,
    };
    took(chain, by, &op)
}

pub(super) fn place(chain: &MockChain, by: u8, node: u8, program: &str) -> Result<(), Error> {
    let op = Op::PlaceOn {
        node: key(node),
        program: program.into(),
        folder: None,
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

pub(super) fn as_node(chain: &MockChain, node: u8, act: halo::Act) -> Result<(), Error> {
    let store = chain.host(PROGRAM);
    let env = Env {
        origin: as_key(node),
        ..MockHost::env(PROGRAM)
    };
    store.attempt(|| Halo::carrier(&store.exec(env), carrier::Act::Halo(act)))
}

fn read(chain: &MockChain, read: halo::Read) -> halo::Answer {
    let store = chain.host(PROGRAM);
    let env = Env {
        origin: Origin::Root,
        ..MockHost::env(PROGRAM)
    };
    match Halo::read(&store.query(env), carrier::Read::Halo(read)).unwrap() {
        carrier::Answer::Halo(answer) => answer,
        other => panic!("halo answered {other:?}"),
    }
}

fn describe(chain: &MockChain, node: u8, accepts: Vec<Capability>) -> Result<(), Error> {
    as_node(chain, node, halo::Act::Describe { accepts })
}

pub(super) fn placement(chain: &MockChain, id: PlacementId) -> Option<Placement> {
    match chain.query(PROGRAM, &Query::Placement { id }).unwrap() {
        Reply::Placement(placement) => placement,
        other => panic!("{other:?}"),
    }
}

pub(super) fn terms(chain: &MockChain, id: PlacementId) -> Option<Terms> {
    match chain.query(PROGRAM, &Query::Terms { id }).unwrap() {
        Reply::Terms(terms) => terms,
        other => panic!("{other:?}"),
    }
}

fn machine(chain: &MockChain, node: u8) -> Option<Vec<Capability>> {
    match chain
        .query(PROGRAM, &Query::Machine { key: key(node) })
        .unwrap()
    {
        Reply::Machine(accepts) => accepts,
        other => panic!("{other:?}"),
    }
}

fn hosting(chain: &MockChain, node: u8) -> Option<Hosting> {
    match chain
        .query(PROGRAM, &Query::Hosting { key: key(node) })
        .unwrap()
    {
        Reply::Hosting(hosting) => hosting,
        other => panic!("{other:?}"),
    }
}

fn placers(chain: &MockChain, after: Option<String>, limit: u32) -> Vec<ProgramPlacers> {
    let asked = Query::PlacersOf {
        after,
        limit: Some(limit),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::PlacersOf { placers, .. } => placers,
        other => panic!("{other:?}"),
    }
}

pub(super) fn rule(
    chain: &MockChain,
    by: u8,
    id: PlacementId,
    terms: Option<Terms>,
) -> Result<(), Error> {
    chain
        .submit(as_key(by), PROGRAM, &Op::Terms { id, terms })
        .map(drop)
}

fn a_new_nodes() -> Vec<Capability> {
    (Capability::BY_DEFAULT.into_iter())
        .filter(|grant| ![Capability::Shell, Capability::Loopback].contains(grant))
        .collect()
}

pub(super) fn owners_terms(node: u8, owner: u64) -> Terms {
    Terms {
        labels: vec![format!("node={}", abi::hex(&key(node)))],
        reserved: true,
        callers: Some(vec![owner]),
    }
}

#[test]
fn a_slot_runs_its_programs_live_code_within_its_grants_row_and_follows_each_grants_vote() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let running = placement(&chain, 0).unwrap();
    assert_eq!(running.code, founded_code());
    assert_eq!(running.grants, founded_grants());
    assert_eq!((running.by, running.folder), (PLACER, None));
    let narrowed = Grants {
        grants: vec![Capability::Process],
        targets: vec!["blobs".into()],
    };
    enacted(&chain, &granting("compute", Some(narrowed.clone()))).unwrap();
    let running = placement(&chain, 0).unwrap();
    assert_eq!(
        (running.id, running.code, running.grants),
        (0, founded_code(), narrowed.grants.clone())
    );
    let files = Op::PlaceOn {
        node: key(20),
        program: "files".into(),
        folder: None,
    };
    assert_eq!(enacted(&chain, &files).unwrap_err().code, code::NOT_FOUND);
    enacted(&chain, &granting(UNROSTERED, Some(narrowed))).unwrap();
    let unrostered = Op::PlaceOn {
        node: key(20),
        program: UNROSTERED.into(),
        folder: None,
    };
    enacted(&chain, &unrostered).unwrap();
    assert_eq!(placement(&chain, 1), None);
    let (listed, next) = placements_on(&chain, 20, None, 10);
    let ids: Vec<PlacementId> = listed.iter().map(|placement| placement.id).collect();
    assert_eq!((ids, next), (vec![0], None));
}

#[test]
fn on_an_attached_node_a_programs_placers_or_the_vote_place_and_unplace_and_the_node_unplaces_its_own()
 {
    let chain = placed();
    hosted(&chain, 20);
    let stranger = place(&chain, OUTSIDER, 20, "compute").unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let voted = Op::PlaceOn {
        node: key(20),
        program: "egress".into(),
        folder: Some("vps1".into()),
    };
    enacted(&chain, &voted).unwrap();
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(
        placement(&chain, 0).unwrap().folder.as_deref(),
        Some("vps1")
    );
    for folder in ["/home/me", "..", "a/b", ""] {
        let named = Op::PlaceOn {
            node: key(20),
            program: "compute".into(),
            folder: Some(folder.into()),
        };
        let refused = chain.submit(as_key(DEPLOYER), PROGRAM, &named).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{folder}");
    }
    let unplace = |by: u8, id: PlacementId| {
        chain
            .submit(as_key(by), PROGRAM, &Op::Unplace { id })
            .map(drop)
    };
    assert_eq!(unplace(OUTSIDER, 0).unwrap_err().code, code::UNAUTHORIZED);
    unplace(DEPLOYER, 0).unwrap();
    as_node(&chain, 20, halo::Act::Unplace { id: 1 }).unwrap();
    assert_eq!(placements_on(&chain, 20, None, 10), (vec![], None));
    let unnamed = Op::PlacersOf {
        program: "compute".into(),
        policy: None,
    };
    enacted(&chain, &unnamed).unwrap();
    let unnamed = place(&chain, DEPLOYER, 20, "compute").unwrap_err();
    assert_eq!(unnamed.code, code::UNAUTHORIZED);
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    let named = Op::PlacersOf {
        program: "compute".into(),
        policy: Some(1),
    };
    let by_a_key = chain.submit(as_key(DEPLOYER), PROGRAM, &named);
    assert_eq!(by_a_key.unwrap_err().code, code::UNAUTHORIZED);
    let by_another = chain.submit(Origin::Program("chat".into()), PROGRAM, &named);
    assert_eq!(by_another.unwrap_err().code, code::UNAUTHORIZED);
    chain
        .submit(Origin::Program("compute".into()), PROGRAM, &named)
        .unwrap();
    let listed = placers(&chain, Some("compute".into()), 10);
    assert_eq!(listed[0].program, "egress");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        placers(&chain, None, 1),
        [ProgramPlacers {
            program: "compute".into(),
            policy: 1
        }]
    );
}

#[test]
fn a_refused_place_says_why_the_nodes_computer_cannot_until_it_tells_what_it_can_do_again() {
    let chain = placed();
    hosted(&chain, 20);
    let row = Grants {
        grants: vec![Capability::Process],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("compute", Some(row))).unwrap();
    describe(&chain, 20, vec![Capability::Http, Capability::Lane]).unwrap();
    let lacks = |grant: Capability| {
        let op = Op::Lacks {
            grants: vec![(grant, "its kernel is older than 6.12".into())],
        };
        chain.submit(as_key(20), PROGRAM, &op).map(drop)
    };
    let refused = || place(&chain, DEPLOYER, 20, "compute").unwrap_err().message;
    let why = "its computer says of process: its kernel is older than 6.12";
    assert!(!refused().contains("its computer says"));
    let told = || {
        let asked = Query::Lacks { key: key(20) };
        let Reply::Lacks(told) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Lacks answers each grant with why");
        };
        told
    };
    assert_eq!(told(), Vec::new());
    lacks(Capability::Process).unwrap();
    assert!(refused().contains(why), "{}", refused());
    let reason = "its kernel is older than 6.12".to_owned();
    assert_eq!(told(), [(Capability::Process, reason.clone())]);
    lacks(Capability::Http).unwrap();
    assert_eq!(told(), [(Capability::Http, reason)], "a grant it takes");
    assert!(!refused().contains(why), "{}", refused());
    let stranger = Op::Lacks { grants: Vec::new() };
    let unlisted = chain.submit(as_key(21), PROGRAM, &stranger);
    assert_eq!(unlisted.unwrap_err().code, code::NOT_FOUND);
    describe(&chain, 20, vec![Capability::Http]).unwrap();
    assert!(!refused().contains("its computer says"));
    lacks(Capability::Process).unwrap();
    describe(&chain, 20, vec![Capability::Process]).unwrap();
    place(&chain, DEPLOYER, 20, "compute").unwrap();
}

#[test]
fn a_place_refused_for_a_grant_its_owner_keeps_back_says_how_it_is_allowed_and_then_lands() {
    let chain = placed();
    owned_by(&chain, 20, OPERATOR);
    let row = Grants {
        grants: vec![Capability::Process, Capability::Shell],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("compute", Some(row))).unwrap();
    let refused = place(&chain, OPERATOR_KEY, 20, "compute").unwrap_err();
    let how = "its owner lets it take shell with ChangeAllowed";
    assert!(refused.message.contains(how), "{}", refused.message);
    let allowing = Op::ChangeAllowed {
        node: key(20),
        add: vec![Capability::Shell],
        remove: Vec::new(),
    };
    (chain.submit(as_key(OPERATOR_KEY), PROGRAM, &allowing)).unwrap();
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
}

#[test]
fn a_new_node_takes_the_default_grants_its_owner_need_not_give_and_only_they_place_until_it_attaches()
 {
    let chain = placed();
    owned_by(&chain, 20, OPERATOR);
    let node = listed(&chain, 20).unwrap();
    assert_eq!(
        hosting(&chain, 20),
        Some(Hosting {
            node,
            chain_places: false,
            allowed: a_new_nodes(),
            takes: a_new_nodes(),
        })
    );
    assert_eq!(hosting(&chain, 29), None);
    let refused = place(&chain, DEPLOYER, 20, "compute").unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let ask = format!("Ask account {OPERATOR} to send this op");
    assert!(refused.message.ends_with(&ask), "{refused}");
    let voted = Op::PlaceOn {
        node: key(20),
        program: "compute".into(),
        folder: None,
    };
    assert_eq!(
        enacted(&chain, &voted).unwrap_err().code,
        code::UNAUTHORIZED
    );
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    assert_eq!(placement(&chain, 0).unwrap().by, OPERATOR);
    assert_eq!(terms(&chain, 0), Some(owners_terms(20, OPERATOR)));
    let shared = Terms {
        callers: Some(vec![15, OPERATOR, 15]),
        ..owners_terms(20, OPERATOR)
    };
    rule(&chain, OPERATOR_KEY, 0, Some(shared)).unwrap();
    let callers = terms(&chain, 0).unwrap().callers;
    assert_eq!(callers, Some(vec![15, OPERATOR]));
    let trusted = Terms {
        labels: vec!["trusted".into()],
        ..owners_terms(20, OPERATOR)
    };
    let open = Terms {
        callers: None,
        ..owners_terms(20, OPERATOR)
    };
    let nobody = Terms {
        callers: Some(vec![]),
        ..owners_terms(20, OPERATOR)
    };
    let unreserved = Terms {
        reserved: false,
        ..owners_terms(20, OPERATOR)
    };
    for asked in [
        Some(trusted.clone()),
        Some(open),
        Some(nobody),
        Some(unreserved),
        None,
    ] {
        let refused = rule(&chain, OPERATOR_KEY, 0, asked).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let stand = format!("{:?}, reserved true", owners_terms(20, OPERATOR).labels);
        assert!(refused.message.contains(&stand), "{}", refused.message);
    }
    let by_a_stranger = attach(&chain, DEPLOYER, 20, true).unwrap_err();
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);
    let by_a_stranger = allow(&chain, DEPLOYER, 20, Vec::new()).unwrap_err();
    assert_eq!(by_a_stranger.code, code::UNAUTHORIZED);
    attach(&chain, OPERATOR_KEY, 20, true).unwrap();
    assert!(hosting(&chain, 20).unwrap().chain_places);
    rule(&chain, DEPLOYER, 0, Some(trusted.clone())).unwrap();
    assert_eq!(terms(&chain, 0), Some(trusted.clone()));
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    assert_eq!(terms(&chain, 0), Some(trusted));
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    assert_eq!(
        terms(&chain, 0),
        Some(owners_terms(20, OPERATOR)),
        "detaching takes back the labels the chain ruled"
    );
    let detached = place(&chain, DEPLOYER, 20, "egress").unwrap_err();
    assert_eq!(detached.code, code::UNAUTHORIZED);
    let unplaced = chain.submit(as_key(DEPLOYER), PROGRAM, &Op::Unplace { id: 0 });
    assert_eq!(unplaced.unwrap_err().code, code::UNAUTHORIZED);
    assert!(placement(&chain, 0).is_some());
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &Op::Unplace { id: 0 })
        .unwrap();
    assert_eq!(placement(&chain, 0), None);
}

#[test]
fn a_node_takes_only_what_its_owner_allows_within_its_computer_and_its_owner_narrowing_that_takes_slots_away()
 {
    let chain = placed();
    let terminal = Grants {
        grants: vec![Capability::Process, Capability::Shell],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("terminal", Some(terminal))).unwrap();
    owned_by(&chain, 20, OPERATOR);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    let theirs = allow(&chain, OUTSIDER, 20, vec![Capability::Shell]).unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED);
    let only_adds = r#"to send {"change_allowed":{"#;
    for told in [
        "would take back ",
        "ChangeAllowed",
        only_adds,
        r#""add":["shell"]"#,
    ] {
        assert!(theirs.message.contains(told), "{theirs}");
    }
    let no_shell = place(&chain, OPERATOR_KEY, 20, "terminal").unwrap_err();
    assert_eq!(no_shell.code, code::INVALID_INPUT);
    let with_shell = vec![
        Capability::Workdir,
        Capability::Shell,
        Capability::Process,
        Capability::Shell,
    ];
    allow(&chain, OPERATOR_KEY, 20, with_shell).unwrap();
    let ruled = hosting(&chain, 20).unwrap();
    let sorted = vec![Capability::Process, Capability::Workdir, Capability::Shell];
    assert_eq!((ruled.allowed, ruled.takes), (sorted.clone(), sorted));
    place(&chain, OPERATOR_KEY, 20, "terminal").unwrap();
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    describe(&chain, 20, vec![Capability::Process, Capability::Workdir]).unwrap();
    let ruled = hosting(&chain, 20).unwrap();
    assert_eq!(ruled.takes, vec![Capability::Process, Capability::Workdir]);
    assert_eq!(placement(&chain, 0), None);
    assert!(placement(&chain, 1).is_some());
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    assert!(placement(&chain, 0).is_some());
    let taken = allow(&chain, OPERATOR_KEY, 20, vec![Capability::Process]).unwrap();
    assert_eq!(taken, all_of(&[0, 1]));
    assert_eq!(placements_on(&chain, 20, None, 10), (vec![], None));
}

#[test]
fn a_slot_whose_computer_drops_a_grant_it_needs_is_idle_until_the_computer_offers_it_again() {
    let chain = placed();
    hosted(&chain, 20);
    assert_eq!(machine(&chain, 20), None);
    describe(
        &chain,
        20,
        vec![
            Capability::Workdir,
            Capability::Process,
            Capability::Process,
        ],
    )
    .unwrap();
    assert_eq!(
        machine(&chain, 20),
        Some(vec![Capability::Process, Capability::Workdir])
    );
    let unaccepted = place(&chain, DEPLOYER, 20, "egress").unwrap_err();
    assert_eq!(unaccepted.code, code::INVALID_INPUT);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let shell = Grants {
        grants: vec![Capability::Process, Capability::Shell],
        targets: Vec::new(),
    };
    let refused = enacted(&chain, &granting("compute", Some(shell))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains(&abi::hex(&key(20))),
        "{}",
        refused.message
    );
    assert_eq!(
        enacted(&chain, &granting("compute", None))
            .unwrap_err()
            .code,
        code::WRONG_STATE
    );
    describe(&chain, 20, vec![Capability::Process]).unwrap();
    assert_eq!(machine(&chain, 20), Some(vec![Capability::Process]));
    assert_eq!(placement(&chain, 0), None);
    assert_eq!(placements_on(&chain, 20, None, 10), (vec![], None));
    assert_eq!(slots_of(&chain, "compute", None, 10), (vec![], None));
    let shell = Grants {
        grants: vec![Capability::Process, Capability::Shell],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("compute", Some(shell))).unwrap();
    enacted(&chain, &granting("compute", Some(compute()))).unwrap();
    describe(&chain, 20, founded_grants()).unwrap();
    assert_eq!(placement(&chain, 0).unwrap().program, "compute");
    let unlisted = describe(&chain, 29, vec![]).unwrap_err();
    assert_eq!(unlisted.code, code::NOT_FOUND);
}

#[test]
fn on_an_attached_node_the_placers_rule_a_slots_terms_and_a_second_place_keeps_its_id_and_terms() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let ruled = Terms {
        labels: vec!["trusted".into(), "host=a".into(), "trusted".into()],
        reserved: true,
        callers: Some(vec![66, 15, 66]),
    };
    for by in [OUTSIDER, OPERATOR_KEY] {
        let refused = rule(&chain, by, 0, Some(ruled.clone())).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let by_vote = "to send this op as a vote of the role halo";
        assert!(refused.message.ends_with(by_vote), "{}", refused.message);
    }
    rule(&chain, DEPLOYER, 0, Some(ruled)).unwrap();
    let kept = Terms {
        labels: vec!["host=a".into(), "trusted".into()],
        reserved: true,
        callers: Some(vec![15, 66]),
    };
    assert_eq!(terms(&chain, 0), Some(kept.clone()));
    let unnamed = Terms {
        labels: vec![],
        reserved: true,
        callers: None,
    };
    assert_eq!(
        rule(&chain, DEPLOYER, 0, Some(unnamed)).unwrap_err().code,
        code::INVALID_INPUT
    );
    assert_eq!(
        rule(&chain, DEPLOYER, 7, None).unwrap_err().code,
        code::NOT_FOUND
    );
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(placements_on(&chain, 20, None, 10).0.len(), 1);
    assert_eq!(terms(&chain, 0), Some(kept));
    rule(&chain, DEPLOYER, 0, None).unwrap();
    assert_eq!(terms(&chain, 0), None);
}

fn place_for(chain: &MockChain, by: u8, node: u8, callers: &[u64]) -> Result<(), Error> {
    let op = Op::PlaceFor {
        node: key(node),
        program: "compute".into(),
        callers: Some(callers.to_vec()),
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

#[test]
fn a_slot_placed_for_some_accounts_answers_them_alone_whichever_right_places_it() {
    let chain = placed();
    let owner_and_placer = DEPLOYER;
    registered(&chain, 20);
    attach(&chain, owner_and_placer, 20, true).unwrap();
    hosted(&chain, 21);
    owned_by(&chain, 22, OPERATOR);
    let taken = |callers: &[u64], node: u8| Terms {
        callers: Some(callers.to_vec()),
        ..owners_terms(node, OPERATOR)
    };
    place(&chain, owner_and_placer, 20, "compute").unwrap();
    assert_eq!(terms(&chain, 0), None, "its PlaceOn is the chain's");
    let unplace = Op::Unplace { id: 0 };
    chain
        .submit(as_key(owner_and_placer), PROGRAM, &unplace)
        .unwrap();
    for (id, (by, node)) in [(owner_and_placer, 20), (DEPLOYER, 21), (OPERATOR_KEY, 22)]
        .into_iter()
        .enumerate()
    {
        let id = id as u64 + 1;
        place_for(&chain, by, node, &[66, 40, 66]).unwrap();
        assert_eq!(terms(&chain, id), Some(taken(&[40, 66], node)));
    }
    assert_eq!(open_slot(&chain, "compute"), None);
    place_for(&chain, OPERATOR_KEY, 22, &[15]).unwrap();
    assert_eq!(terms(&chain, 3), Some(taken(&[15], 22)), "the slot stands");
    assert_eq!(placements_on(&chain, 22, None, 10).0.len(), 1);
    let nobody = place_for(&chain, OPERATOR_KEY, 22, &[]).unwrap_err();
    assert_eq!(nobody.code, code::INVALID_INPUT);
    owned_by(&chain, 23, OPERATOR);
    let strange = place_for(&chain, OUTSIDER, 23, &[STRANGER]).unwrap_err();
    assert_eq!(strange.code, code::UNAUTHORIZED);
}

#[test]
fn a_computer_let_back_into_the_network_answers_whom_it_did_unless_ruled_anew_meanwhile() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(terms(&chain, 0), None);
    for _ in 0..2 {
        attach(&chain, OPERATOR_KEY, 20, false).unwrap();
        assert_eq!(terms(&chain, 0), Some(owners_terms(20, OPERATOR)));
    }
    assert_eq!(open_slot(&chain, "compute"), None);
    attach(&chain, OPERATOR_KEY, 20, true).unwrap();
    assert_eq!(terms(&chain, 0), None, "it answers everyone again");
    assert_eq!(open_slot(&chain, "compute"), Some(0));

    let narrow = Terms {
        labels: vec!["gpu".into()],
        reserved: true,
        callers: Some(vec![15]),
    };
    rule(&chain, DEPLOYER, 0, Some(narrow.clone())).unwrap();
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    attach(&chain, OPERATOR_KEY, 20, true).unwrap();
    assert_eq!(terms(&chain, 0), Some(narrow), "and never more than it did");

    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    let friend = Terms {
        callers: Some(vec![15, OPERATOR]),
        ..owners_terms(20, OPERATOR)
    };
    rule(&chain, OPERATOR_KEY, 0, Some(friend.clone())).unwrap();
    attach(&chain, OPERATOR_KEY, 20, true).unwrap();
    assert_eq!(
        terms(&chain, 0),
        Some(friend.clone()),
        "the later word stands"
    );

    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    rule(&chain, OPERATOR_KEY, 0, Some(friend)).unwrap();
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    attach(&chain, OPERATOR_KEY, 20, true).unwrap();
    let alone = Some(owners_terms(20, OPERATOR));
    assert_eq!(terms(&chain, 0), alone, "a friend put out stays out");
}

#[test]
fn a_computer_that_changed_hands_while_off_lets_nobody_of_its_former_owner_back_in() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    owned_by(&chain, 20, STRANGER);
    attach(&chain, OUTSIDER, 20, false).unwrap();
    let theirs = Some(owners_terms(20, STRANGER));
    assert_eq!(terms(&chain, 0), theirs);
    attach(&chain, OUTSIDER, 20, true).unwrap();
    assert_eq!(terms(&chain, 0), theirs);
}

#[test]
fn letting_the_chain_place_on_a_computer_says_what_it_opens_again() {
    let again = describe::field("opens again", describe::Value::text(crate::GIVEN_BACK));
    for attached in [true, false] {
        let node = key(20);
        let said = crate::describe(&Op::Attach { node, attached }).fields;
        assert_eq!(said.contains(&again), attached, "{said:?}");
    }
}

fn open_slot(chain: &MockChain, program: &str) -> Option<PlacementId> {
    let asked = Query::OpenSlot {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::OpenSlot(slot) => slot.map(|slot| slot.id),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_programs_open_slot_is_its_newest_that_takes_everyones_calls_whatever_moves_which_that_is() {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
    }
    assert_eq!(open_slot(&chain, "compute"), None);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(open_slot(&chain, "compute"), Some(0));
    place(&chain, OPERATOR_KEY, 21, "compute").unwrap();
    assert_eq!(terms(&chain, 1), Some(owners_terms(21, OPERATOR)));
    assert_eq!(open_slot(&chain, "compute"), Some(0));
    place(&chain, DEPLOYER, 22, "egress").unwrap();
    assert_eq!(open_slot(&chain, "compute"), Some(0));
    assert_eq!(open_slot(&chain, "egress"), Some(2));
    rule(&chain, DEPLOYER, 1, None).unwrap();
    assert_eq!(open_slot(&chain, "compute"), Some(1));
    let labelled = Terms {
        labels: vec!["host=a".into()],
        ..Terms::default()
    };
    let some_callers = Terms {
        callers: Some(vec![15, 66]),
        ..Terms::default()
    };
    let named_wants_alone = Terms {
        reserved: true,
        ..labelled.clone()
    };
    for narrow in [some_callers, named_wants_alone] {
        rule(&chain, DEPLOYER, 1, Some(narrow)).unwrap();
        assert_eq!(open_slot(&chain, "compute"), Some(0));
        rule(&chain, DEPLOYER, 1, Some(labelled.clone())).unwrap();
        assert_eq!(open_slot(&chain, "compute"), Some(1));
    }
    attach(&chain, OPERATOR_KEY, 21, false).unwrap();
    assert_eq!(open_slot(&chain, "compute"), Some(0));
    let unplace = Op::Unplace { id: 0 };
    chain.submit(as_key(DEPLOYER), PROGRAM, &unplace).unwrap();
    assert_eq!(open_slot(&chain, "compute"), None);
}

#[test]
fn a_slot_its_node_cannot_run_is_still_placed_there_and_still_the_open_one_until_taken_away() {
    let chain = placed();
    for node in [20, 21] {
        hosted(&chain, node);
        place(&chain, DEPLOYER, node, "compute").unwrap();
    }
    let placed_on = |node| {
        let asked = Query::PlacedSlot {
            program: "compute".into(),
            node: key(node),
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::PlacedSlot(slot) => slot.map(|slot| slot.id),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((placed_on(20), placed_on(21)), (Some(0), Some(1)));
    describe(&chain, 21, vec![Capability::Process]).unwrap();
    assert_eq!(placement(&chain, 1), None);
    assert_eq!(placed_on(21), Some(1));
    assert_eq!(open_slot(&chain, "compute"), Some(1));
    let unplace = Op::Unplace { id: 1 };
    chain.submit(as_key(DEPLOYER), PROGRAM, &unplace).unwrap();
    assert_eq!(placed_on(21), None);
    assert_eq!(open_slot(&chain, "compute"), Some(0));
}

#[test]
fn an_upgrade_notes_the_open_slots_kept_before_and_no_open_slot_is_answered_until_it_has() {
    use crate::open_slots::{ALL_NOTED, note_a_page};
    use halo_contract::tables::OPEN_SLOTS;
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
        place(&chain, DEPLOYER, node, "compute").unwrap();
    }
    rule(&chain, DEPLOYER, 2, Some(owners_terms(22, OPERATOR))).unwrap();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    ALL_NOTED.remove(&ctx);
    for id in 0..3 {
        OPEN_SLOTS.remove(&ctx, &("compute".to_owned(), id));
    }
    let next = note_a_page(&ctx, None, 1).unwrap();
    assert!(next.is_some());
    let asked = Query::OpenSlot {
        program: "compute".into(),
    };
    let early: Result<Reply, Error> = chain.query(PROGRAM, &asked);
    assert_eq!(early.unwrap_err().code, code::WRONG_STATE);
    assert_eq!(note_a_page(&ctx, next, 10).unwrap(), None);
    assert_eq!(open_slot(&chain, "compute"), Some(1));
}

#[test]
fn a_grant_a_later_halo_names_is_kept_and_answered_by_its_byte() {
    let chain = placed();
    registered(&chain, 20);
    let told = vec![Capability::Http, Capability::Other(200)];
    describe(&chain, 20, told.clone()).unwrap();
    assert_eq!(machine(&chain, 20), Some(told));
}

#[test]
fn a_node_is_told_its_rows_as_they_were_written_past_what_this_build_reads() {
    let chain = placed();
    registered(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let store = chain.host(PROGRAM);
    let key = (key(20), 0u64);
    let grown = store
        .attempt(|| {
            let ctx = store.exec(MockHost::env(PROGRAM));
            let row = crate::placements::SLOTS.key(&key);
            let mut grown = ctx.get(&row).unwrap();
            grown.extend_from_slice(b"later");
            ctx.set(row, grown.clone());
            Ok::<Vec<u8>, Error>(grown)
        })
        .unwrap();
    let asked = halo::Read::Held {
        node: key.0,
        after: None,
        limit: None,
    };
    let halo::Answer::Held { slots, next } = read(&chain, asked) else {
        panic!("halo answered no held slots");
    };
    assert_eq!(next, None);
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].slot.bytes(), grown);
    assert_eq!(slots[0].slot.read().unwrap().program, "compute");
}

#[test]
fn until_an_upgrade_seeds_it_a_node_listed_before_owners_switched_it_reads_as_before() {
    use crate::placements::CHAIN_PLACES;
    use halo_contract::tables::OWNER_GRANTS;
    let chain = placed();
    owned_by(&chain, 20, OPERATOR);
    let told = vec![
        Capability::Http,
        Capability::Process,
        Capability::Lane,
        Capability::Loopback,
    ];
    describe(&chain, 20, told).unwrap();
    let store = chain.host(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(MockHost::env(PROGRAM));
            OWNER_GRANTS.remove(&ctx, &key(20));
            CHAIN_PLACES.remove(&ctx, &key(20));
            Ok::<(), Error>(())
        })
        .unwrap();
    let before = hosting(&chain, 20).unwrap();
    let as_told = vec![Capability::Http, Capability::Process, Capability::Lane];
    assert!(before.chain_places);
    assert_eq!((&before.allowed, &before.takes), (&as_told, &as_told));
    let ctx = store.exec(MockHost::env(PROGRAM));
    while crate::placements::owners_seeded(&ctx, 1).unwrap() {}
    assert_eq!(hosting(&chain, 20).unwrap(), before);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    let after = hosting(&chain, 20).unwrap();
    assert_eq!((after.allowed, after.takes), (as_told.clone(), as_told));
}

#[test]
fn a_leaving_node_takes_its_slots_terms_and_rulings_with_it_and_a_claim_keeps_them() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    rule(&chain, DEPLOYER, 1, Some(Terms::default())).unwrap();
    asking(&chain, 20, STRANGER);
    claimed(&chain, 20, STRANGER).unwrap();
    assert_eq!(listed(&chain, 20).unwrap().owner, Some(STRANGER));
    assert_eq!(placements_on(&chain, 20, None, 10).0.len(), 2);
    assert!(hosting(&chain, 20).unwrap().chain_places);
    describe(
        &chain,
        20,
        vec![
            Capability::Http,
            Capability::Process,
            Capability::Workdir,
            Capability::Lane,
        ],
    )
    .unwrap();
    assert_eq!(took(&chain, 20, &Op::Leave).unwrap(), all_of(&[0, 1]));
    assert_eq!(listed(&chain, 20), None);
    assert_eq!((placement(&chain, 0), placement(&chain, 1)), (None, None));
    assert_eq!(terms(&chain, 1), None);
    assert_eq!((machine(&chain, 20), hosting(&chain, 20)), (None, None));
    registered(&chain, 20);
    let fresh = hosting(&chain, 20).unwrap();
    assert_eq!((fresh.chain_places, fresh.allowed), (false, a_new_nodes()));
    place(&chain, DEPLOYER, 20, "egress").unwrap();
}

#[test]
fn its_owner_or_the_vote_unlist_a_node_with_its_slots_and_no_one_else_does() {
    let chain = placed();
    hosted(&chain, 20);
    hosted(&chain, 21);
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    rule(&chain, DEPLOYER, 1, Some(Terms::default())).unwrap();
    place(&chain, DEPLOYER, 21, "egress").unwrap();
    let unlist = |node: u8| Op::Unlist { node: key(node) };
    for by in [DEPLOYER, OUTSIDER] {
        let refused = chain.submit(as_key(by), PROGRAM, &unlist(20)).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let ask =
            format!("The validators' vote does it too. Ask account {OPERATOR} to send this op");
        assert!(refused.message.ends_with(&ask), "{refused}");
    }
    assert_eq!(placements_on(&chain, 20, None, 10).0.len(), 2);
    let unlisted = took(&chain, OPERATOR_KEY, &unlist(20)).unwrap();
    assert_eq!(unlisted, all_of(&[0, 1]));
    assert_eq!(listed(&chain, 20), None);
    assert_eq!((placement(&chain, 0), placement(&chain, 1)), (None, None));
    assert_eq!(terms(&chain, 1), None);
    assert_eq!(hosting(&chain, 20), None);
    assert_eq!(owned(&chain, OPERATOR), [key(21)]);
    enacted(&chain, &unlist(21)).unwrap();
    assert_eq!(listed(&chain, 21), None);
    assert_eq!(placement(&chain, 2), None);
    assert!(owned(&chain, OPERATOR).is_empty());
    let unlisted = enacted(&chain, &unlist(21)).unwrap_err();
    assert_eq!(unlisted.code, code::NOT_FOUND);
}

const SEATED: u8 = 2;

fn is_a_member(chain: &MockChain, n: u8) -> bool {
    let asked = valset::Query::Membership { key: key(n) };
    match chain.query(valset::PROGRAM, &asked).unwrap() {
        valset::Reply::Membership(held) => held.is_some(),
        other => panic!("Membership answers Membership, not {other:?}"),
    }
}

fn out(n: u8) -> Op {
    Op::TakeOut { node: key(n) }
}

#[test]
fn a_computer_goes_out_whole_by_its_own_key_its_owner_or_the_vote_member_or_not() {
    let the_vote = Origin::Program(valset::PROGRAM.into());
    for computer in [SEATED, 20] {
        for by in [as_key(computer), as_key(OPERATOR_KEY), the_vote.clone()] {
            let chain = placed();
            hosted(&chain, computer);
            place(&chain, DEPLOYER, computer, "egress").unwrap();
            for another in [DEPLOYER, OUTSIDER] {
                let refused = took(&chain, another, &out(computer)).unwrap_err();
                assert_eq!(refused.code, code::UNAUTHORIZED);
                let ask = format!("Ask account {OPERATOR} to send this op");
                assert!(refused.message.ends_with(&ask), "{refused}");
            }
            assert_eq!(is_a_member(&chain, computer), computer == SEATED);
            let taken = chain.submit(by.clone(), PROGRAM, &out(computer)).unwrap();
            assert_eq!(abi::decode::<Removed>(&taken).unwrap(), all_of(&[0]));
            assert!(!is_a_member(&chain, computer));
            assert_eq!(listed(&chain, computer), None);
            assert_eq!(placement(&chain, 0), None);
            assert!(owned(&chain, OPERATOR).is_empty());
            let again = chain.submit(by, PROGRAM, &out(computer)).unwrap_err();
            assert_eq!(again.code, code::NOT_FOUND);
        }
    }
}

#[test]
fn a_member_halo_does_not_list_goes_out_by_its_key_or_the_vote() {
    let chain = placed();
    let refused = (chain.submit(as_key(OPERATOR_KEY), PROGRAM, &out(SEATED))).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(refused.message.ends_with(ASK_THE_VOTE), "{refused}");
    let unknown = enacted(&chain, &out(9)).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
    assert_eq!(took(&chain, SEATED, &out(SEATED)).unwrap(), all_of(&[]));
    assert!(!is_a_member(&chain, SEATED));
}

const BESIDE_SEATED: u8 = 20;

fn say_beside(chain: &MockChain, by: u8, other: Vec<u8>) -> Result<(), Error> {
    let op = Op::Beside { key: other };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn other_key(chain: &MockChain, n: u8) -> Option<Vec<u8>> {
    match chain
        .query(PROGRAM, &Query::Beside { key: key(n) })
        .unwrap()
    {
        Reply::Beside(other) => other,
        other => panic!("Beside answers Beside, not {other:?}"),
    }
}

fn a_member_and_the_halo_beside_it() -> MockChain {
    let chain = placed();
    hosted(&chain, BESIDE_SEATED);
    place(&chain, DEPLOYER, BESIDE_SEATED, "egress").unwrap();
    say_beside(&chain, SEATED, key(BESIDE_SEATED)).unwrap();
    assert_eq!(other_key(&chain, SEATED), None);
    say_beside(&chain, BESIDE_SEATED, key(SEATED)).unwrap();
    assert_eq!(other_key(&chain, SEATED), Some(key(BESIDE_SEATED)));
    assert_eq!(other_key(&chain, BESIDE_SEATED), Some(key(SEATED)));
    chain
}

#[test]
fn a_computer_with_two_keys_goes_out_whole_by_one_op_that_names_either() {
    let the_vote = Origin::Program(valset::PROGRAM.into());
    for named in [SEATED, BESIDE_SEATED] {
        let by_each = [SEATED, BESIDE_SEATED, OPERATOR_KEY].map(as_key);
        for by in by_each.into_iter().chain([the_vote.clone()]) {
            let chain = a_member_and_the_halo_beside_it();
            for another in [DEPLOYER, OUTSIDER] {
                let refused = took(&chain, another, &out(named)).unwrap_err();
                assert_eq!(refused.code, code::UNAUTHORIZED);
            }
            let taken = chain.submit(by, PROGRAM, &out(named)).unwrap();
            assert_eq!(abi::decode::<Removed>(&taken).unwrap(), all_of(&[0]));
            assert!(!is_a_member(&chain, SEATED));
            assert_eq!(listed(&chain, BESIDE_SEATED), None);
            assert_eq!(placement(&chain, 0), None);
            assert_eq!(other_key(&chain, SEATED), None);
            assert_eq!(other_key(&chain, BESIDE_SEATED), None);
        }
    }
}

#[test]
fn a_vote_cast_in_valset_takes_out_the_member_and_the_halo_beside_it() {
    let chain = a_member_and_the_halo_beside_it();
    pass(&chain, &out(BESIDE_SEATED));
    assert!(!is_a_member(&chain, SEATED));
    assert_eq!(listed(&chain, BESIDE_SEATED), None);
    assert_eq!(placement(&chain, 0), None);
}

#[test]
fn a_key_only_one_side_names_is_another_computer_and_stays() {
    let chain = placed();
    hosted(&chain, BESIDE_SEATED);
    say_beside(&chain, BESIDE_SEATED, key(SEATED)).unwrap();
    let another = took(&chain, OPERATOR_KEY, &out(SEATED)).unwrap_err();
    assert_eq!(another.code, code::UNAUTHORIZED);
    took(&chain, OPERATOR_KEY, &out(BESIDE_SEATED)).unwrap();
    assert_eq!(listed(&chain, BESIDE_SEATED), None);
    assert!(is_a_member(&chain, SEATED));
}

#[test]
fn a_key_of_this_network_names_one_other_key_and_its_last_word_stands() {
    let chain = a_member_and_the_halo_beside_it();
    let stranger = say_beside(&chain, 9, key(SEATED)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    for other in [key(SEATED), vec![7; 31]] {
        let refused = say_beside(&chain, SEATED, other).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(other_key(&chain, SEATED), Some(key(BESIDE_SEATED)));
    hosted(&chain, 21);
    say_beside(&chain, SEATED, key(21)).unwrap();
    assert_eq!(other_key(&chain, BESIDE_SEATED), None);
    say_beside(&chain, 21, key(SEATED)).unwrap();
    assert_eq!(other_key(&chain, SEATED), Some(key(21)));
}

#[test]
fn a_halo_that_only_stops_being_lent_leaves_the_member_and_ends_the_pair() {
    let chain = a_member_and_the_halo_beside_it();
    took(&chain, BESIDE_SEATED, &Op::Leave).unwrap();
    assert!(is_a_member(&chain, SEATED));
    registered(&chain, BESIDE_SEATED);
    assert_eq!(other_key(&chain, SEATED), None);
}

#[test]
fn what_valset_refuses_refuses_the_whole_and_the_computer_keeps_all_it_had() {
    let chain = a_member_and_the_halo_beside_it();
    enacted(&chain, &out(1)).unwrap();
    for by in [SEATED, OPERATOR_KEY] {
        for named in [SEATED, BESIDE_SEATED] {
            let last = took(&chain, by, &out(named)).unwrap_err();
            assert_eq!(last.code, code::WRONG_STATE);
            assert!(is_a_member(&chain, SEATED));
            assert!(listed(&chain, BESIDE_SEATED).is_some());
            assert!(placement(&chain, 0).is_some());
            assert_eq!(other_key(&chain, SEATED), Some(key(BESIDE_SEATED)));
        }
    }
}

#[test]
fn a_computer_with_more_slots_than_a_page_goes_out_by_one_op_whose_rest_halo_books_itself() {
    let mut chain = placed();
    chain.seat::<Scheduler>(scheduler_contract::PROGRAM);
    hosted(&chain, BESIDE_SEATED);
    say_beside(&chain, SEATED, key(BESIDE_SEATED)).unwrap();
    say_beside(&chain, BESIDE_SEATED, key(SEATED)).unwrap();
    for n in 0..=MAX_PAGE {
        let program = format!("acme/p{n}");
        let row = Grants {
            grants: vec![Capability::Lane],
            targets: Vec::new(),
        };
        enacted(&chain, &granting(&program, Some(row))).unwrap();
        place(&chain, OPERATOR_KEY, BESIDE_SEATED, &program).unwrap();
    }
    let first = took(&chain, SEATED, &out(SEATED)).unwrap();
    assert_eq!((first.slots.len(), first.more), (MAX_PAGE as usize, true));
    assert!(!is_a_member(&chain, SEATED));
    assert!(listed(&chain, BESIDE_SEATED).is_some());
    let next = scheduler_contract::Op::Schedule {
        height: chain.env(PROGRAM).height + 1,
        target: PROGRAM.into(),
        payload: abi::encode(&out(BESIDE_SEATED)),
    };
    assert!(BOOKED.with_borrow(|booked| booked.contains(&next)));
    let halo_itself = || {
        let halo = Origin::Program(PROGRAM.into());
        chain.submit(halo, PROGRAM, &out(BESIDE_SEATED))
    };
    halo_itself().unwrap();
    assert_eq!(listed(&chain, BESIDE_SEATED), None);
    halo_itself().expect("a page that finds it gone already has nothing to do");
}

#[test]
fn an_owner_nobody_signs_for_is_not_sent_to_be_asked_and_the_votes_way_stands() {
    let chain = placed();
    hosted(&chain, 20);
    chain.profile(Profile {
        number: OPERATOR,
        name: "speech".into(),
        kind: Kind::System("speech".into()),
    });
    let nobody =
        format!("Nobody signs for account {OPERATOR} here: it is the program speech's own");
    let refused = |op: &Op| {
        let refused = chain.submit(as_key(OUTSIDER), PROGRAM, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        refused.message
    };
    let placing = Op::PlaceOn {
        node: key(20),
        program: "compute".into(),
        folder: None,
    };
    let unplaced = refused(&placing);
    assert!(unplaced.contains(&nobody), "{unplaced}");
    assert!(unplaced.ends_with(ASK_THE_VOTE), "{unplaced}");
    let unlisted = refused(&Op::Unlist { node: key(20) });
    let ways = format!("{nobody}. The validators' vote does it too. {ASK_THE_VOTE}");
    assert!(unlisted.ends_with(&ways), "{unlisted}");
    let allowing = Op::Allow {
        node: key(20),
        grants: Vec::new(),
    };
    for op in [allowing, Op::Claim { node: key(20) }] {
        let refused = refused(&op);
        assert!(refused.ends_with(&nobody), "{refused}");
    }
}

#[test]
fn a_place_that_works_for_everyone_is_asked_of_the_vote_and_a_shell_of_the_computers_owner() {
    let chain = placed();
    hosted(&chain, 20);
    let shell = Grants {
        grants: vec![Capability::Shell],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("egress", Some(shell))).unwrap();
    let refused = |program: &str| {
        let refused = place(&chain, OUTSIDER, 20, program).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        refused.message
    };
    let the_owner = format!("Ask account {OPERATOR} to send this op");
    let builds = refused("compute");
    let alone = format!("takes the owner's calls alone, and is asked for so: {the_owner}. ");
    assert!(builds.contains(&alone), "{builds}");
    let everyone = format!("takes everyone's, and is asked for so: {ASK_THE_VOTE}");
    assert!(builds.ends_with(&everyone), "{builds}");
    let commands = refused("egress");
    assert!(commands.ends_with(&the_owner), "{commands}");
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    let not_the_chains = refused("compute");
    assert!(not_the_chains.ends_with(&the_owner), "{not_the_chains}");
}

fn owned(chain: &MockChain, owner: u64) -> Vec<Vec<u8>> {
    let asked = Query::NodesOf {
        owner,
        after: None,
        limit: Some(10),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Nodes { nodes, .. } => nodes.into_iter().map(|node| node.key).collect(),
        other => panic!("{other:?}"),
    }
}

fn old(
    id: PlacementId,
    node: u8,
    program: &str,
    code: [u8; 32],
    grants: Vec<Capability>,
) -> Placement {
    Placement {
        id,
        node: key(node),
        program: program.into(),
        code: abi::BlobId::Sha256(code),
        grants,
        folder: (program == "egress").then(|| "vps1".into()),
        by: 2,
        since: 7,
    }
}

fn kept_old(chain: &MockChain, placed: Placement) {
    use crate::placements::{NODE_OF, PLACED, PLACED_AS};
    let store = chain.host(PROGRAM);
    let env = MockHost::env(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(env);
            let (node, program) = (placed.node.clone(), placed.program.clone());
            NODE_OF.put(&ctx, &placed.id, &node);
            PLACED_AS.put(&ctx, &(node.clone(), program), &placed.id);
            PLACED.put(&ctx, &(node, placed.id), &placed);
            Ok::<(), Error>(())
        })
        .unwrap();
}

#[test]
fn an_upgrade_takes_away_each_placement_kept_in_the_shape_before_slots_then_drops_the_approved_codes()
 {
    use crate::placements::{CODES, GRANTS_COPIED_KEY};
    let chain = placed();
    for node in [20, 21] {
        hosted(&chain, node);
    }
    place(&chain, DEPLOYER, 20, "model").unwrap();
    kept_old(
        &chain,
        old(4, 20, "egress", [1; 32], vec![Capability::Http]),
    );
    kept_old(
        &chain,
        old(5, 21, "model", [1; 32], vec![Capability::Submit]),
    );
    let copied: ::store::Item<String> = ::store::Item::new(GRANTS_COPIED_KEY);
    let store = chain.host(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(MockHost::env(PROGRAM));
            let approved = abi::role::halo::Code {
                code: founded_code(),
                len: 900,
                grants: founded_grants(),
            };
            CODES.put(&ctx, &"compute".to_owned(), &approved);
            copied.put(&ctx, &"compute".to_owned());
            Ok::<(), Error>(())
        })
        .unwrap();
    let left = || {
        store
            .attempt(|| {
                let ctx = store.exec(MockHost::env(PROGRAM));
                let code = CODES.get(&ctx, &"compute".to_owned())?;
                Ok::<_, Error>((code.is_some(), copied.get(&ctx)?.is_some()))
            })
            .unwrap()
    };
    let ids = |node| -> Vec<PlacementId> {
        let (on, _) = placements_on(&chain, node, None, 10);
        on.iter().map(|placement| placement.id).collect()
    };
    assert_eq!((ids(20), ids(21)), (vec![0], vec![]));
    let ctx = store.exec(MockHost::env(PROGRAM));
    let next = crate::placements::unslotted_taken_away(&ctx, None, 1).unwrap();
    assert_eq!((terms(&chain, 4), left()), (None, (true, true)));
    let next = crate::placements::unslotted_taken_away(&ctx, next, 10).unwrap();
    assert!(next.is_none());
    assert_eq!(left(), (true, true));
    assert!(
        crate::placements::codes_dropped(&ctx, None, 10)
            .unwrap()
            .is_none()
    );
    assert_eq!(left(), (false, false));
    assert_eq!(
        (placement(&chain, 4), placement(&chain, 5), terms(&chain, 4)),
        (None, None, None)
    );
    assert_eq!((ids(20), ids(21)), (vec![0], vec![]));
}

#[test]
fn each_listed_nodes_halo_says_what_it_runs_and_the_row_leaves_with_the_node() {
    let chain = placed();
    hosted(&chain, 20);
    hosted(&chain, 21);
    let told = |commit: u8, core| {
        Open::of(&Runs {
            commit: Some(abi::BlobId::Sha1([commit; 20])),
            core,
            protocol: 3,
            leaves: Later(None),
            went_back: Later(None),
            starts_again: Later(false),
        })
    };
    let own = told(2, None);
    let voted = told(3, Some(abi::BlobId::Sha256([7; 32])));
    as_node(&chain, 20, halo::Act::Runs(told(1, None))).unwrap();
    as_node(&chain, 20, halo::Act::Runs(own.clone())).unwrap();
    as_node(&chain, 21, halo::Act::Runs(voted.clone())).unwrap();
    assert!(as_node(&chain, 29, halo::Act::Runs(own.clone())).is_err());
    let garbled = halo::Act::Runs(Open::carried(vec![9]));
    assert!(as_node(&chain, 20, garbled).is_err());
    let mut too_long = own.clone().into_bytes();
    too_long.resize(Runs::BYTES + 1, 1);
    let too_long = halo::Act::Runs(Open::carried(too_long));
    assert!(as_node(&chain, 20, too_long).is_err());
    let page = |after, limit| match chain
        .query(PROGRAM, &Query::Running { after, limit })
        .unwrap()
    {
        Reply::Running { running, next, .. } => (running, next),
        other => panic!("Running answers Running, not {other:?}"),
    };
    let first = Running {
        node: key(20),
        runs: own.clone(),
    };
    let second = Running {
        node: key(21),
        runs: voted,
    };
    assert_eq!(page(None, Some(1)), (vec![first], Some(key(20))));
    assert_eq!(page(Some(key(20)), None), (vec![second.clone()], None));
    let asked = halo::Read::Runs { key: key(20) };
    assert_eq!(read(&chain, asked), halo::Answer::Runs(Some(own)));
    chain.submit(as_key(20), PROGRAM, &Op::Leave).unwrap();
    assert_eq!(page(None, None), (vec![second], None));
}

#[test]
fn a_node_registers_describes_reads_its_slots_and_unplaces_through_the_carrier() {
    let chain = placed();
    let register = halo::Act::Register { owner: PLACER };
    as_node(&chain, 3, register).unwrap();
    assert_eq!(
        read(&chain, halo::Read::Node { key: key(3) }),
        halo::Answer::Node(Some(halo::Listed {
            owner: None,
            asks: Some(PLACER)
        }))
    );
    let unclaimed = place(&chain, DEPLOYER, 3, "compute").unwrap_err();
    assert_eq!(unclaimed.code, code::UNAUTHORIZED);
    claimed(&chain, 3, PLACER).unwrap();
    describe(&chain, 3, Capability::ALL.to_vec()).unwrap();
    place(&chain, DEPLOYER, 3, "compute").unwrap();
    assert_eq!(terms(&chain, 0), Some(owners_terms(3, PLACER)));
    let slots = |after| {
        let asked = halo::Read::Slots {
            node: key(3),
            after,
            limit: Some(1),
        };
        match read(&chain, asked) {
            halo::Answer::Slots { slots, next } => (slots, next),
            other => panic!("Slots answers Slots, not {other:?}"),
        }
    };
    let (first, next) = slots(None);
    assert_eq!(next, None);
    assert_eq!(
        (first[0].slot.id, first[0].slot.program.as_str()),
        (0, "compute")
    );
    as_node(&chain, 3, halo::Act::Unplace { id: 0 }).unwrap();
    assert!(slots(None).0.is_empty());
}

#[test]
fn terms_take_a_want_whose_labels_they_carry_a_reserved_one_only_a_want_naming_some_and_their_callers_alone()
 {
    let labels = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    let open = Terms {
        labels: labels(&["host=a", "gpu"]),
        reserved: false,
        callers: None,
    };
    let reserved = Terms {
        labels: labels(&["host=a"]),
        reserved: true,
        callers: None,
    };
    let called = Terms {
        labels: Vec::new(),
        reserved: false,
        callers: Some(vec![21]),
    };
    assert!(open.takes(&[], Some(7)));
    assert!(open.takes(&labels(&["gpu"]), None));
    assert!(!open.takes(&labels(&["host=b"]), Some(7)));
    assert!(!reserved.takes(&[], Some(7)));
    assert!(reserved.takes(&labels(&["host=a"]), Some(7)));
    assert!(called.takes(&[], Some(21)));
    assert!(!called.takes(&[], Some(7)));
    assert!(!called.takes(&[], None));
    assert!(Terms::default().takes(&[], None));
    assert!(!Terms::default().takes(&labels(&["host=a"]), None));
    let owners = owners_terms(3, PLACER);
    let node = labels(&[owners.labels[0].as_str()]);
    assert!(owners.takes(&node, Some(PLACER)));
    assert!(!owners.takes(&[], Some(PLACER)));
    assert!(!owners.takes(&node, Some(7)));
    let trusted_there = labels(&[owners.labels[0].as_str(), "trusted"]);
    assert!(!owners.takes(&trusted_there, Some(PLACER)));
}

fn optional(chain: &MockChain, program: &str) -> Vec<Capability> {
    let asked = Query::Optional {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Optional(grants) => grants,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_optional_grant_is_handed_only_where_the_owner_allows_and_the_computer_names_it_and_dropping_it_keeps_the_slot()
 {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
    }
    let named = vec![Capability::Http, Capability::Lane, Capability::Screen];
    describe(&chain, 20, named.clone()).unwrap();
    describe(&chain, 21, vec![Capability::Http, Capability::Lane]).unwrap();
    describe(&chain, 22, named.clone()).unwrap();
    allow(&chain, OPERATOR_KEY, 20, named).unwrap();
    let offered = Op::Optional {
        program: "egress".into(),
        grants: vec![Capability::Screen, Capability::Input, Capability::Screen],
    };
    let stranger = chain
        .submit(as_key(OUTSIDER), PROGRAM, &offered)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    enacted(&chain, &offered).unwrap();
    assert_eq!(
        optional(&chain, "egress"),
        vec![Capability::Screen, Capability::Input]
    );
    for node in [20, 21, 22] {
        place(&chain, DEPLOYER, node, "egress").unwrap();
    }
    let own = vec![Capability::Http, Capability::Lane];
    let with_screen = vec![Capability::Http, Capability::Lane, Capability::Screen];
    assert_eq!(placement(&chain, 0).unwrap().grants, with_screen);
    assert_eq!(placement(&chain, 1).unwrap().grants, own);
    assert_eq!(placement(&chain, 2).unwrap().grants, own);
    describe(&chain, 20, own.clone()).unwrap();
    assert_eq!(placement(&chain, 0).unwrap().grants, own);
    let cleared = Op::Optional {
        program: "egress".into(),
        grants: Vec::new(),
    };
    enacted(&chain, &cleared).unwrap();
    assert_eq!(optional(&chain, "egress"), Vec::new());
}

fn offered_loopback(chain: &MockChain, program: &str) -> Result<(), Error> {
    let offered = Op::ChangeOptional {
        program: program.into(),
        add: vec![Capability::Loopback],
        remove: Vec::new(),
    };
    enacted(chain, &offered)
}

fn egress_with_loopback() -> Vec<Capability> {
    vec![Capability::Http, Capability::Lane, Capability::Loopback]
}

#[test]
fn a_program_has_loopback_only_where_the_computers_owner_allows_it_and_placed_the_program() {
    let chain = placed();
    let own = vec![Capability::Http, Capability::Lane];
    hosted(&chain, 20);
    hosted(&chain, 21);
    describe(&chain, 20, own.clone()).unwrap();
    describe(&chain, 21, egress_with_loopback()).unwrap();
    assert_eq!(hosting(&chain, 21).unwrap().takes, own);
    offered_loopback(&chain, "egress").unwrap();
    allow(&chain, OPERATOR_KEY, 20, egress_with_loopback()).unwrap();
    let voted = Op::PlaceOn {
        node: key(20),
        program: "egress".into(),
        folder: None,
    };
    for refused in [
        place(&chain, DEPLOYER, 20, "egress"),
        enacted(&chain, &voted),
    ] {
        let refused = refused.unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let ask = format!("Ask account {OPERATOR} to send this op");
        assert!(refused.message.ends_with(&ask), "{refused}");
    }
    place(&chain, DEPLOYER, 21, "egress").unwrap();
    assert_eq!(placement(&chain, 0).unwrap().grants, own);
    place(&chain, OPERATOR_KEY, 20, "egress").unwrap();
    assert_eq!(
        placement(&chain, 1).unwrap().grants,
        own,
        "the computer has not told that it can"
    );
    describe(&chain, 20, egress_with_loopback()).unwrap();
    assert_eq!(placement(&chain, 1).unwrap().grants, egress_with_loopback());
    allow(&chain, OPERATOR_KEY, 20, own.clone()).unwrap();
    assert_eq!(placement(&chain, 1).unwrap().grants, own);
}

#[test]
fn no_grants_row_names_loopback_neither_by_a_vote_nor_at_a_founding() {
    let chain = placed();
    let before = grants_of(&chain, "egress");
    let needing = Grants {
        grants: egress_with_loopback(),
        targets: Vec::new(),
    };
    let refused = enacted(&chain, &granting("egress", Some(needing.clone()))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("ChangeOptional"), "{refused}");
    assert_eq!(grants_of(&chain, "egress"), before);
    let mut founded = MockChain::default();
    founded.seat::<Halo>(PROGRAM);
    let genesis = Genesis {
        lanes: Vec::new(),
        grants: vec![("egress".into(), needing)],
        optional: Vec::new(),
        for_owners: Vec::new(),
    };
    let refused = founded.init(PROGRAM, &genesis).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

fn compute_with_loopback() -> Vec<Capability> {
    [founded_grants(), vec![Capability::Loopback]].concat()
}

#[test]
fn a_vote_that_offers_loopback_takes_away_what_the_chain_placed_where_an_owner_allows_it() {
    let (chain, once) = hosting_a_hearer();
    describe(&chain, 20, compute_with_loopback()).unwrap();
    allow(&chain, OPERATOR_KEY, 20, compute_with_loopback()).unwrap();
    hosted(&chain, 21);
    place(&chain, DEPLOYER, 21, "compute").unwrap();
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    told(&chain);
    offered_loopback(&chain, "compute").unwrap();
    assert_eq!(told(&chain), [once]);
    assert_eq!(placement(&chain, 0), None);
    let elsewhere = placement(&chain, 2).unwrap();
    assert_eq!(
        (elsewhere.node, elsewhere.grants),
        (key(21), founded_grants())
    );
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    assert_eq!(
        placement(&chain, 3).unwrap().grants,
        compute_with_loopback()
    );
    let taken_back = Op::ChangeOptional {
        program: "compute".into(),
        add: Vec::new(),
        remove: vec![Capability::Loopback],
    };
    enacted(&chain, &taken_back).unwrap();
    offered_loopback(&chain, "compute").unwrap();
    assert_eq!(
        placement(&chain, 3).unwrap().grants,
        compute_with_loopback()
    );
}

#[test]
fn an_owner_who_allows_loopback_gives_it_to_no_program_somebody_else_placed_and_it_goes_with_them()
{
    let (chain, once) = hosting_a_hearer();
    offered_loopback(&chain, "compute").unwrap();
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    assert!(told(&chain).is_empty());
    let allowed = Op::ChangeAllowed {
        node: key(20),
        add: vec![Capability::Loopback],
        remove: Vec::new(),
    };
    let taken = took(&chain, OPERATOR_KEY, &allowed).unwrap();
    assert_eq!(taken, all_of(&[0]));
    assert_eq!(told(&chain), std::slice::from_ref(&once));
    assert!(placement(&chain, 1).is_some());
    place(&chain, OPERATOR_KEY, 20, "compute").unwrap();
    assert_eq!(
        placement(&chain, 2).unwrap().grants,
        compute_with_loopback()
    );
    assert!(told(&chain).is_empty());
    owned_by(&chain, 20, STRANGER);
    assert_eq!(placement(&chain, 2).unwrap().grants, founded_grants());
    assert_eq!(told(&chain), [once]);
}

fn grants_of(chain: &MockChain, program: &str) -> Option<Grants> {
    let asked = Query::Grants {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Grants(row) => row,
        other => panic!("{other:?}"),
    }
}

pub(super) fn granting(program: &str, grants: Option<Grants>) -> Op {
    Op::Grants {
        program: program.into(),
        grants,
    }
}

#[test]
fn grants_rows_page_in_program_order_after_next() {
    let chain = placed();
    let page = |after: Option<String>| {
        let asked = Query::GrantsOf {
            after,
            limit: Some(2),
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::GrantsOf { grants, next, .. } => (grants, next),
            other => panic!("{other:?}"),
        }
    };
    let (first, next) = page(None);
    let programs: Vec<&str> = first.iter().map(|row| row.program.as_str()).collect();
    assert_eq!(
        (programs, next.as_deref()),
        (vec!["compute", "egress"], Some("egress"))
    );
    assert_eq!(Some(first[0].grants.clone()), grants_of(&chain, "compute"));
    let (rest, last) = page(next);
    let programs: Vec<&str> = rest.iter().map(|row| row.program.as_str()).collect();
    assert_eq!((programs, last), (vec!["model"], None));
}

#[test]
fn the_vote_alone_sets_a_programs_grants_row_and_keeps_it_while_the_program_runs() {
    let chain = placed();
    let row = Grants {
        grants: vec![Capability::Submit, Capability::Process, Capability::Submit],
        targets: vec!["identity".into(), "blobs".into()],
    };
    let refused = chain
        .submit(
            as_key(OUTSIDER),
            PROGRAM,
            &granting("compute", Some(row.clone())),
        )
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let founded = Grants {
        grants: founded_grants(),
        targets: Vec::new(),
    };
    assert_eq!(grants_of(&chain, "compute"), Some(founded));
    enacted(&chain, &granting("compute", Some(row))).unwrap();
    let kept = Grants {
        grants: vec![Capability::Process, Capability::Submit],
        targets: vec!["blobs".into(), "identity".into()],
    };
    assert_eq!(grants_of(&chain, "compute"), Some(kept));
    registered(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let running = enacted(&chain, &granting("compute", None)).unwrap_err();
    assert_eq!(running.code, code::WRONG_STATE);
    assert!(grants_of(&chain, "compute").is_some());
}

#[test]
fn a_node_is_answered_its_slots_each_with_its_programs_grants_row() {
    let chain = placed();
    registered(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    let row = Grants {
        grants: vec![Capability::Process],
        targets: vec!["blobs".into()],
    };
    enacted(&chain, &granting("compute", Some(row.clone()))).unwrap();
    let asked = halo::Read::Slots {
        node: key(20),
        after: None,
        limit: None,
    };
    let halo::Answer::Slots { slots, next } = read(&chain, asked) else {
        panic!("halo answered no slots");
    };
    assert_eq!(next, None);
    let answered: Vec<(&str, &Grants)> = (slots.iter())
        .map(|granted| (granted.slot.program.as_str(), &granted.grants))
        .collect();
    let egress = Grants {
        grants: vec![Capability::Http, Capability::Lane],
        targets: Vec::new(),
    };
    assert_eq!(answered, [("compute", &row), ("egress", &egress)]);
}

#[test]
fn a_slot_whose_program_left_the_roster_is_still_ruled_and_unplaced() {
    let chain = placed();
    hosted(&chain, 20);
    let row = Grants {
        grants: vec![Capability::Process],
        targets: Vec::new(),
    };
    enacted(&chain, &granting(UNROSTERED, Some(row))).unwrap();
    let unrostered = Op::PlaceOn {
        node: key(20),
        program: UNROSTERED.into(),
        folder: None,
    };
    enacted(&chain, &unrostered).unwrap();
    assert_eq!(placement(&chain, 0), None);
    let ruled = Terms {
        labels: vec!["trusted".into()],
        reserved: false,
        callers: None,
    };
    let rule_it = Op::Terms {
        id: 0,
        terms: Some(ruled.clone()),
    };
    enacted(&chain, &rule_it).unwrap();
    assert_eq!(terms(&chain, 0), Some(ruled));
    as_node(&chain, 20, halo::Act::Unplace { id: 0 }).unwrap();
    enacted(&chain, &unrostered).unwrap();
    enacted(&chain, &Op::Unplace { id: 1 }).unwrap();
    assert_eq!(placements_on(&chain, 20, None, 10), (vec![], None));
    enacted(&chain, &granting(UNROSTERED, None)).unwrap();
}

fn renaming(chain: &MockChain, from: &str, to: &str) -> Result<(), Error> {
    let store = chain.host(PROGRAM);
    let env = MockHost::env(PROGRAM);
    store.attempt(|| Halo::renamed(&store.exec(env), from, to))
}

const RENAMED: &str = "ducktape-industries/compute";

#[test]
fn a_rename_moves_a_programs_rows_to_its_new_id_and_each_slot_keeps_its_folder() {
    let chain = placed();
    hosted(&chain, 20);
    hosted(&chain, 21);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let named = Op::PlaceOn {
        node: key(21),
        program: "compute".into(),
        folder: Some("vps1".into()),
    };
    chain.submit(as_key(DEPLOYER), PROGRAM, &named).unwrap();
    let held = grants_of(&chain, "compute");
    renaming(&chain, "compute", RENAMED).unwrap();
    assert_eq!(grants_of(&chain, "compute"), None);
    assert_eq!(grants_of(&chain, RENAMED), held);
    let slots = [0, 1].map(|id| {
        let moved = placement(&chain, id).unwrap();
        (moved.program, moved.folder)
    });
    let ran_in = |folder: &str| (RENAMED.to_owned(), Some(folder.to_owned()));
    assert_eq!(slots, [ran_in("compute"), ran_in("vps1")]);
    let named_placers: Vec<String> = (placers(&chain, None, 10).into_iter())
        .map(|placers| placers.program)
        .collect();
    assert!(named_placers.contains(&RENAMED.to_owned()));
    assert!(!named_placers.contains(&"compute".to_owned()));
    place(&chain, DEPLOYER, 20, RENAMED).unwrap();
    assert_eq!(placement(&chain, 0).unwrap().program, RENAMED);
    assert_eq!(placement(&chain, 2), None);
}

#[test]
fn a_rename_moves_a_page_of_slots_a_block_and_answers_the_rest_under_the_new_id_meanwhile() {
    let chain = placed();
    let first = 20;
    let nodes = u8::try_from(MAX_PAGE).unwrap() + 1;
    let hosts = first..first + nodes;
    for node in hosts.clone() {
        hosted(&chain, node);
        place(&chain, DEPLOYER, node, "compute").unwrap();
    }
    chain.host(PROGRAM).take_emissions();
    renaming(&chain, "compute", RENAMED).unwrap();
    let unmoved = |chain: &MockChain| {
        let slots = (0..u64::from(nodes)).map(|id| placement(chain, id).unwrap().program);
        slots.filter(|program| program == "compute").count()
    };
    let of_every_node = |chain: &MockChain| {
        let (mut slots, next) = slots_of(chain, RENAMED, None, MAX_PAGE);
        slots.extend(slots_of(chain, RENAMED, next, MAX_PAGE).0);
        slots.into_iter().map(|(node, _)| node).collect::<Vec<_>>()
    };
    let every: Vec<Vec<u8>> = hosts.map(key).collect();
    assert_eq!(unmoved(&chain), 1);
    assert_eq!(of_every_node(&chain), every);
    let newest = Some(u64::from(nodes) - 1);
    assert_eq!(open_slot(&chain, RENAMED), newest);
    let booked = chain.host(PROGRAM).take_emissions();
    let rest = Op::Follow {
        program: RENAMED.into(),
    };
    let next: scheduler_contract::Op = abi::decode(&booked[0].payload).unwrap();
    let scheduler_contract::Op::Schedule { payload, .. } = next else {
        panic!("{next:?}")
    };
    assert_eq!(payload, abi::encode(&rest));
    let again = renaming(&chain, RENAMED, "ducktape-industries/runs").unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE, "a slot is still to move");
    chain.submit(as_key(OUTSIDER), PROGRAM, &rest).unwrap();
    assert_eq!(unmoved(&chain), 0);
    assert_eq!(of_every_node(&chain), every);
    assert_eq!(open_slot(&chain, RENAMED), newest);
    assert_eq!(open_slot(&chain, "compute"), None);
    assert_eq!(grants_of(&chain, "compute"), None);
}

#[test]
fn a_rename_onto_rows_halo_keeps_is_refused_and_one_of_nothing_kept_is_a_no_op() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let refused = renaming(&chain, "compute", "egress").unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    assert_eq!(placement(&chain, 0).unwrap().program, "compute");
    renaming(&chain, "chat", "ducktape-industries/chat").unwrap();
    assert_eq!(grants_of(&chain, "ducktape-industries/chat"), None);
    assert!(grants_of(&chain, "compute").is_some());
}

const LOST: u8 = 13;

fn compute() -> Grants {
    Grants {
        grants: founded_grants(),
        targets: Vec::new(),
    }
}

fn hears(chain: &MockChain, by: Origin, lost: u8) -> Result<(), Error> {
    chain.submit(by, PROGRAM, &Op::Hears { lost }).map(drop)
}

type Told = (u64, String, u8, Vec<u8>, u64);

fn told(chain: &MockChain) -> Vec<Told> {
    let by_the_node = chain.host(PROGRAM).take_emissions().into_iter();
    let by_the_node = by_the_node.map(|sent| abi::decode(&sent.payload).unwrap());
    let booked = BOOKED.with_borrow_mut(std::mem::take);
    let read = |op| {
        let scheduler_contract::Op::Schedule {
            height,
            target,
            payload,
        } = op
        else {
            panic!("halo books, and asks the scheduler nothing else")
        };
        let (tag, fields) = payload.split_first().unwrap();
        let (node, limit) = abi::decode(fields).unwrap();
        (height, target.to_string(), *tag, node, limit)
    };
    booked.into_iter().chain(by_the_node).map(read).collect()
}

fn hosting_a_hearer() -> (MockChain, Told) {
    let mut chain = placed();
    chain.seat::<Scheduler>(scheduler_contract::PROGRAM);
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    hears(&chain, Origin::Program("compute".into()), LOST).unwrap();
    let limit = u64::from(crate::MAX_PAGE);
    let next = chain.env(PROGRAM).height + 1;
    let once = (next, "compute".to_owned(), LOST, key(20), limit);
    assert!(told(&chain).is_empty());
    (chain, once)
}

#[test]
fn a_program_that_named_its_op_hears_each_node_that_stops_running_it_whichever_op_took_its_slot() {
    let takes: [fn(&MockChain); 5] = [
        |chain| {
            let unplace = Op::Unplace { id: 0 };
            chain
                .submit(as_key(DEPLOYER), PROGRAM, &unplace)
                .map(drop)
                .unwrap();
        },
        |chain| as_node(chain, 20, halo::Act::Unplace { id: 0 }).unwrap(),
        |chain| {
            chain
                .submit(as_key(20), PROGRAM, &Op::Leave)
                .map(drop)
                .unwrap()
        },
        |chain| {
            let unlist = Op::Unlist { node: key(20) };
            enacted(chain, &unlist).map(drop).unwrap();
        },
        |chain| {
            allow(chain, OPERATOR_KEY, 20, vec![Capability::Http]).unwrap();
        },
    ];
    for taken in takes {
        let (chain, once) = hosting_a_hearer();
        taken(&chain);
        assert_eq!(told(&chain), [once]);
    }
}

#[test]
fn each_running_program_that_hears_is_told_once_of_a_computer_off_the_list_whatever_ran_there() {
    let (chain, once) = hosting_a_hearer();
    hears(&chain, Origin::Program("model".into()), 7).unwrap();
    hears(&chain, Origin::Program(UNROSTERED.into()), 9).unwrap();
    enacted(&chain, &Op::Unlist { node: key(20) }).unwrap();
    let (next, _, _, node, limit) = once.clone();
    let mut heard = told(&chain);
    heard.sort();
    assert_eq!(heard, [once, (next, "model".to_owned(), 7, node, limit)]);
}

#[test]
fn a_slot_going_idle_is_told_once_however_often_its_computer_says_the_same() {
    let (chain, once) = hosting_a_hearer();
    let narrow = vec![Capability::Process];
    describe(&chain, 20, narrow.clone()).unwrap();
    assert_eq!(told(&chain), std::slice::from_ref(&once));
    describe(&chain, 20, narrow.clone()).unwrap();
    assert!(told(&chain).is_empty());
    describe(&chain, 20, founded_grants()).unwrap();
    assert!(told(&chain).is_empty());
    describe(&chain, 20, narrow).unwrap();
    assert_eq!(told(&chain), [once]);
}

fn unrunnable(chain: &MockChain, node: u8) -> Vec<Unrunnable> {
    let asked = Query::Unrunnable {
        node: key(node),
        after: None,
        limit: None,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Unrunnable { slots, .. } => slots,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_slot_whose_live_code_its_node_cannot_run_is_idle_with_the_reason_until_the_node_starts_again()
{
    let (chain, once) = hosting_a_hearer();
    let why = "it asks a call this halo does not have";
    let tell = |code| halo::Act::Unrunnable {
        id: 0,
        code,
        why: why.into(),
    };
    hosted(&chain, 21);
    let by_another = as_node(&chain, 21, tell(founded_code())).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    as_node(&chain, 20, tell(abi::BlobId::Sha256([1; 32]))).unwrap();
    assert!(placement(&chain, 0).is_some());
    assert!(unrunnable(&chain, 20).is_empty());
    assert!(told(&chain).is_empty());
    as_node(&chain, 20, tell(founded_code())).unwrap();
    assert_eq!(placement(&chain, 0), None);
    assert_eq!(told(&chain), [once]);
    as_node(&chain, 20, tell(abi::BlobId::Sha256([1; 32]))).unwrap();
    assert_eq!(placement(&chain, 0), None);
    assert!(told(&chain).is_empty());
    let row = Unrunnable {
        id: 0,
        program: "compute".into(),
        code: founded_code(),
        why: why.into(),
    };
    assert_eq!(unrunnable(&chain, 20), [row]);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    assert!(placement(&chain, 0).is_some());
    assert!(unrunnable(&chain, 20).is_empty());
    as_node(&chain, 20, tell(founded_code())).unwrap();
    as_node(&chain, 20, halo::Act::Unplace { id: 0 }).unwrap();
    assert!(unrunnable(&chain, 20).is_empty());
}

#[test]
fn a_refused_code_that_is_live_again_is_idle_and_the_program_hears_each_word_about_it() {
    let (chain, once) = hosting_a_hearer();
    let refuse = || {
        let act = halo::Act::Unrunnable {
            id: 0,
            code: founded_code(),
            why: "it asks a call this halo does not have".into(),
        };
        as_node(&chain, 20, act).unwrap();
    };
    refuse();
    assert_eq!(told(&chain), std::slice::from_ref(&once));
    COMPUTE_CODE.set([1; 32]);
    assert!(placement(&chain, 0).is_some());
    refuse();
    assert!(placement(&chain, 0).is_some());
    assert!(told(&chain).is_empty());
    COMPUTE_CODE.set([9; 32]);
    assert_eq!(placement(&chain, 0), None);
    refuse();
    assert_eq!(told(&chain), [once]);
}

#[test]
fn a_program_hears_each_time_a_slot_it_keeps_loses_a_grant_or_has_its_terms_changed() {
    let (chain, once) = hosting_a_hearer();
    let optional = |grants| Op::Optional {
        program: "compute".into(),
        grants,
    };
    let own = founded_grants();
    let with_screen = [own.clone(), vec![Capability::Screen]].concat();
    let widen = || {
        enacted(&chain, &optional(vec![Capability::Screen])).unwrap();
        describe(&chain, 20, with_screen.clone()).unwrap();
        allow(&chain, OPERATOR_KEY, 20, with_screen.clone()).unwrap();
        let grants = placement(&chain, 0).unwrap().grants;
        assert!(grants.contains(&Capability::Screen));
        assert!(told(&chain).is_empty());
    };
    let told_it_keeps_the_slot = || {
        assert_eq!(told(&chain), std::slice::from_ref(&once));
        assert!(placement(&chain, 0).is_some());
    };
    widen();
    describe(&chain, 20, own.clone()).unwrap();
    told_it_keeps_the_slot();
    widen();
    allow(&chain, OPERATOR_KEY, 20, own).unwrap();
    told_it_keeps_the_slot();
    widen();
    enacted(&chain, &optional(Vec::new())).unwrap();
    told_it_keeps_the_slot();
    let reserved = Terms {
        labels: vec!["gpu".into()],
        reserved: true,
        callers: None,
    };
    rule(&chain, DEPLOYER, 0, Some(reserved.clone())).unwrap();
    told_it_keeps_the_slot();
    rule(&chain, DEPLOYER, 0, Some(reserved)).unwrap();
    assert!(told(&chain).is_empty());
    rule(&chain, DEPLOYER, 0, None).unwrap();
    told_it_keeps_the_slot();
    attach(&chain, OPERATOR_KEY, 20, false).unwrap();
    told_it_keeps_the_slot();
}

#[test]
fn only_a_program_names_the_op_it_hears_by_and_a_rename_keeps_it() {
    let (chain, once) = hosting_a_hearer();
    let by_a_key = hears(&chain, as_key(DEPLOYER), 1).unwrap_err();
    assert_eq!(by_a_key.code, code::UNAUTHORIZED);
    renaming(&chain, "compute", RENAMED).unwrap();
    let unplace = Op::Unplace { id: 0 };
    chain
        .submit(as_key(OPERATOR_KEY), PROGRAM, &unplace)
        .unwrap();
    let (height, _, tag, node, limit) = once;
    assert_eq!(
        told(&chain),
        [(height, RENAMED.to_owned(), tag, node, limit)]
    );
}

type SlotsPage = (Vec<(Vec<u8>, PlacementId)>, Option<Vec<u8>>);

fn slots_of(chain: &MockChain, program: &str, after: Option<Vec<u8>>, limit: u32) -> SlotsPage {
    let asked = Query::SlotsOf {
        program: program.into(),
        after,
        limit: Some(limit),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::SlotsOf {
            placements, next, ..
        } => {
            let slots = placements
                .into_iter()
                .map(|placed| (placed.node, placed.id));
            (slots.collect(), next)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_programs_slots_read_its_code_once_however_many_nodes_hold_one() {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
        place(&chain, DEPLOYER, node, "compute").unwrap();
    }
    ROSTER_ASKED.take();
    let (slots, next) = slots_of(&chain, "compute", None, 10);
    assert_eq!((slots.len(), next), (3, None));
    assert_eq!(ROSTER_ASKED.take(), ["compute"]);
}

#[test]
fn a_programs_admitted_slots_list_by_node_and_a_second_place_keeps_each_id() {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
    }
    place(&chain, DEPLOYER, 21, "compute").unwrap();
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    place(&chain, DEPLOYER, 21, "compute").unwrap();
    let first = slots_of(&chain, "compute", None, 1);
    assert_eq!(first, (vec![(key(20), 1)], Some(key(20))));
    let rest = slots_of(&chain, "compute", first.1, 10);
    assert_eq!(rest, (vec![(key(21), 0)], None));
    let on_21 = Query::SlotOf {
        program: "compute".into(),
        node: key(21),
    };
    match chain.query(PROGRAM, &on_21).unwrap() {
        Reply::SlotOf(Some(slot)) => assert_eq!(slot.id, 0),
        other => panic!("{other:?}"),
    }
    let on_22 = Query::SlotOf {
        program: "compute".into(),
        node: key(22),
    };
    let none: Reply = chain.query(PROGRAM, &on_22).unwrap();
    assert_eq!(none, Reply::SlotOf(None));
    let row = Grants {
        grants: vec![Capability::Process],
        targets: Vec::new(),
    };
    enacted(&chain, &granting(UNROSTERED, Some(row))).unwrap();
    let unrostered = Op::PlaceOn {
        node: key(22),
        program: UNROSTERED.into(),
        folder: None,
    };
    enacted(&chain, &unrostered).unwrap();
    assert_eq!(slots_of(&chain, UNROSTERED, None, 10), (vec![], None));
    assert_eq!(slots_of(&chain, "model", None, 10), (vec![], None));
}

#[test]
fn the_rows_node_code_follows_are_kept_at_the_roles_keys() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let ruled = Terms::default();
    rule(&chain, DEPLOYER, 0, Some(ruled.clone())).unwrap();
    let ctx = chain.host(PROGRAM).query(MockHost::env(PROGRAM));
    let node = crate::NODES.get(&ctx, &key(20)).unwrap();
    assert!(node.is_some_and(|node| node.owner.is_some()));
    let on_the_node = ("compute".to_owned(), key(20));
    let placement = crate::PLACED_FOR.get(&ctx, &on_the_node).unwrap();
    assert_eq!(placement, Some(0));
    assert_eq!(crate::TERMS.get(&ctx, &0u64).unwrap(), Some(ruled));
    let grown = (Terms::default(), "a field added later".to_owned());
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    ctx.put(crate::TERMS.key(&0u64), &grown);
    assert_eq!(
        crate::TERMS.get(&ctx, &0u64).unwrap(),
        Some(Terms::default())
    );
    assert!(crate::NODES.key(&key(20)).starts_with(b"n/"));
    assert!(crate::PLACED_FOR.key(&on_the_node).starts_with(b"g/"));
    assert!(crate::TERMS.key(&0u64).starts_with(b"t/"));
    let open = crate::tables::OPEN_SLOTS.key(&("compute".to_owned(), 0u64));
    assert!(open.starts_with(b"open-slots/"));
    assert!(open.starts_with(&crate::open_slots_key("compute")));
    assert!(crate::HEARS.key(&"compute".to_owned()).starts_with(b"e/"));
}

#[test]
fn a_vote_on_what_a_program_may_do_on_nodes_says_it_in_words() {
    use describe::{Value, field};
    let program = "ducktape-industries/egress".to_owned();
    let grants = vec![Capability::Http];
    let said = crate::describe(&Op::Optional { program, grants });
    let lets = field("lets it", Value::text("call out to the web"));
    assert_eq!(
        said.title,
        "Let ducktape-industries/egress do more on nodes"
    );
    assert!(said.fields.contains(&lets), "{said:?}");
}
