//! An agent no computer answers and whose owner could have one do: who is asked, what they sign, and what
//! becomes of the calls that waited for it.
use super::callers::{agent, agent_of, asks_at, this_code_lands};
use super::*;
use approvals_contract::{Approval, Target};
use harness_provider_trait::{self as provider, Answering};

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

const NOT_ASKED: &str = "nobody signs for that account";

struct RefusesToAsk;

impl Program for RefusesToAsk {
    const NAME: &'static str = approvals::PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(RefusesToAsk: approvals_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl approvals_trait::Approvals for RefusesToAsk {
    fn ask(_: &ExecCtx, _: approvals_trait::Choice) -> Result<u64, Error> {
        Err(invalid(NOT_ASKED))
    }

    fn settle(_: &ExecCtx, _: String, _: approvals_trait::Settled) -> Result<(), Error> {
        Ok(())
    }

    fn ask_to_sign(_: &ExecCtx, _: approvals_trait::ToSign) -> Result<u64, Error> {
        Err(invalid(NOT_ASKED))
    }

    fn open(_: &QueryCtx, _: ::program::ProgramId, _: String) -> Result<Option<u64>, Error> {
        Ok(None)
    }
}

const USES: [Grant; 2] = [Grant::Http, Grant::Secrets];

fn people_are_asked() -> MockChain {
    asks_go_to::<approvals::Approvals>()
}

fn asks_go_to<Seat: Program>() -> MockChain {
    let links = MockHost::roles_with(crosspond_trait::NAME, crosspond_trait::NAME);
    let roles = MockHost::roles_and(links, abi::role::APPROVALS, approvals::PROGRAM);
    let mut chain = MockChain::founded(roles);
    seated(&mut chain);
    chain.seat::<Seat>(approvals::PROGRAM);
    chain.seat::<Links>(crosspond_trait::NAME);
    founded_with(&chain, &[approvals::PROGRAM]);
    for program in [PROGRAM, HARNESS, approvals::PROGRAM] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    this_code_lands(&chain);
    chain
}

fn asked_of(chain: &MockChain, key: &[u8]) -> Vec<Approval> {
    let asked = approvals_contract::Query::Waiting {
        signer: account_of(chain, key),
        page: PageRequest::first(10),
    };
    match chain.query(approvals::PROGRAM, &asked).unwrap() {
        approvals_contract::Reply::Approvals(page) => page.items,
        other => panic!("Waiting answers requests, not {other:?}"),
    }
}

fn answering(chain: &MockChain, asker: AccountNumber) -> Answering {
    let asked = provider::Query::Answering {
        provider: "anthropic".into(),
        needs: None,
        asker: Some(asker),
        talk: None,
    };
    match by_trait::asked_by_trait(chain, &asked) {
        provider::Reply::Answering(answering) => answering,
        other => panic!("Answering says whether the provider answers, not {other:?}"),
    }
}

fn given_on(chain: &MockChain, node: [u8; 32]) -> Given {
    let asked = halo::Query::Permits {
        programs: vec![PROGRAM.into()],
        node: Some(node.to_vec()),
    };
    let halo::Reply::Permits(stands) = chain.query(halo::PROGRAM, &asked).unwrap() else {
        panic!("Permits answers Permits");
    };
    let there = stands.into_iter().flatten().next().unwrap();
    there.read().unwrap().gives().unwrap()
}

/// What the computer sends as whom it answers changes.
fn looks_again(chain: &MockChain, node: [u8; 32]) {
    let looks = Op::Unroutable {
        provider: "anthropic".into(),
    };
    node_says(chain, node, &looks).unwrap();
}

fn held_while_model_is_off_rival() -> (MockChain, [AccountNumber; 2]) {
    let chain = people_are_asked();
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let theirs = agent_of(&chain, OTHER_KEY, "Argon");
    let neon = agent(&chain, "Neon");
    halo::mock::taken_off(&chain, OTHER_KEY, &RIVAL, PROGRAM);
    chain.at(chain.env(PROGRAM).height + 2, 0);
    for agent in [theirs, neon] {
        asks_at(&chain, agent, model_wire::TURN);
    }
    assert_eq!(queued(&chain), [1, 2]);
    (chain, [theirs, neon])
}

#[test]
fn calls_held_while_model_is_off_go_out_as_its_owner_and_the_vote_let_the_computer_answer_again() {
    let (chain, _) = held_while_model_is_off_rival();
    halo::mock::serves(&chain, OTHER_KEY, &RIVAL, PROGRAM, &USES);
    assert_eq!(queued(&chain), [1, 2], "nobody looked again yet");
    looks_again(&chain, RIVAL);
    let both = [(1, "rival".to_owned()), (2, "rival".to_owned())];
    assert_eq!(pending(&chain, RIVAL), both);
    assert!(queued(&chain).is_empty());
}

#[test]
fn a_held_call_the_computer_may_not_answer_as_it_is_back_ends_with_the_vote_it_takes() {
    let (chain, [_, neon]) = held_while_model_is_off_rival();
    let everyone = halo::Callers::Everyone;
    halo::mock::places(&chain, OTHER_KEY, &RIVAL, PROGRAM, &USES, everyone);
    looks_again(&chain, RIVAL);
    assert_eq!(pending(&chain, RIVAL), [(1, "rival".to_owned())]);
    assert!(queued(&chain).is_empty());
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    let why = ended.unwrap_err();
    assert_eq!(why.code, code::WRONG_STATE);
    assert!(
        why.message.contains("The validators' vote"),
        "{}",
        why.message
    );

    let slot = halo::mock::slot_on(&chain, &RIVAL, PROGRAM).unwrap();
    let chosen = halo::Op::Terms {
        id: slot,
        terms: None,
    };
    halo::mock::by_the_vote(&chain, &chosen);
    asks_at(&chain, neon, model_wire::TURN);
    assert_eq!(pending(&chain, RIVAL).len(), 2);
}

#[test]
fn an_owner_is_asked_once_of_an_agent_and_its_calls_wait_for_their_yes() {
    let chain = people_are_asked();
    placed_anew(&chain, NODE, &USES, &[]);
    say(&chain, OWNER_KEY, NODE, "first");
    let neon = agent(&chain, "Neon");
    for _ in 0..2 {
        asks_at(&chain, neon, model_wire::TURN);
    }
    assert_eq!(queued(&chain), [1, 2]);
    let Answering::Held(why) = answering(&chain, neon) else {
        panic!("it waits for somebody");
    };
    for told in ["Owner", "Neon", "in Computers"] {
        assert!(why.contains(told), "{why}");
    }
    let of_no_provider = by_trait::choice(&chain, None, Some(neon));
    assert_eq!(of_no_provider.as_deref(), Some("anthropic"));
    let [request] = asked_of(&chain, OWNER_KEY).try_into().unwrap();
    let Target::Op { program, payload } = &request.target else {
        panic!("an op of halo, not {:?}", request.target);
    };
    assert_eq!(program, halo::PROGRAM);
    let has = given_on(&chain, NODE);
    assert_eq!(has.powers, USES);
    let lets_in = halo::Op::PlaceWithin {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        gives: Open::of(&has),
        callers: halo::Callers::Named(vec![neon]),
    };
    assert_eq!(abi::decode::<halo::Op>(payload).unwrap(), lets_in);

    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit_raw(owner, program, payload).unwrap();
    looks_again(&chain, NODE);
    assert_eq!(pending(&chain, NODE).len(), 2);
    assert_eq!(answering(&chain, neon), Answering::Now(1));
}

#[test]
fn a_call_ends_with_what_its_owner_would_send_where_nobody_is_asked_for_it() {
    let chain = asks_go_to::<RefusesToAsk>();
    placed_anew(&chain, NODE, &USES, &[]);
    say(&chain, OWNER_KEY, NODE, "first");
    let neon = agent(&chain, "Neon");
    for turn in 1..=2 {
        asks_at(&chain, neon, model_wire::TURN);
        let ended = answers(&chain, HARNESS);
        assert_eq!(ended.len(), turn);
        let why = ended[turn - 1].clone().unwrap_err();
        assert_eq!(why.code, code::UNAUTHORIZED);
        for told in ["Neon", NOT_ASKED, r#"{"place_within":"#] {
            assert!(why.message.contains(told), "{}", why.message);
        }
    }
    assert!(queued(&chain).is_empty());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(crate::letting_in::ASKED.all(&ctx).unwrap().is_empty());
}

#[test]
fn an_agent_its_owner_took_off_is_asked_for_no_more_until_model_is_placed_there_anew() {
    let chain = people_are_asked();
    let neon = agent(&chain, "Neon");
    placed_anew(&chain, NODE, &USES, &[]);
    say(&chain, OWNER_KEY, NODE, "first");
    asks_at(&chain, neon, model_wire::TURN);
    let slot = halo::mock::slot_on(&chain, &NODE, PROGRAM).unwrap();
    halo::mock::changes_whom(&chain, OWNER_KEY, slot, &[neon], &[]);
    halo::mock::changes_whom(&chain, OWNER_KEY, slot, &[], &[neon]);
    asks_at(&chain, neon, model_wire::TURN);
    assert_eq!(asked_of(&chain, OWNER_KEY).len(), 1);
    assert_eq!(queued(&chain).len(), 2);

    placed_anew(&chain, NODE, &USES, &[]);
    asks_at(&chain, neon, model_wire::TURN);
    assert_eq!(asked_of(&chain, OWNER_KEY).len(), 2);
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(crate::letting_in::ASKED.all(&ctx).unwrap().is_empty());
}

#[test]
fn whoever_manages_the_agent_is_asked_before_somebody_else_and_nobody_who_could_not_have_it_answered()
 {
    let chain = people_are_asked();
    let neon = agent(&chain, "Neon");
    placed_anew(&chain, RIVAL, &USES, &[]);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    asks_at(&chain, neon, model_wire::TURN);
    assert!(asked_of(&chain, OTHER_KEY).is_empty());
    let [refused] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);

    let slot = halo::mock::slot_on(&chain, &RIVAL, PROGRAM).unwrap();
    let the_network_sends_it_work = halo::Terms {
        callers: Some(Vec::new()),
        ..halo::Terms::default()
    };
    halo::mock::ruled(&chain, OTHER_KEY, slot, the_network_sends_it_work);
    placed_anew(&chain, NODE, &USES, &[]);
    say(&chain, OWNER_KEY, NODE, "own");
    asks_at(&chain, neon, model_wire::TURN);
    assert!(asked_of(&chain, OTHER_KEY).is_empty());
    assert_eq!(asked_of(&chain, OWNER_KEY).len(), 1);

    let theirs = agent_of(&chain, OTHER_KEY, "Argon");
    asks_at(&chain, theirs, model_wire::TURN);
    assert_eq!(asked_of(&chain, OTHER_KEY).len(), 1);
    remove_as(&chain, OWNER_KEY, "anthropic", "own").unwrap();
    looks_again(&chain, RIVAL);
    assert_eq!(asked_of(&chain, OTHER_KEY).len(), 2, "no other is left");
}
