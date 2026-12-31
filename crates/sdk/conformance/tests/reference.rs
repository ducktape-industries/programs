// The suite run on the reference programs.

use conformance::env;
use program::{MockChain, MockHost, Origin, Program};

const VALIDATOR: u8 = 5;

struct Identity;

impl conformance::identity::Fixture for Identity {
    type Program = identity::Identity;

    fn host(&self) -> MockHost {
        let host = MockHost::default();
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
        host.sibling::<valset::Valset>("valset", &MockHost::default());
        host.sibling::<halo::Halo>("halo", &MockHost::default());
        host
    }
}

#[test]
fn identity_fills_the_identity_role() {
    conformance::identity::run(&Identity);
}

struct Valset;

impl conformance::validators::Fixture for Valset {
    type Program = valset::Valset;

    fn chain(&self) -> MockChain {
        let mut chain = MockChain::founded(MockHost::roles());
        chain.seat_awaiting::<valset::Valset>(valset::PROGRAM);
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        identity_role::mock::answer_identity(&chain);
        chain
    }
}

#[test]
fn valset_fills_the_validators_role() {
    conformance::validators::run(&Valset);
}

/// One validator founds the network.
fn genesis() -> valset::Genesis {
    valset::Genesis {
        validators: vec![valset::Member {
            key: vec![VALIDATOR; 32],
            address: None,
            halo: "validator.example.org:9100".into(),
        }],
        member_cap: 4,
        queries: valset::QueryPolicy::Signed,
    }
}

#[test]
fn program_programs_fills_the_programs_role() {
    conformance::programs::run::<programs::Programs>();
}

struct Awaits;

impl conformance::awaits::Fixture for Awaits {
    type Program = awaits::Awaits;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn awaits_fills_the_awaits_role() {
    conformance::awaits::run(&Awaits);
}

struct Halo;

impl conformance::halo::Fixture for Halo {
    type Program = halo::Halo;

    fn chain(&self) -> MockChain {
        let mut chain = MockChain::default();
        chain.seat::<halo::Halo>(halo::PROGRAM);
        chain.seat::<scheduler::Scheduler>(MockHost::role(abi::role::SCHEDULER));
        chain.seat::<programs_role::mock::Rostered>(MockHost::role(abi::role::PROGRAMS));
        let nothing = halo::Genesis {
            lanes: Vec::new(),
            grants: Vec::new(),
            optional: Vec::new(),
            for_owners: Vec::new(),
        };
        chain.init(halo::PROGRAM, &nothing).unwrap();
        chain
    }
}

#[test]
fn halo_fills_the_halo_role() {
    conformance::halo::run(&Halo);
}

struct Scheduler;

impl conformance::scheduler::Fixture for Scheduler {
    type Program = scheduler::Scheduler;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn scheduler_fills_the_scheduler_role() {
    conformance::scheduler::run(&Scheduler);
}

fn founded() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    identity_role::mock::answer_identity(&chain);
    chain.seat::<programs_role::mock::Renamer>("programs");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.init(ownership::PROGRAM, &()).unwrap();
    chain.register("keeper", 100);
    chain.register("valset", 101);
    chain
}

#[test]
fn ownership_fills_the_ownership_role() {
    conformance::ownership::run::<ownership::Ownership>();
}

struct Access;

impl conformance::access::Fixture for Access {
    type Program = access::Access;

    fn chain(&self) -> MockChain {
        use conformance::access::{ADMITTED, OTHER, key};
        let chain = founded();
        chain.hold(key(ADMITTED), ADMITTED);
        chain.hold(key(OTHER), OTHER);
        chain
    }

    fn list(&self, chain: &MockChain, name: &str) {
        let made = ownership::Op::Create {
            name: name.into(),
            write: ownership::Writers::Owner,
        };
        let admitted = Origin::Signed(conformance::access::key(conformance::access::ADMITTED));
        let policy = chain.submit(admitted, ownership::PROGRAM, &made).unwrap();
        let listed = access::Op::SetReaders {
            program: name.into(),
            policy: Some(abi::decode(&policy).unwrap()),
        };
        let vote = Origin::Program("valset".into());
        chain.submit(vote, access::PROGRAM, &listed).unwrap();
    }
}

#[test]
fn access_fills_the_access_roles_read_half() {
    conformance::access::run(&Access);
}

struct Blobs;

impl conformance::blobs::Fixture for Blobs {
    type Program = blobs::Blobs;

    fn host(&self) -> MockHost {
        let host = MockHost::default();
        let root = env(blobs::PROGRAM, 1, Origin::Root, None);
        blobs::Blobs::init(&host.exec(root), &[]).unwrap();
        host
    }

    fn keeps_in(&self, host: &MockHost, storage: blobs::storage::Storage, copies: u32) {
        for op in [blobs::Op::List { storage }, blobs::Op::Copies { copies }] {
            let the_vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
            let env = env(blobs::PROGRAM, 1, the_vote, None);
            blobs::Blobs::execute(&host.exec(env), op).unwrap();
        }
    }
}

#[test]
fn blobs_fills_the_blobs_role() {
    conformance::blobs::run(&Blobs);
}

struct Sessions;

impl conformance::sessions::Fixture for Sessions {
    type Program = sessions::Sessions;

    fn host(&self) -> MockHost {
        MockHost::default()
    }
}

#[test]
fn sessions_fills_the_sessions_role() {
    conformance::sessions::run(&Sessions);
}

struct Crosspond;

const EPOCH_LENGTH: u64 = 4;

impl conformance::crosspond::Fixture for Crosspond {
    type Program = crosspond::Crosspond;

    fn chain(&self, offered: &[(crosspond::NetworkId, &str)]) -> MockChain {
        let roles = MockHost::roles_with(abi::role::CROSSPOND, crosspond::PROGRAM);
        let mut chain = MockChain::founded(roles);
        identity_role::mock::answer_identity(&chain);
        chain.seat::<valset::Valset>("valset");
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<crosspond_rig::halo::Halo>(halo::PROGRAM);
        chain.seat_awaiting::<crosspond::Crosspond>(crosspond::PROGRAM);
        chain.register("valset", 101);
        chain.register(crosspond::PROGRAM, 102);
        let founded_at = 1;
        chain.at(0, founded_at);
        let name = chain.env(crosspond::PROGRAM).chain_id;
        let began = abi::protocol::Founding {
            genesis: light::genesis(&light::Local, &name, founded_at, None),
            epoch_length: EPOCH_LENGTH,
            version: abi::version::Version::NEWEST as u64,
        };
        chain.init("valset", &(genesis(), began)).unwrap();
        let offered = offered.iter().map(|(network, name)| crosspond::Anchor {
            network: *network,
            name: (*name).to_owned(),
            epoch_length: EPOCH_LENGTH,
            epoch: 0,
            kind: crosspond::CertificateKind::Ed25519SimplexFinalize,
            validators: vec![vec![VALIDATOR; 32]],
            relays: Vec::new(),
            ports: Vec::new(),
        });
        let founding = crosspond::Founding {
            offered: offered.collect(),
            ..crosspond::Founding::default()
        };
        chain.init(crosspond::PROGRAM, &founding).unwrap();
        chain.at(1, founded_at);
        chain
    }

    fn link(
        &self,
        chain: &MockChain,
        network: crosspond::NetworkId,
        name: &str,
    ) -> crosspond::LinkId {
        let query = crosspond::Query::Links {
            after: None,
            limit: None,
        };
        let other_end = match chain.query(crosspond::PROGRAM, &query).unwrap() {
            crosspond::Reply::Links { links, .. } => links.len() as u64 + 1,
            other => panic!("Links is answered by Links, not {other:?}"),
        };
        let open = crosspond::Op::Open {
            network,
            name: name.into(),
            epoch_length: EPOCH_LENGTH,
            epoch: 0,
            kind: crosspond::CertificateKind::Ed25519SimplexFinalize,
            validators: vec![vec![VALIDATOR; 32]],
            peer: Some(other_end),
        };
        let vote = Origin::Program("valset".into());
        let opened = chain.submit(vote, crosspond::PROGRAM, &open).unwrap();
        abi::decode(&opened).unwrap()
    }

    fn opens(&self, chain: &MockChain, link: crosspond::LinkId, role: &str) {
        let port = crosspond::Op::Port {
            role: role.to_owned(),
            from: vec![link],
        };
        let vote = Origin::Program("valset".into());
        chain.submit(vote, crosspond::PROGRAM, &port).unwrap();
    }
}

#[test]
fn crosspond_fills_the_crosspond_role() {
    conformance::crosspond::run(&Crosspond);
}
