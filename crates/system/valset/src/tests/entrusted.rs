//! Votes people entrusted to someone or came to while they were open, on a network with identity itself
//! seated: Ada manages one validator and an agent, Bob two validators, and nobody the fourth.
use ::program::{Blob, BlobId, MockChain, Scheme, interface_code};
use abi::kernel::identity::Ask::RegisterProgram;
use approvals::State;
use identity::{Consent, Holder, NamedOp, Op as Identity, Script};

use super::asked::{
    ADAS, BOBS, approves, asked, asks_for, became, core, motions, opens, outcome, passes, request,
    requests, sends,
};
use super::*;
use crate::Limits;

const CAROLS: u8 = 22;
const NOBODYS: u8 = 4;
const ADAS_FACE: u8 = 30;
const HARNESS: &str = "harness";
const SETTLED: u64 = 3;
/// The blocks identity's word takes to valset, and valset's to whoever is asked.
const HEARD: u64 = 8;

struct Town {
    chain: MockChain,
    ada: AccountNumber,
    bob: AccountNumber,
    agent: AccountNumber,
}

fn seated() -> MockChain {
    let roles = MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM);
    let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, subscriptions::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat_awaiting::<Valset>(crate::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    let mut host = chain.host(identity::PROGRAM).borrow_mut();
    host.verifier = Some(Box::new(|_, _, _, _, _| true));
    let lists_no_computer = |_: Env, _: &[u8]| {
        Ok(abi::encode(&halo_role::Reply::Computers {
            computers: Vec::new(),
            next: None,
        }))
    };
    let halo = MockHost::role(abi::role::HALO);
    host.siblings.insert(halo, Box::new(lists_no_computer));
    // A chain with no roster names this one code for every program on it.
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Valset>(),
    };
    host.blobs.insert(BlobId::Sha256([0; 32]), code);
    drop(host);
    chain
}

fn network() -> Town {
    let chain = seated();
    for program in [
        crate::PROGRAM,
        approvals::PROGRAM,
        scheduler::PROGRAM,
        subscriptions::PROGRAM,
        identity::PROGRAM,
        HARNESS,
    ] {
        let register = RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let params = (
        settings::genesis(&[1, 2, 3, NOBODYS]),
        settings::founding(abi::version::Version::Running as u64),
        settings::named(Some(Limits::default())),
    );
    chain.init(crate::PROGRAM, &params).unwrap();
    let ada = person(&chain, ADAS, "Ada");
    let bob = person(&chain, BOBS, "Bob");
    for (manager, validator) in [(ADAS, 1), (BOBS, 2), (BOBS, 3)] {
        computer(&chain, manager, validator);
    }
    let agent = managed_by(&chain, ADAS, "Helper");
    let script = Script {
        calls: HARNESS.into(),
        config: String::new(),
    };
    let runs = Identity::SetScript {
        account: agent,
        script: Some(script),
    };
    tells(&chain, ADAS, &runs);
    passes(&chain, 6);
    Town {
        chain,
        ada,
        bob,
        agent,
    }
}

fn tells(chain: &MockChain, signer: u8, op: &Identity) -> Vec<u8> {
    let signed = Origin::Signed(key(signer));
    chain.submit(signed, identity::PROGRAM, op).unwrap()
}

fn person(chain: &MockChain, signer: u8, name: &str) -> AccountNumber {
    let create = Identity::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    abi::decode(&tells(chain, signer, &create)).unwrap()
}

fn managed_by(chain: &MockChain, manager: u8, name: &str) -> AccountNumber {
    let create = Identity::CreateAgent { name: name.into() };
    abi::decode(&tells(chain, manager, &create)).unwrap()
}

fn computer(chain: &MockChain, manager: u8, validator: u8) -> AccountNumber {
    let account = managed_by(chain, manager, &format!("node {validator}"));
    let consent = Consent {
        key: key(validator),
        account,
        expires_at: chain.env(identity::PROGRAM).time + 100,
        proof: vec![1],
    };
    let holds = Identity::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent,
    };
    tells(chain, manager, &holds);
    account
}

fn vote() -> Vec<NamedOp> {
    vec![NamedOp {
        program: crate::PROGRAM.into(),
        op: "vote".into(),
    }]
}

impl Town {
    fn entrusts(&self, signer: u8, to: AccountNumber, managed_by: Option<AccountNumber>) {
        let entrust = Identity::Entrust {
            to: Holder::Account(to),
            managed_by,
            ops: vote(),
        };
        tells(&self.chain, signer, &entrust);
    }

    /// Ada's guard from now on, beside the everyday key she has.
    fn ada_takes_a_guard(&self) {
        let consent = Consent {
            key: key(ADAS_FACE),
            account: self.ada,
            expires_at: self.chain.env(identity::PROGRAM).time + 100,
            proof: vec![1],
        };
        let guard = Identity::AddGuard {
            scheme: Scheme::Ed25519,
            label: Some("My iPhone".into()),
            consent,
            beside: Vec::new(),
        };
        tells(&self.chain, ADAS, &guard);
    }

    fn agrees(&self, signer: u8) {
        let others = vec![self.agent];
        tells(&self.chain, signer, &Identity::AgreeAhead { others });
    }

    fn upgrade(&self) -> crate::protocol::Upgrade {
        let at = Query::ProtocolAt { height: 6 };
        let Ok(Reply::ProtocolAt(Some(previous))) = self.chain.query(crate::PROGRAM, &at) else {
            panic!("the network runs by some rules");
        };
        crate::protocol::Upgrade {
            previous,
            next: previous,
        }
    }

    /// Asks Ada herself for a vote, in approvals, and not everyone at once as `Ask` does.
    fn agent_asks_ada(&self, motion: &Motion) {
        let Motion::Role { role, op } = motion.clone() else {
            panic!("approvals takes a vote for an op of a role's program");
        };
        let ask = approvals::Op::AskFrom {
            target: approvals::Target::Vote { role, op },
            why: "The harbor gets its schedule".into(),
            signers: vec![self.ada],
            from: "duck://example-0a1b2c3d/@ducktape-industries/task/7".into(),
        };
        let chain = &self.chain;
        let sent = chain.submit_acting(HARNESS, self.agent, approvals::PROGRAM, &ask);
        sent.unwrap();
        passes(chain, SETTLED);
    }

    fn agent_asks(&self) {
        self.agent_asks_for(&opens());
    }

    fn agent_asks_for(&self, motion: &Motion) {
        self.agent_asks_in_this_block(motion);
        passes(&self.chain, SETTLED);
    }

    fn agent_asks_in_this_block(&self, motion: &Motion) {
        let ask = asks_for(motion);
        let sent = self
            .chain
            .submit_acting(HARNESS, self.agent, crate::PROGRAM, &ask);
        sent.unwrap();
    }

    fn votes(&self) -> Vec<(Motion, Vec<Vec<u8>>)> {
        let open = motions(&self.chain).into_iter();
        let open = open.map(|motion| motion.read().unwrap());
        open.map(|open| (open.motion.read().unwrap(), open.voters))
            .collect()
    }

    fn voters(&self) -> Vec<Vec<u8>> {
        let voters = self.votes().into_iter().flat_map(|(_, voters)| voters);
        voters.collect()
    }

    fn waits_on(&self) -> Vec<AccountNumber> {
        let asked = asked(&self.chain);
        asked.into_iter().flat_map(|asked| asked.waits_on).collect()
    }

    fn requests(&self, person: AccountNumber) -> usize {
        requests(&self.chain, person).len()
    }

    fn done_for(&self, person: AccountNumber) -> Vec<AccountNumber> {
        let page = PageRequest::first(10);
        let asked = identity::Query::DoneFor {
            account: person,
            page,
        };
        match self.chain.query(identity::PROGRAM, &asked).unwrap() {
            identity::Reply::DoneFor(page) => {
                let done = page.items.iter().map(|row| row.read().unwrap());
                done.map(|done| done.by).collect()
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_vote_entrusted_to_an_agent_is_cast_as_it_asks_and_the_others_get_their_request() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    town.agent_asks();
    assert_eq!(town.voters(), [key(1)]);
    assert_eq!(town.done_for(town.ada), [town.agent]);
    assert_eq!(town.requests(town.ada), 0);
    assert_eq!(town.waits_on(), [town.bob]);
    let bobs = request(&town.chain, town.bob);
    approves(&town.chain, BOBS, &bobs);
    assert_eq!(outcome(&town.chain, &opens()), Some(Outcome::Applied));
}

#[test]
fn what_enough_people_entrusted_passes_with_nobody_asked() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    town.entrusts(BOBS, town.agent, Some(town.ada));
    town.agent_asks();
    assert_eq!(outcome(&town.chain, &opens()), Some(Outcome::Applied));
    assert_eq!(asked(&town.chain), []);
    assert_eq!(town.requests(town.ada) + town.requests(town.bob), 0);
}

#[test]
fn a_vote_never_entrusted_or_taken_back_is_asked_for() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let take_back = Identity::TakeBack {
        to: Holder::Account(town.agent),
        ops: Vec::new(),
    };
    tells(&town.chain, ADAS, &take_back);
    town.agent_asks();
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    assert!(town.done_for(town.ada).is_empty());
    assert_eq!(town.waits_on(), [town.ada, town.bob]);
    request(&town.chain, town.ada);
}

#[test]
fn a_right_taken_back_before_its_vote_is_cast_leaves_the_person_asked() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    town.agent_asks_in_this_block(&opens());
    let chain = &town.chain;
    let account = town.agent;
    tells(chain, ADAS, &Identity::Suspend { account });
    passes(chain, SETTLED);
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    assert_eq!(town.waits_on(), [town.ada, town.bob]);
    request(chain, town.ada);
}

#[test]
fn nothing_is_cast_for_what_gave_its_place_to_another_ask_in_the_same_block() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let (first, second) = (core(&town.chain, 1), core(&town.chain, 2));
    town.agent_asks_in_this_block(&first);
    sends(&town.chain, BOBS, &asks_for(&second)).unwrap();
    assert_eq!(town.votes(), []);
    assert!(town.done_for(town.ada).is_empty());
    let [left] = asked(&town.chain).try_into().unwrap();
    assert_eq!(left.motion.read().unwrap(), second);
    request(&town.chain, town.ada);
}

#[test]
fn what_people_passed_themselves_in_the_same_block_is_not_passed_again() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    town.entrusts(BOBS, town.agent, Some(town.ada));
    let motion = Motion::Role {
        role: abi::role::SCHEDULER.into(),
        op: vec![u8::MAX],
    };
    town.agent_asks_in_this_block(&motion);
    for voter in [ADAS, BOBS] {
        let signed = Origin::Signed(key(voter));
        let vote = Op::Vote(motion.clone());
        town.chain.submit(signed, crate::PROGRAM, &vote).unwrap();
    }
    passes(&town.chain, SETTLED);
    assert!(outcome(&town.chain, &motion).is_some());
    assert_eq!(asked(&town.chain), []);
    for person in [town.ada, town.bob] {
        assert!(town.done_for(person).is_empty());
    }
}

#[test]
fn a_persons_own_no_stands_over_what_they_entrusted_until_they_vote_themselves() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    town.agent_asks();
    sends(&town.chain, ADAS, &Op::Unvote(opens())).unwrap();
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    town.agent_asks();
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    assert_eq!(town.done_for(town.ada), [town.agent]);
    let adas = request(&town.chain, town.ada);
    approves(&town.chain, ADAS, &adas);
    assert_eq!(town.voters(), [key(1)]);
}

#[test]
fn votes_entrusted_to_a_voter_follow_their_own_vote() {
    let town = network();
    town.entrusts(BOBS, town.ada, None);
    town.agent_asks();
    assert_eq!(town.waits_on(), [town.ada, town.bob]);
    let bobs = request(&town.chain, town.bob);
    let adas = request(&town.chain, town.ada);
    approves(&town.chain, ADAS, &adas);
    assert_eq!(outcome(&town.chain, &opens()), Some(Outcome::Applied));
    assert_eq!(town.done_for(town.bob), [town.ada]);
    assert_ne!(became(&town.chain, &bobs).0, State::Open);
}

#[test]
fn nobody_vouches_for_a_persons_own_computer_in_their_place() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let host = town.chain.host(crate::PROGRAM);
    let ctx = host.query(town.chain.env(crate::PROGRAM));
    let any_for = |motion: Motion| crate::entrusted::any_for(&ctx, &motion, town.agent).unwrap();
    let upgrade = town.upgrade();
    assert!(any_for(Motion::Upgrade(upgrade)));
    assert!(!any_for(Motion::UpgradeVouched(upgrade)));

    use ahead_trait::Ahead as _;
    let waits = |op: &Op| crate::program::Valset::in_person(town.ada, op);
    let (upgrade, vouched) = (Motion::Upgrade(upgrade), Motion::UpgradeVouched(upgrade));
    assert!(!waits(&Op::Vote(upgrade)));
    assert!(waits(&Op::Vote(vouched.clone())));
    let (motion, since) = (vouched, 1);
    assert!(waits(&Op::VoteSince { motion, since }));
}

#[test]
fn once_she_has_a_guard_neither_her_everyday_key_nor_her_computers_votes_for_her() {
    let town = network();
    town.entrusts(BOBS, town.ada, None);
    town.ada_takes_a_guard();
    let chain = &town.chain;
    let vote = Op::Vote(opens());
    for (by, op) in [(ADAS, &vote), (ADAS, &asks_for(&opens())), (1, &vote)] {
        let refused = sends(chain, by, op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
        let names_it = refused.message.contains("with one of these: My iPhone");
        assert!(names_it, "{}", refused.message);
    }
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    assert_eq!(asked(chain), []);

    sends(chain, 2, &vote).unwrap();
    assert_eq!(town.voters(), [key(2)], "Bob has no guard");
    sends(chain, ADAS_FACE, &vote).unwrap();
    assert_eq!(outcome(chain, &opens()), Some(Outcome::Applied));
}

#[test]
fn a_computer_says_by_its_own_key_what_it_runs_whatever_its_person_votes_with() {
    let town = network();
    town.ada_takes_a_guard();
    let vouched = Motion::UpgradeVouched(town.upgrade());
    assert!(!crate::counts(&Op::Vote(vouched.clone())));
    let host = town.chain.host(crate::PROGRAM);
    let ctx = host.exec(town.chain.env(crate::PROGRAM));
    let word = crate::rules::Word::Signed(key(1));
    crate::rules::not_by_the_nodes_key_alone(&ctx, &word, &vouched).unwrap();
    let refused = crate::rules::not_by_the_nodes_key_alone(&ctx, &word, &opens());
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
}

#[test]
fn a_vote_somebody_else_cast_moves_with_the_next_they_ask_for() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let (first, second) = (core(&town.chain, 1), core(&town.chain, 2));
    town.agent_asks_for(&first);
    assert_eq!(town.votes(), [(first, vec![key(1)])]);
    town.agent_asks_for(&second);
    assert_eq!(town.votes(), [(second, vec![key(1)])]);
    assert_eq!(town.requests(town.ada), 0);
}

#[test]
fn a_persons_own_vote_stands_over_one_cast_for_them_before_it() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let (first, second) = (core(&town.chain, 1), core(&town.chain, 2));
    town.agent_asks_for(&first);
    sends(&town.chain, ADAS, &Op::Vote(second.clone())).unwrap();
    passes(&town.chain, SETTLED);
    let hers = [(second, vec![key(1)])];
    assert_eq!(town.votes(), hers);
    town.agent_asks_for(&first);
    assert_eq!(town.votes(), hers);
    request(&town.chain, town.ada);
}

#[test]
fn a_person_is_asked_for_what_would_take_back_a_vote_of_their_own() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let (first, second) = (core(&town.chain, 1), core(&town.chain, 2));
    sends(&town.chain, ADAS, &Op::Vote(first.clone())).unwrap();
    town.agent_asks_for(&second);
    assert_eq!(town.votes(), [(first, vec![key(1)])]);
    let adas = request(&town.chain, town.ada);
    approves(&town.chain, ADAS, &adas);
    assert_eq!(town.votes(), [(second, vec![key(1)])]);
}

#[test]
fn a_vote_that_moves_says_no_for_nobody() {
    let town = network();
    town.entrusts(ADAS, town.agent, Some(town.ada));
    let (first, second) = (core(&town.chain, 1), core(&town.chain, 2));
    town.agent_asks_for(&first);
    let host = town.chain.host(crate::PROGRAM);
    let ctx = host.exec(town.chain.env(crate::PROGRAM));
    let both = [town.ada, town.bob];
    let voices = vec![key(1), key(2), key(3)];
    crate::rules::put_in(&ctx, &second, &both, voices).unwrap();
    let [first] = asked(&town.chain).try_into().unwrap();
    assert!(first.declined.is_empty());
    assert_eq!(first.waits_on, [town.bob]);
}

#[test]
fn nobody_passes_on_votes_by_asking_as_whoever_they_are_entrusted_to() {
    let town = network();
    town.entrusts(BOBS, town.ada, None);
    let ask = NamedOp {
        program: crate::PROGRAM.into(),
        op: "ask".into(),
    };
    let entrust = Identity::Entrust {
        to: Holder::Account(town.agent),
        managed_by: Some(town.ada),
        ops: vec![ask],
    };
    tells(&town.chain, ADAS, &entrust);
    let as_ada = Identity::ActFor {
        account: town.ada,
        program: crate::PROGRAM.into(),
        op: abi::encode(&asks_for(&opens())),
    };
    let chain = &town.chain;
    let refused = chain.submit_acting(HARNESS, town.agent, identity::PROGRAM, &as_ada);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    passes(chain, SETTLED);
    assert_eq!(asked(chain), []);
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
}

fn a_role_leaves() -> Motion {
    Motion::Role {
        role: abi::role::SCHEDULER.into(),
        op: abi::encode(&Op::Leave),
    }
}

#[test]
fn who_agreed_ahead_votes_for_what_their_agent_asks_and_the_others_get_their_request() {
    let town = network();
    town.agrees(ADAS);
    town.agent_asks();
    assert_eq!(town.voters(), [key(1)]);
    assert_eq!(town.done_for(town.ada), [town.agent]);
    assert_eq!(town.requests(town.ada), 0);
    assert_eq!(town.waits_on(), [town.bob]);
}

#[test]
fn a_request_for_a_vote_says_which_agent_it_is_asked_for() {
    let town = network();
    town.agent_asks();
    let whose = |key: &str| {
        let host = town.chain.host(crate::PROGRAM);
        let ctx = host.query(town.chain.env(crate::PROGRAM));
        crate::asked::for_whom(&ctx, key).unwrap()
    };
    let id = {
        let host = town.chain.host(crate::PROGRAM);
        let ctx = host.query(town.chain.env(crate::PROGRAM));
        crate::rules::named(&ctx, &opens())
    };
    let key = valset_contract::request_key(&id, town.ada);
    assert_eq!(whose(&key), Some(town.agent));
    for of_nothing in ["", "7", "zz/1", "00/1"] {
        assert_eq!(whose(of_nothing), None, "{of_nothing}");
    }
}

#[test]
fn a_vote_asked_of_who_agreed_ahead_is_cast_as_them_and_carries_none_entrusted_to_them() {
    let town = network();
    town.agrees(ADAS);
    town.entrusts(BOBS, town.ada, None);
    town.agent_asks_ada(&a_role_leaves());
    assert_eq!(town.votes(), [(a_role_leaves(), vec![key(1)])]);
    assert_eq!(town.done_for(town.ada), [town.agent]);
    assert!(town.done_for(town.bob).is_empty());
    assert_eq!(town.requests(town.ada), 0);
}

#[test]
fn who_agreed_ahead_and_said_no_themselves_is_asked() {
    let town = network();
    town.agrees(ADAS);
    let motion = a_role_leaves();
    for own in [Op::Vote(motion.clone()), Op::Unvote(motion.clone())] {
        sends(&town.chain, ADAS, &own).unwrap();
    }
    town.agent_asks_ada(&motion);
    assert_eq!(town.voters(), Vec::<Vec<u8>>::new());
    assert!(town.done_for(town.ada).is_empty());
    assert_eq!(town.requests(town.ada), 1);
}

#[test]
fn who_takes_a_validators_votes_on_is_asked_for_what_is_open_with_nobody_saying_so() {
    let town = network();
    town.agent_asks();
    let carol = person(&town.chain, CAROLS, "Carol");
    computer(&town.chain, CAROLS, 9);
    passes(&town.chain, HEARD);
    assert_eq!(town.waits_on(), [town.ada, town.bob], "it doesn't validate");
    computer(&town.chain, CAROLS, NOBODYS);
    passes(&town.chain, HEARD);
    assert_eq!(town.waits_on(), [town.ada, town.bob, carol]);
    let hers = request(&town.chain, carol);
    approves(&town.chain, CAROLS, &hers);
    assert_eq!(town.voters(), [key(NOBODYS)]);
}

#[test]
fn who_is_handed_a_validators_account_is_asked_for_what_is_open() {
    let town = network();
    let carol = person(&town.chain, CAROLS, "Carol");
    let fourth = computer(&town.chain, ADAS, NOBODYS);
    town.agent_asks();
    assert_eq!(town.waits_on(), [town.ada, town.bob]);
    let handed_over = Identity::SetManager {
        account: fourth,
        manager: carol,
    };
    tells(&town.chain, ADAS, &handed_over);
    passes(&town.chain, HEARD);
    assert_eq!(town.waits_on(), [town.ada, town.bob, carol]);
}

#[test]
fn who_votes_for_a_validator_whose_account_acts_again_is_asked_for_what_is_open() {
    let town = network();
    let carol = person(&town.chain, CAROLS, "Carol");
    let account = computer(&town.chain, CAROLS, NOBODYS);
    tells(&town.chain, CAROLS, &Identity::Suspend { account });
    town.agent_asks();
    assert_eq!(town.waits_on(), [town.ada, town.bob]);
    tells(&town.chain, CAROLS, &Identity::Resume { account });
    passes(&town.chain, HEARD);
    assert_eq!(town.waits_on(), [town.ada, town.bob, carol]);
}
