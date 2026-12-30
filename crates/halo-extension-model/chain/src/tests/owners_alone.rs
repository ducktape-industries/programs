//! A computer whose slot names nobody but its owner, as this code meets it when it lands: who is asked to
//! let their agents go on, what they sign, and whose agents its accounts answer then.
use super::*;

struct Links;

impl Program for Links {
    const NAME: &'static str = crosspond_trait::NAME;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Links: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl crosspond_trait::mock::StandIn for Links {}

fn people_are_asked() -> MockChain {
    let links = MockHost::roles_with(crosspond_trait::NAME, crosspond_trait::NAME);
    let roles = MockHost::roles_and(links, abi::role::APPROVALS, approvals::PROGRAM);
    let mut chain = MockChain::founded(roles);
    seated(&mut chain);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<Links>(crosspond_trait::NAME);
    founded_with(&chain, Vec::new(), &[halo::PROGRAM, approvals::PROGRAM]);
    for program in [PROGRAM, HARNESS, approvals::PROGRAM] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    chain
}

fn owner_says(chain: &MockChain, op: &halo::Op) {
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, halo::PROGRAM, op).unwrap();
}

fn placed_by_its_owner(chain: &MockChain) {
    unplaced(chain, NODE);
    let place = halo::Op::PlaceOn {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    owner_says(chain, &place);
}

fn placed_for(chain: &MockChain, callers: Vec<AccountNumber>) {
    unplaced(chain, NODE);
    let place = halo::Op::PlaceFor {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        callers: Some(callers),
    };
    owner_says(chain, &place);
}

pub(super) fn this_code_lands(chain: &MockChain) {
    let is_done = || {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        moves::are_done(&ctx, crate::upgrade::MOVES).unwrap()
    };
    while !is_done() {
        let anybody = Origin::Signed(OTHER_KEY.to_vec());
        chain.submit(anybody, PROGRAM, &Op::CarryOn).unwrap();
    }
}

fn asked_of(chain: &MockChain, key: &[u8]) -> Vec<approvals_contract::Approval> {
    let asked = approvals_contract::Query::Waiting {
        signer: account_of(chain, key),
        page: PageRequest::first(10),
    };
    match chain.query(approvals::PROGRAM, &asked).unwrap() {
        approvals_contract::Reply::Approvals(page) => page.items,
        other => panic!("Waiting answers requests, not {other:?}"),
    }
}

#[test]
fn an_owner_who_named_nobody_is_asked_once_and_their_agents_go_on() {
    let chain = people_are_asked();
    let works = halo::Op::ForOwners {
        program: PROGRAM.into(),
        starts: Some(false),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &works).unwrap();
    placed_by_its_owner(&chain);
    say(&chain, OWNER_KEY, NODE, "first");
    say(&chain, OWNER_KEY, NODE, "second");
    let agent = callers::agent(&chain, "Neon");
    callers::asks_at(&chain, agent, model_wire::TURN);
    assert!(pending(&chain, NODE).is_empty(), "it names the owner alone");

    this_code_lands(&chain);
    assert!(asked_of(&chain, OTHER_KEY).is_empty());
    let waiting = asked_of(&chain, OWNER_KEY);
    let [request] = &waiting[..] else {
        panic!("one request, not {waiting:?}");
    };
    let approvals_contract::Target::Op { program, payload } = &request.target else {
        panic!("an op of halo, not {:?}", request.target);
    };
    assert_eq!(program, halo::PROGRAM);
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit_raw(owner, program, payload).unwrap();
    let later = callers::agent(&chain, "Argon");
    for agent in [agent, later] {
        callers::asks_at(&chain, agent, model_wire::TURN);
    }
    assert_eq!(pending(&chain, NODE).len(), 2);
}

#[test]
fn an_owner_is_asked_nothing_of_a_computer_whose_agents_lose_nothing() {
    let holds_no_account = people_are_asked();
    placed_by_its_owner(&holds_no_account);

    let names_an_agent = people_are_asked();
    let agent = callers::agent(&names_an_agent, "Neon");
    placed_for(&names_an_agent, vec![agent]);
    say(&names_an_agent, OWNER_KEY, NODE, "for one");

    let answers_everybody = people_are_asked();
    say(&answers_everybody, OWNER_KEY, NODE, "open");

    for chain in [holds_no_account, names_an_agent, answers_everybody] {
        this_code_lands(&chain);
        assert!(asked_of(&chain, OWNER_KEY).is_empty());
    }
}

#[test]
fn a_network_that_asks_nobody_to_sign_takes_this_code_all_the_same() {
    let chain = chain();
    placed_by_its_owner(&chain);
    say(&chain, OWNER_KEY, NODE, "first");
    this_code_lands(&chain);
}
