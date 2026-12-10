//! Slots: a node's owner, or on an attached node each program's placers and the vote, runs a
//! program within its grants row and the grants the node takes, rules its terms and takes it away.

use ::program::{Env, Error, MockChain, MockHost, Origin, Program as _, code};
use abi::carrier::{self, halo};

use super::{
    PLACER, STRANGER, UNROSTERED, as_key, asking, chain, claimed, enacted, founded_code,
    founded_unheld, kept, kept_as, key, listed, owned_by, placements_on, registered,
};
use crate::{
    Capability, Code, Grants, Halo, Hosting, Migrated, Moved, Op, PROGRAM, Placement, PlacementId,
    ProgramPlacers, Query, Reply, Terms,
};

const DEPLOYER: u8 = 30;
const OUTSIDER: u8 = 31;
const OPERATOR: u64 = 43;
const OPERATOR_KEY: u8 = 33;
const PROGRAMS: [&str; 3] = ["compute", "egress", "model"];

fn approved(grants: Vec<Capability>) -> Code {
    Code {
        code: abi::BlobId::Sha256([5; 32]),
        len: 50,
        grants,
    }
}

fn placed() -> MockChain {
    placed_over(chain())
}

fn placed_over(chain: MockChain) -> MockChain {
    let chain = coded_over(chain);
    for (program, grants) in CODED {
        let row = Grants {
            grants: grants.to_vec(),
            targets: Vec::new(),
        };
        enacted(&chain, &granting(program, Some(row))).unwrap();
    }
    chain
}

const CODED: [(&str, [Capability; 2]); 2] = [
    ("egress", [Capability::Http, Capability::Lane]),
    ("model", [Capability::Lane, Capability::Submit]),
];

fn coded_over(mut chain: MockChain) -> MockChain {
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
    kept(&chain, &approved(Vec::new()));
    for (program, grants) in CODED {
        let code = Op::Code {
            program: program.into(),
            code: Some(approved(grants.to_vec())),
        };
        enacted(&chain, &code).unwrap();
    }
    chain
}

fn hosted(chain: &MockChain, node: u8) {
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

fn allow(chain: &MockChain, by: u8, node: u8, grants: Vec<Capability>) -> Result<(), Error> {
    let op = Op::Allow {
        node: key(node),
        grants,
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn place(chain: &MockChain, by: u8, node: u8, program: &str) -> Result<(), Error> {
    let op = Op::PlaceOn {
        node: key(node),
        program: program.into(),
        folder: None,
    };
    chain.submit(as_key(by), PROGRAM, &op).map(drop)
}

fn as_node(chain: &MockChain, node: u8, act: halo::Act) -> Result<(), Error> {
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

fn placement(chain: &MockChain, id: PlacementId) -> Option<Placement> {
    match chain.query(PROGRAM, &Query::Placement { id }).unwrap() {
        Reply::Placement(placement) => placement,
        other => panic!("{other:?}"),
    }
}

fn terms(chain: &MockChain, id: PlacementId) -> Option<Terms> {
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

fn rule(chain: &MockChain, by: u8, id: PlacementId, terms: Option<Terms>) -> Result<(), Error> {
    chain
        .submit(as_key(by), PROGRAM, &Op::Terms { id, terms })
        .map(drop)
}

fn but_shell() -> Vec<Capability> {
    (Capability::BY_DEFAULT.into_iter())
        .filter(|grant| *grant != Capability::Shell)
        .collect()
}

fn owners_terms(node: u8, owner: u64) -> Terms {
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
    assert_eq!(running.code, founded_code().code);
    assert_eq!(running.grants, founded_code().grants);
    assert_eq!((running.by, running.folder), (PLACER, None));
    let narrowed = Grants {
        grants: vec![Capability::Process],
        targets: vec!["blobs".into()],
    };
    enacted(&chain, &granting("compute", Some(narrowed.clone()))).unwrap();
    let running = placement(&chain, 0).unwrap();
    assert_eq!(
        (running.id, running.code, running.grants),
        (0, founded_code().code, narrowed.grants.clone())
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
fn only_a_code_the_network_holds_as_program_code_is_approved() {
    let chain = placed_over(founded_unheld());
    registered(&chain, 20);
    let chunk = Code {
        code: abi::BlobId::Sha256([6; 32]),
        len: 60,
        grants: vec![Capability::Process],
    };
    let vote = Op::Code {
        program: "compute".into(),
        code: Some(chunk.clone()),
    };
    assert_eq!(enacted(&chain, &vote).unwrap_err().code, code::NOT_FOUND);
    kept_as(&chain, &chunk, "chunk");
    assert_eq!(
        enacted(&chain, &vote).unwrap_err().code,
        code::INVALID_INPUT
    );
    kept(&chain, &founded_code());
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    assert_eq!(placement(&chain, 0).unwrap().code, founded_code().code);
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
    let retired = Op::Placers { policy: Some(1) };
    assert_eq!(
        enacted(&chain, &retired).unwrap_err().code,
        code::INVALID_INPUT
    );
}

#[test]
fn a_new_node_takes_every_default_grant_but_shell_and_only_its_owner_places_until_it_attaches() {
    let chain = placed();
    owned_by(&chain, 20, OPERATOR);
    let node = listed(&chain, 20).unwrap();
    assert_eq!(
        hosting(&chain, 20),
        Some(Hosting {
            node,
            chain_places: false,
            allowed: but_shell(),
            takes: but_shell(),
        })
    );
    assert_eq!(hosting(&chain, 29), None);
    let refused = place(&chain, DEPLOYER, 20, "compute").unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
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
fn a_node_takes_only_what_its_owner_allows_within_its_computer_and_a_narrowing_takes_away_what_it_no_longer_takes()
 {
    let chain = placed();
    let terminal = Grants {
        grants: vec![Capability::Process, Capability::Shell],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("terminal", Some(terminal))).unwrap();
    owned_by(&chain, 20, OPERATOR);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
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
    place(&chain, OPERATOR_KEY, 20, "terminal").unwrap();
    allow(&chain, OPERATOR_KEY, 20, vec![Capability::Process]).unwrap();
    assert_eq!(placements_on(&chain, 20, None, 10), (vec![], None));
}

#[test]
fn a_computer_runs_only_the_grants_it_accepts_and_a_narrowing_takes_away_what_it_no_longer_does() {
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
    let shell = approved(vec![Capability::Process, Capability::Shell]);
    let widened = Op::Code {
        program: "compute".into(),
        code: Some(shell),
    };
    let refused = enacted(&chain, &widened).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(
        refused.message.contains(&abi::hex(&key(20))),
        "{}",
        refused.message
    );
    let cleared = Op::Code {
        program: "compute".into(),
        code: None,
    };
    assert_eq!(
        enacted(&chain, &cleared).unwrap_err().code,
        code::WRONG_STATE
    );
    describe(&chain, 20, vec![Capability::Process]).unwrap();
    assert_eq!(machine(&chain, 20), Some(vec![Capability::Process]));
    assert_eq!(placement(&chain, 0), None);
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
    let stranger = rule(&chain, OUTSIDER, 0, Some(ruled.clone())).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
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

#[test]
fn migrate_takes_listen_out_of_what_a_computer_told_it_accepts_a_page_at_a_time() {
    let chain = placed();
    registered(&chain, 20);
    registered(&chain, 21);
    let store = chain.host(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(MockHost::env(PROGRAM));
            let written = crate::placements::ACCEPTS_AS_WRITTEN;
            written.put(&ctx, &key(20), &vec![0, 4, 7]);
            written.put(&ctx, &key(21), &vec![7, 2]);
            Ok::<(), Error>(())
        })
        .unwrap();
    let migrate = Op::Migrate { limit: 1 };
    for _ in 0..3 {
        chain.submit(as_key(OUTSIDER), PROGRAM, &migrate).unwrap();
    }
    assert_eq!(
        machine(&chain, 20),
        Some(vec![Capability::Http, Capability::Submit])
    );
    assert_eq!(machine(&chain, 21), Some(vec![Capability::Process]));
}

#[test]
fn until_migrate_seeds_them_programs_follow_the_one_placers_policy_and_old_nodes_read_as_before() {
    use crate::placements::{CHAIN_PLACES, OWNER_GRANTS, PLACERS, PLACERS_OF};
    let chain = placed();
    let policy = placers(&chain, None, 10)[0].policy;
    owned_by(&chain, 20, OPERATOR);
    let told = vec![Capability::Http, Capability::Process, Capability::Lane];
    describe(&chain, 20, told).unwrap();
    let store = chain.host(PROGRAM);
    store
        .attempt(|| {
            let ctx = store.exec(MockHost::env(PROGRAM));
            for program in PROGRAMS {
                PLACERS_OF.remove(&ctx, &program.to_owned());
            }
            PLACERS.put(&ctx, &policy);
            OWNER_GRANTS.remove(&ctx, &key(20));
            CHAIN_PLACES.remove(&ctx, &key(20));
            Ok::<(), Error>(())
        })
        .unwrap();
    let before = hosting(&chain, 20).unwrap();
    let as_told = vec![Capability::Http, Capability::Process, Capability::Lane];
    assert!(before.chain_places);
    assert_eq!((&before.allowed, &before.takes), (&as_told, &as_told));
    assert_eq!(placers(&chain, None, 10), []);
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    let migrate = Op::Migrate { limit: 1 };
    for _ in 0..5 {
        chain.submit(as_key(OUTSIDER), PROGRAM, &migrate).unwrap();
    }
    let named: Vec<ProgramPlacers> = PROGRAMS
        .iter()
        .map(|program| ProgramPlacers {
            program: (*program).into(),
            policy,
        })
        .collect();
    assert_eq!(placers(&chain, None, 10), named);
    let left = store
        .attempt(|| PLACERS.get(&store.exec(MockHost::env(PROGRAM))))
        .unwrap();
    assert_eq!(left, None);
    assert_eq!(hosting(&chain, 20).unwrap(), before);
    describe(&chain, 20, Capability::ALL.to_vec()).unwrap();
    let after = hosting(&chain, 20).unwrap();
    assert_eq!((after.allowed, after.takes), (as_told.clone(), as_told));
    place(&chain, DEPLOYER, 20, "egress").unwrap();
    let files = Op::Code {
        program: "files".into(),
        code: Some(approved(vec![Capability::Workdir])),
    };
    enacted(&chain, &files).unwrap();
    let unnamed = place(&chain, DEPLOYER, 20, "files").unwrap_err();
    assert_eq!(unnamed.code, code::UNAUTHORIZED);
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
    chain.submit(as_key(20), PROGRAM, &Op::Leave).unwrap();
    assert_eq!(listed(&chain, 20), None);
    assert_eq!((placement(&chain, 0), placement(&chain, 1)), (None, None));
    assert_eq!(terms(&chain, 1), None);
    assert_eq!((machine(&chain, 20), hosting(&chain, 20)), (None, None));
    registered(&chain, 20);
    let fresh = hosting(&chain, 20).unwrap();
    assert_eq!((fresh.chain_places, fresh.allowed), (false, but_shell()));
    place(&chain, DEPLOYER, 20, "egress").unwrap();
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

fn carried_on(chain: &MockChain, node: u8) -> Vec<Placement> {
    let store = chain.host(PROGRAM);
    let env = Env {
        origin: Origin::Root,
        ..MockHost::env(PROGRAM)
    };
    let asked = carrier::Read::Halo(halo::Read::Placements {
        node: key(node),
        after: None,
        limit: None,
    });
    match Halo::read(&store.query(env), asked).unwrap() {
        carrier::Answer::Halo(halo::Answer::Placements { placements, .. }) => placements,
        other => panic!("Placements answers Placements, not {other:?}"),
    }
}

fn running_on(chain: &MockChain, node: u8) -> Result<Vec<PlacementId>, Error> {
    let store = chain.host(PROGRAM);
    let env = Env {
        origin: Origin::Root,
        ..MockHost::env(PROGRAM)
    };
    let asked = carrier::Read::Halo(halo::Read::Running {
        node: key(node),
        after: None,
        limit: None,
    });
    match Halo::read(&store.query(env), asked)? {
        carrier::Answer::Halo(halo::Answer::Running { running, .. }) => {
            Ok(running.iter().map(|running| running.slot.id).collect())
        }
        other => panic!("Running answers Running, not {other:?}"),
    }
}

#[test]
fn until_migrate_moves_it_an_old_placement_reads_and_is_ruled_as_the_slot_it_was_and_tag_two_answers_as_the_placements_query()
 {
    let chain = placed();
    for node in [20, 21, 22] {
        hosted(&chain, node);
    }
    let founded = match founded_code().code {
        abi::BlobId::Sha256(bytes) => bytes,
        other => panic!("{other:?}"),
    };
    let compute = vec![Capability::Process, Capability::Workdir];
    kept_old(&chain, old(3, 20, "compute", founded, compute.clone()));
    kept_old(
        &chain,
        old(4, 20, "egress", [1; 32], vec![Capability::Http]),
    );
    kept_old(
        &chain,
        old(5, 21, "model", [1; 32], vec![Capability::Submit]),
    );
    let mut shell = compute.clone();
    shell.push(Capability::Shell);
    kept_old(&chain, old(6, 21, "compute", [1; 32], shell));
    kept_old(
        &chain,
        old(7, 22, "egress", [1; 32], vec![Capability::Http]),
    );
    let (first, next) = placements_on(&chain, 20, None, 1);
    assert_eq!((first[0].id, next), (3, Some(3)));
    let (rest, _) = placements_on(&chain, 20, Some(3), 10);
    assert_eq!(
        rest,
        [old(4, 20, "egress", [1; 32], vec![Capability::Http])]
    );
    let edge = Terms {
        labels: vec!["edge".into()],
        reserved: false,
        callers: None,
    };
    rule(&chain, DEPLOYER, 4, Some(edge.clone())).unwrap();
    assert_eq!(terms(&chain, 4), Some(edge));
    place(&chain, DEPLOYER, 21, "model").unwrap();
    let replaced = placement(&chain, 5).unwrap();
    assert_eq!((replaced.id, replaced.by), (5, PLACER));
    assert_eq!(replaced.grants, vec![Capability::Submit, Capability::Lane]);
    chain.submit(as_key(22), PROGRAM, &Op::Leave).unwrap();
    assert_eq!((listed(&chain, 22), placement(&chain, 7)), (None, None));
    assert_eq!(running_on(&chain, 20).unwrap_err().code, code::WRONG_STATE);
    assert_eq!(
        carried_on(&chain, 20),
        placements_on(&chain, 20, None, 10).0
    );
    let cleared = Op::Code {
        program: "egress".into(),
        code: None,
    };
    assert_eq!(
        enacted(&chain, &cleared).unwrap_err().code,
        code::WRONG_STATE
    );
    let migrate = Op::Migrate { limit: 10 };
    let answer = chain.submit(as_key(OUTSIDER), PROGRAM, &migrate).unwrap();
    let migrated: Vec<Migrated> = abi::decode(&answer).unwrap();
    let moved: Vec<(PlacementId, Moved)> = (migrated.into_iter())
        .map(|migrated| (migrated.id, migrated.moved))
        .collect();
    assert_eq!(moved[0], (3, Moved::Same));
    assert!(
        matches!(&moved[1], (4, Moved::Unplaced { why }) if why.contains("lane")),
        "{moved:?}"
    );
    let recoded = Moved::Recoded {
        from: abi::BlobId::Sha256([1; 32]),
    };
    assert_eq!(moved[2], (6, recoded));
    assert_eq!(moved.len(), 3);
    assert_eq!((placement(&chain, 4), terms(&chain, 4)), (None, None));
    assert_eq!(placement(&chain, 6).unwrap().code, founded_code().code);
    assert_eq!(running_on(&chain, 20).unwrap(), [3]);
    assert_eq!(running_on(&chain, 21).unwrap(), [5, 6]);
    let carried = carried_on(&chain, 21);
    let ids: Vec<PlacementId> = carried.iter().map(|placed| placed.id).collect();
    assert_eq!(ids, [5, 6]);
    assert_eq!(carried, placements_on(&chain, 21, None, 10).0);
    let again = chain.submit(as_key(OUTSIDER), PROGRAM, &migrate).unwrap();
    assert_eq!(abi::decode::<Vec<Migrated>>(&again).unwrap(), []);
}

#[test]
fn a_node_registers_describes_reads_its_running_slots_and_unplaces_through_the_carrier() {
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
    describe(&chain, 3, Capability::ALL.to_vec()).unwrap();
    let unclaimed = place(&chain, DEPLOYER, 3, "compute").unwrap_err();
    assert_eq!(unclaimed.code, code::UNAUTHORIZED);
    claimed(&chain, 3, PLACER).unwrap();
    place(&chain, DEPLOYER, 3, "compute").unwrap();
    assert_eq!(terms(&chain, 0), Some(owners_terms(3, PLACER)));
    let running = |after| {
        let asked = halo::Read::Running {
            node: key(3),
            after,
            limit: Some(1),
        };
        match read(&chain, asked) {
            halo::Answer::Running { running, next } => (running, next),
            other => panic!("Running answers Running, not {other:?}"),
        }
    };
    let (first, next) = running(None);
    assert_eq!(next, None);
    assert_eq!(first[0].code, founded_code());
    assert_eq!(
        (first[0].slot.id, first[0].slot.program.as_str()),
        (0, "compute")
    );
    assert_eq!(
        first[0]
            .slot
            .clone()
            .running(&first[0].code, first[0].code.granted(&[], &Capability::ALL)),
        placement(&chain, 0).unwrap()
    );
    as_node(&chain, 3, halo::Act::Unplace { id: 0 }).unwrap();
    assert!(running(None).0.is_empty());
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

fn grants_of(chain: &MockChain, program: &str) -> Option<Grants> {
    let asked = Query::Grants {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Grants(row) => row,
        other => panic!("{other:?}"),
    }
}

fn granting(program: &str, grants: Option<Grants>) -> Op {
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
        grants: founded_code().grants,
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
fn migrate_gives_each_approved_code_a_grants_row_and_never_writes_over_one_the_vote_set() {
    let chain = coded_over(chain());
    let voted = Grants {
        grants: vec![Capability::Http],
        targets: vec!["blobs".into()],
    };
    enacted(&chain, &granting("egress", Some(voted.clone()))).unwrap();
    let migrate = Op::Migrate { limit: 1 };
    for _ in 0..4 {
        chain.submit(as_key(OUTSIDER), PROGRAM, &migrate).unwrap();
    }
    let copied = |grants: Vec<Capability>| Grants {
        grants,
        targets: Vec::new(),
    };
    assert_eq!(
        grants_of(&chain, "compute"),
        Some(copied(founded_code().grants))
    );
    assert_eq!(grants_of(&chain, "egress"), Some(voted.clone()));
    assert_eq!(
        grants_of(&chain, "model"),
        Some(copied(vec![Capability::Submit, Capability::Lane]))
    );
    let revoted = Grants {
        grants: vec![Capability::Lane],
        targets: Vec::new(),
    };
    enacted(&chain, &granting("model", Some(revoted.clone()))).unwrap();
    chain
        .submit(as_key(OUTSIDER), PROGRAM, &Op::Migrate { limit: 10 })
        .unwrap();
    assert_eq!(grants_of(&chain, "model"), Some(revoted));
    assert_eq!(grants_of(&chain, "egress"), Some(voted));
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

fn code_of(chain: &MockChain, program: &str) -> Option<Code> {
    let asked = Query::Code {
        program: program.into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Code(code) => code,
        other => panic!("{other:?}"),
    }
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
    let held = (code_of(&chain, "compute"), grants_of(&chain, "compute"));
    renaming(&chain, "compute", RENAMED).unwrap();
    let left = (code_of(&chain, "compute"), grants_of(&chain, "compute"));
    assert_eq!(left, (None, None));
    assert_eq!((code_of(&chain, RENAMED), grants_of(&chain, RENAMED)), held);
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
fn a_rename_onto_rows_halo_keeps_is_refused_and_one_of_nothing_kept_is_a_no_op() {
    let chain = placed();
    hosted(&chain, 20);
    place(&chain, DEPLOYER, 20, "compute").unwrap();
    let refused = renaming(&chain, "compute", "egress").unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    assert_eq!(placement(&chain, 0).unwrap().program, "compute");
    renaming(&chain, "chat", "ducktape-industries/chat").unwrap();
    assert_eq!(code_of(&chain, "ducktape-industries/chat"), None);
    assert!(code_of(&chain, "compute").is_some());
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
