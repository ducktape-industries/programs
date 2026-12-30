//! What ends a request that nobody's answer ends: the vote it asks for passing, and the program
//! that asked a choice being renamed or removed.
use ::program::Work;
use ::program::within::Sealed;
use subscriber_trait::Announcement;
use valset_contract::{VoteCame, VoteEnd};

use super::*;

const VALSET: AccountNumber = 904;

fn voting() -> MockChain {
    let chain = chain();
    chain.register(&MockHost::role(abi::role::VALIDATORS), VALSET);
    chain
}

fn vote(op: u8) -> Target {
    Target::Vote {
        role: "egress".into(),
        op: vec![op],
    }
}

fn passed(chain: &MockChain, op: u8, refused: Option<&str>) {
    let decided = Op::Decided {
        role: "egress".into(),
        op: vec![op],
        refused: refused.map(str::to_owned),
    };
    let validators = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(validators, PROGRAM, &decided).unwrap();
}

#[test]
fn a_vote_that_passes_closes_its_request_for_who_has_not_answered_and_tells_its_asker() {
    let chain = voting();
    let n = ask(&chain, vote(7), vec![ORTHORY, EDDY, STRANGER]);
    let other = ask(&chain, vote(8), vec![EDDY]);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    passed(&chain, 7, None);
    assert_eq!(approval(&chain, n).state, State::Decided { refused: None });
    assert_eq!(status(&chain, n), Some(("Approved".into(), Tone::Good)));
    assert!(actions(&chain, n, STRANGER).is_empty());
    assert_eq!(listed(&chain, waiting(EDDY)), [other]);
    let outcome = b"it was approved, and its op applied".to_vec();
    assert_eq!(
        told(&chain, ASKER),
        [(Reason::Result, outcome, Actor::Account(VALSET))]
    );
    let words = worded(&chain, ASKER);
    assert_eq!(words.title, "What you asked for was approved");
    assert_eq!(words.body, "let tech write a file");
    answer(&chain, EDDY, Op::Ran { n }).unwrap();
    let ran = [(ORTHORY, Answered::Ran), (EDDY, Answered::Ran)];
    assert_eq!(answered(&chain, n), ran);
    assert_eq!(approval(&chain, n).state, State::Decided { refused: None });
    let late = answer(&chain, STRANGER, Op::Decline { n }).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE);
}

fn announced(program: &str, came: VoteCame) -> subscriber_trait::Op {
    let end = VoteEnd {
        role: "egress".into(),
        op: vec![7],
        came,
    };
    subscriber_trait::Op::Heard(Announcement {
        n: 1,
        addresses: vec![format!("{program}/vote/07")],
        kind: "voted".into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&end),
    })
}

#[test]
fn what_the_validators_program_announces_of_a_vote_ends_its_requests_and_nobody_elses_word_does() {
    let roles = roles();
    let chain = chain_of(MockHost::roles_and(
        roles,
        subscriptions_trait::NAME,
        subscriptions::PROGRAM,
    ));
    let validators = MockHost::role(abi::role::VALIDATORS);
    chain.register(&validators, VALSET);
    let n = ask(&chain, vote(7), vec![ORTHORY]);
    let heard_at = subscriptions::Query::Subscribers {
        address: format!("{validators}/vote"),
        page: PageRequest::default(),
    };
    let subscribers = chain.query(subscriptions::PROGRAM, &heard_at).unwrap();
    let subscriptions::Reply::Subscribers(subscribers) = subscribers else {
        panic!("{subscribers:?}");
    };
    assert_eq!(subscribers.items, [PROGRAM]);

    let hands = |op: &subscriber_trait::Op| {
        let seat = Origin::Program(subscriptions::PROGRAM.into());
        let sealed = Sealed::of::<subscriber_trait::Op>(op);
        chain.submit(seat, PROGRAM, &sealed).unwrap();
        approval(&chain, n).state
    };
    let why = || "no such change".to_owned();
    let refused = VoteCame::Refused { why: why() };
    assert_eq!(hands(&announced("probe", refused.clone())), State::Open);
    let dropped = VoteCame::Dropped { why: why() };
    assert_eq!(hands(&announced(&validators, dropped)), State::Open);
    let refused = announced(&validators, refused);
    let decided = State::Decided {
        refused: Some(why()),
    };
    assert_eq!(hands(&refused), decided);
    let last = told(&chain, ASKER).pop().map(|(_, _, actor)| actor);
    assert_eq!(last, Some(Actor::Account(VALSET)));
}

#[test]
fn a_vote_whose_op_was_refused_says_why_even_after_every_signer_answered() {
    let chain = voting();
    let n = ask(&chain, vote(7), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(status(&chain, n), Some(("Answered".into(), Tone::Quiet)));
    passed(&chain, 7, Some("no such change"));
    assert_eq!(status(&chain, n), Some(("Refused".into(), Tone::Danger)));
    let outcome = b"it was approved, and its op was refused: no such change".to_vec();
    let last = told(&chain, ASKER).pop();
    assert_eq!(
        last,
        Some((Reason::Result, outcome, Actor::Account(VALSET)))
    );
    let words = worded(&chain, ASKER);
    assert_eq!(
        words.title,
        "What you asked for was approved, and then refused"
    );
    assert_eq!(words.body, "no such change");
}

#[test]
fn only_the_validators_program_says_a_vote_passed_and_a_withdrawn_request_hears_nothing() {
    let chain = voting();
    let n = ask(&chain, vote(7), vec![ORTHORY]);
    let decided = Op::Decided {
        role: "egress".into(),
        op: vec![7],
        refused: None,
    };
    for sender in [signed(ORTHORY), Origin::Program("probe".into())] {
        let refused = chain.submit(sender, PROGRAM, &decided).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    answer(&chain, ASKER, Op::Withdraw { n }).unwrap();
    passed(&chain, 7, None);
    assert_eq!(approval(&chain, n).state, State::Withdrawn);
}

#[test]
fn more_requests_than_a_page_close_in_the_blocks_after() {
    let chain = voting();
    let asked = store::LISTED + 1;
    for _ in 0..asked {
        ask(&chain, vote(7), vec![ORTHORY]);
    }
    let host = chain.host(PROGRAM);
    let validators = MockHost::role(abi::role::VALIDATORS);
    let env = ::program::Env {
        origin: Origin::Program(validators),
        sender: Some(::program::Principal::Account(VALSET)),
        ..chain.env(PROGRAM)
    };
    host.take_emissions();
    let decided = Op::Decided {
        role: "egress".into(),
        op: vec![7],
        refused: None,
    };
    <Approvals as ::program::Program>::execute(&host.exec(env), decided.clone()).unwrap();
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    let sent = host.take_emissions();
    let booked: Vec<_> = sent
        .iter()
        .filter(|sent| sent.target == scheduler)
        .collect();
    let [booked] = booked.try_into().unwrap();
    let scheduler_contract::Op::Schedule {
        target, payload, ..
    } = abi::decode(&booked.payload).unwrap()
    else {
        panic!("approvals books the rest of the page")
    };
    assert_eq!((target.as_str(), payload), (PROGRAM, abi::encode(&decided)));
    assert_eq!(listed(&chain, waiting(ORTHORY)), [asked]);
}

#[test]
fn an_open_vote_request_from_before_the_list_is_indexed_and_closes() {
    let chain = voting();
    let n = ask(&chain, vote(7), vec![ORTHORY]);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    for unlisted in crate::state::VOTES.all(&ctx).unwrap() {
        crate::state::VOTES.remove(&ctx, &unlisted);
    }
    passed(&chain, 7, None);
    assert_eq!(approval(&chain, n).state, State::Open);
    let page = PageRequest::default();
    let ctx = host.exec(chain.env(PROGRAM));
    crate::rules::index_history_page(&ctx, &page).unwrap();
    passed(&chain, 7, None);
    assert_eq!(approval(&chain, n).state, State::Decided { refused: None });
}

#[test]
fn a_choice_follows_its_renamed_program() {
    let mut chain = voting();
    let n: u64 = abi::decode(&from_probe(&chain, &asked_choice("7")).unwrap()).unwrap();
    chain.register("o/probe", 905);
    chain.seat::<Approvals>("o/probe");
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    <Approvals as ::program::Program>::renamed(&ctx, "probe", "o/probe").unwrap();
    let [approve, _] = actions(&chain, n, ORTHORY).try_into().unwrap();
    assert_eq!(approve.sends[0].program, "o/probe");
    let renamed = Origin::Program("o/probe".into());
    chain.submit(renamed, PROGRAM, &settled(ORTHORY)).unwrap();
    assert_eq!(approval(&chain, n).state, State::Closed);
}

#[test]
fn a_rename_is_the_same_work_however_many_choices_are_open() {
    let work = |choices: u64| {
        let chain = voting();
        for choice in 0..choices {
            from_probe(&chain, &asked_choice(&choice.to_string())).unwrap();
        }
        let host = chain.host(PROGRAM);
        host.borrow_mut().work = Work::default();
        let ctx = host.exec(chain.env(PROGRAM));
        <Approvals as ::program::Program>::renamed(&ctx, "probe", "o/probe").unwrap();
        host.borrow().work
    };
    assert_eq!(work(1), work(50));
}

#[test]
fn a_choice_of_a_program_that_no_longer_runs_can_be_declined() {
    let chain = voting();
    let n: u64 = abi::decode(&from_probe(&chain, &asked_choice("7")).unwrap()).unwrap();
    chain.host(PROGRAM).borrow_mut().siblings.remove("probe");
    let [decline] = actions(&chain, n, ORTHORY).try_into().unwrap();
    assert_eq!(decline.label, "Decline");
    let ran = answer(&chain, ORTHORY, Op::Ran { n }).unwrap_err();
    assert_eq!(ran.code, code::INVALID_INPUT);
    answer(&chain, ORTHORY, Op::Decline { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Closed);
    assert!(listed(&chain, waiting(ORTHORY)).is_empty());
    from_probe(&chain, &asked_choice("7")).unwrap();
}
