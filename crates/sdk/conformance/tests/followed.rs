//! Code on a computer asks signed by that computer's key, and which programs that key may read is part of the
//! answer. So on a network that fills the access role an answer is read through several programs, and nobody can
//! follow it unless each of them says its rows.
use std::collections::BTreeSet;

use conformance::followed;
use program::{Env, MockChain, MockHost, Origin, ProgramId, Scheme};
use programs::Query;

const ADA: &[u8] = b"ada's key";
const COMPUTER: &[u8] = b"the key of a computer that acts as an account";

const RUNS: &str = "acme/bells";

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn network() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    let code = chain.put_blob(programs_role::CODE_KIND, b"wasm".to_vec());
    let genesis = programs::Genesis {
        programs: vec![programs::Entry {
            program: RUNS.into(),
            code: code.unwrap(),
            params: Vec::new(),
        }],
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: MockHost::roles(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
    chain.init(ownership::PROGRAM, &()).unwrap();
    for (key, name) in [(ADA, "Ada"), (COMPUTER, "Shed")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        chain
            .submit(signed(key), identity::PROGRAM, &create)
            .unwrap();
    }
    let vote = abi::kernel::identity::Ask::RegisterProgram {
        program: MockHost::role(abi::role::VALIDATORS),
    };
    let vote = abi::kernel::Ask::Identity(vote);
    chain.kernel(identity::PROGRAM, vote).unwrap();
    chain
}

/// From now on Ada alone reads the program.
fn adas_alone(chain: &MockChain, program: &str) {
    let made = ownership::Op::Create {
        name: "Ada alone".into(),
        write: ownership::Writers::Owner,
    };
    let policy = chain.submit(signed(ADA), ownership::PROGRAM, &made);
    let listed = access::Op::SetReaders {
        program: program.into(),
        policy: Some(abi::decode(&policy.unwrap()).unwrap()),
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, access::PROGRAM, &listed).unwrap();
}

/// The programs whose rows the computer follows for the answer.
#[track_caller]
fn followed_in(chain: &MockChain, query: &Query) -> BTreeSet<ProgramId> {
    let asked = Env {
        origin: signed(COMPUTER),
        sender: None,
        ..chain.env(programs::PROGRAM)
    };
    let (_, rows) = followed::<programs::Programs>(chain.host(programs::PROGRAM), &asked, query);
    rows.into_iter().map(|rows| rows.program).collect()
}

#[test]
fn a_computer_follows_an_answer_through_whoever_says_what_its_key_may_read() {
    for query in [Query::Filled, Query::Roster] {
        let chain = network();
        let no_list = followed_in(&chain, &query);
        assert!(no_list.contains(access::PROGRAM), "{query:?}: {no_list:?}");
        adas_alone(&chain, RUNS);
        let listed = followed_in(&chain, &query);
        for asked in [access::PROGRAM, identity::PROGRAM, ownership::PROGRAM] {
            assert!(listed.contains(asked), "{query:?}: {asked} in {listed:?}");
        }
    }
}
