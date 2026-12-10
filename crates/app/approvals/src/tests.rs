//! Approvals on a `MockChain` beside attribution and a probe that records who sent it each op:
//! asking, each signer's answer, the op an approval sends as its signer, and what a link shows.
use ::program::preview::PreviewBody;
use ::program::{
    AccountNumber, Error, ExecCtx, MockChain, MockHost, Origin, Principal, Program, QueryCtx, code,
};
use attribution::{Attribution, Object, Reason, Source};

use crate::{
    Answered, Approval, Approvals, LinkAction, Op, PROGRAM, PageRequest, Query, Reply, State,
    Target,
};

const ASKER: AccountNumber = 21;
const ORTHORY: AccountNumber = 15;
const EDDY: AccountNumber = 18;
const STRANGER: AccountNumber = 99;

struct Probe;

type Seen = Vec<(Option<AccountNumber>, Origin)>;

impl Program for Probe {
    const NAME: &'static str = "probe";
    type Op = bool;
    type Query = ();
    type Reply = Seen;

    fn execute(ctx: &ExecCtx, refuses: bool) -> Result<(), Error> {
        if refuses {
            return Err(Error::new(code::WRONG_STATE, "the probe refuses"));
        }
        let env = ctx.env();
        let mut seen: Seen = ctx.record("seen")?.unwrap_or_default();
        seen.push((
            env.sender.as_ref().and_then(Principal::account),
            env.origin.clone(),
        ));
        ctx.put("seen", &seen);
        Ok(())
    }

    fn query(ctx: &QueryCtx, _: ()) -> Result<Seen, Error> {
        Ok(ctx.record("seen")?.unwrap_or_default())
    }
}

fn key(account: AccountNumber) -> Vec<u8> {
    vec![account as u8; 32]
}

fn signed(account: AccountNumber) -> Origin {
    Origin::Signed(key(account))
}

fn chain() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles_with(abi::role::APPROVALS, PROGRAM));
    chain.seat::<Approvals>(PROGRAM);
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.seat::<Probe>("probe");
    chain.register(PROGRAM, 900);
    chain.register(attribution::PROGRAM, 902);
    chain.register("probe", 903);
    for account in [ASKER, ORTHORY, EDDY, STRANGER] {
        chain.hold(key(account), account);
    }
    identity_contract::mock::answer_identity(&chain);
    chain
}

fn probe(refuses: bool) -> Target {
    Target::Op {
        program: "probe".into(),
        payload: abi::encode(&refuses),
    }
}

fn ask(chain: &MockChain, target: Target, signers: Vec<AccountNumber>) -> u64 {
    let asked = Op::Ask {
        target,
        why: "let tech write a file".into(),
        signers,
    };
    abi::decode(&chain.submit(signed(ASKER), PROGRAM, &asked).unwrap()).unwrap()
}

fn answer(chain: &MockChain, by: AccountNumber, op: Op) -> Result<Vec<u8>, Error> {
    chain.submit(signed(by), PROGRAM, &op)
}

fn approval(chain: &MockChain, n: u64) -> Approval {
    match chain.query(PROGRAM, &Query::Approval { n }).unwrap() {
        Reply::Approval(Some(approval)) => approval,
        other => panic!("{other:?}"),
    }
}

fn answered(chain: &MockChain, n: u64) -> Vec<(AccountNumber, Answered)> {
    approval(chain, n)
        .answers
        .into_iter()
        .map(|answer| (answer.by, answer.answered))
        .collect()
}

fn listed(chain: &MockChain, query: Query) -> Vec<u64> {
    match chain.query(PROGRAM, &query).unwrap() {
        Reply::Approvals(page) => page.items.into_iter().map(|approval| approval.n).collect(),
        other => panic!("{other:?}"),
    }
}

fn actions(chain: &MockChain, n: u64, reader: AccountNumber) -> Vec<LinkAction> {
    let asked = Query::LinkActions {
        path: vec![n.to_string()],
        reader,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkActions(actions) => actions,
        other => panic!("{other:?}"),
    }
}

fn reasons_to(chain: &MockChain, n: u64, recipient: AccountNumber) -> Vec<Reason> {
    let source = Source {
        program: PROGRAM.into(),
        object: Object {
            kind: crate::OBJECT.into(),
            id: n.to_string(),
        },
    };
    match chain
        .query(
            attribution::PROGRAM,
            &attribution::Query::Relations { source },
        )
        .unwrap()
    {
        attribution::Reply::Relations(Some(relations)) => relations
            .relations
            .into_iter()
            .filter(|relation| relation.recipient == recipient)
            .map(|relation| relation.reason)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_approval_sends_its_op_as_the_signer_in_the_frame_they_signed() {
    let chain = chain();
    let n = ask(&chain, probe(false), vec![ORTHORY]);
    assert_eq!(reasons_to(&chain, n, ORTHORY), [Reason::Mention]);
    answer(&chain, ORTHORY, Op::Approve { n }).unwrap();
    let seen: Seen = chain.query("probe", &()).unwrap();
    assert_eq!(seen, [(Some(ORTHORY), signed(ORTHORY))]);
    let approval = approval(&chain, n);
    assert_eq!(approval.state, State::Closed);
    assert!(matches!(
        approval.answers.as_slice(),
        [answer] if answer.by == ORTHORY && matches!(answer.answered, Answered::Applied { .. })
    ));
    assert_eq!(
        reasons_to(&chain, n, ASKER),
        [Reason::Authorship, Reason::Defined("applied".into())]
    );
    assert!(reasons_to(&chain, n, ORTHORY).is_empty());
}

#[test]
fn a_refused_op_is_kept_as_the_signers_failed_answer() {
    let chain = chain();
    let n = ask(&chain, probe(true), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Approve { n }).unwrap();
    let seen: Seen = chain.query("probe", &()).unwrap();
    assert!(seen.is_empty());
    let answers = answered(&chain, n);
    let [(by, Answered::Failed { why })] = answers.as_slice() else {
        panic!("{answers:?}");
    };
    assert_eq!(*by, ORTHORY);
    assert!(why.contains("the probe refuses"), "{why}");
    assert_eq!(approval(&chain, n).state, State::Closed);
}

#[test]
fn only_a_signer_still_to_answer_answers_an_open_request() {
    let chain = chain();
    let n = ask(&chain, probe(false), vec![ORTHORY, EDDY]);
    let refused = |by, op| answer(&chain, by, op).unwrap_err().code;
    assert_eq!(refused(STRANGER, Op::Approve { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ASKER, Op::Decline { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ORTHORY, Op::Withdraw { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ORTHORY, Op::Approve { n: n + 1 }), code::NOT_FOUND);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(answered(&chain, n), [(EDDY, Answered::Declined)]);
    assert_eq!(approval(&chain, n).state, State::Closed);
    assert_eq!(refused(ORTHORY, Op::Approve { n }), code::WRONG_STATE);
    assert_eq!(refused(ASKER, Op::Withdraw { n }), code::WRONG_STATE);
    let seen: Seen = chain.query("probe", &()).unwrap();
    assert!(seen.is_empty());
}

#[test]
fn an_approval_sent_through_another_program_is_refused() {
    let chain = chain();
    let n = ask(&chain, probe(false), vec![900]);
    let from_a_program = chain
        .submit(Origin::Program(PROGRAM.into()), PROGRAM, &Op::Approve { n })
        .unwrap_err();
    assert_eq!(from_a_program.code, code::UNAUTHORIZED);
    assert_eq!(approval(&chain, n).state, State::Open);
}

#[test]
fn a_vote_takes_every_signers_answer_and_each_casts_their_own() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let n = ask(&chain, vote, vec![ORTHORY, EDDY]);
    answer(&chain, ORTHORY, Op::Approve { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Open);
    assert!(listed(&chain, waiting(ORTHORY)).is_empty());
    assert_eq!(listed(&chain, waiting(EDDY)), [n]);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(approval(&chain, n).state, State::Closed);
    let preview = match chain
        .query(
            PROGRAM,
            &Query::LinkPreview {
                path: vec![n.to_string()],
                lines: 5,
            },
        )
        .unwrap()
    {
        Reply::LinkPreview(Some(preview)) => preview,
        other => panic!("{other:?}"),
    };
    let cast = valset_contract::Op::Vote(valset_contract::Motion::Role {
        role: "egress".into(),
        op: vec![7],
    });
    assert_eq!(
        preview.body,
        PreviewBody::Op {
            program: "valset".into(),
            payload: abi::encode(&cast),
        }
    );
}

fn waiting(signer: AccountNumber) -> Query {
    Query::Waiting {
        signer,
        page: PageRequest::default(),
    }
}

#[test]
fn a_request_waits_on_its_signers_until_it_closes_and_stays_with_its_asker() {
    let chain = chain();
    let first = ask(&chain, probe(false), vec![ORTHORY, EDDY]);
    let second = ask(&chain, probe(false), vec![EDDY]);
    assert_eq!(listed(&chain, waiting(ORTHORY)), [first]);
    assert_eq!(listed(&chain, waiting(EDDY)), [first, second]);
    answer(&chain, ORTHORY, Op::Approve { n: first }).unwrap();
    assert!(listed(&chain, waiting(ORTHORY)).is_empty());
    assert_eq!(listed(&chain, waiting(EDDY)), [second]);
    chain
        .submit(signed(ASKER), PROGRAM, &Op::Withdraw { n: second })
        .unwrap();
    assert_eq!(approval(&chain, second).state, State::Withdrawn);
    assert!(listed(&chain, waiting(EDDY)).is_empty());
    let asked = Query::Asked {
        by: ASKER,
        page: PageRequest::default(),
    };
    assert_eq!(listed(&chain, asked), [first, second]);
}

#[test]
fn a_link_offers_each_reader_what_they_may_do_now() {
    let chain = chain();
    let n = ask(&chain, probe(false), vec![ORTHORY]);
    let labels = |actions: Vec<LinkAction>| -> Vec<(String, Op)> {
        actions
            .into_iter()
            .map(|action| (action.label, abi::decode(&action.op).unwrap()))
            .collect()
    };
    assert_eq!(
        labels(actions(&chain, n, ORTHORY)),
        [
            ("Approve".into(), Op::Approve { n }),
            ("Decline".into(), Op::Decline { n })
        ]
    );
    assert_eq!(
        labels(actions(&chain, n, ASKER)),
        [("Withdraw".into(), Op::Withdraw { n })]
    );
    assert!(actions(&chain, n, STRANGER).is_empty());
    assert!(actions(&chain, n + 1, ORTHORY).is_empty());
    answer(&chain, ORTHORY, Op::Approve { n }).unwrap();
    assert!(actions(&chain, n, ORTHORY).is_empty());
    assert!(actions(&chain, n, ASKER).is_empty());
    let own = ask(&chain, probe(false), vec![ASKER, ORTHORY]);
    assert_eq!(
        labels(actions(&chain, own, ASKER)),
        [
            ("Approve".into(), Op::Approve { n: own }),
            ("Decline".into(), Op::Decline { n: own }),
            ("Withdraw".into(), Op::Withdraw { n: own })
        ]
    );
}

#[test]
fn a_request_names_signers_and_an_op_of_another_program() {
    let chain = chain();
    let ask_for = |target, signers| {
        let asked = Op::Ask {
            target,
            why: String::new(),
            signers,
        };
        chain
            .submit(signed(ASKER), PROGRAM, &asked)
            .unwrap_err()
            .code
    };
    let itself = Target::Op {
        program: PROGRAM.into(),
        payload: abi::encode(&Op::Withdraw { n: 1 }),
    };
    assert_eq!(ask_for(itself, vec![ORTHORY]), code::INVALID_INPUT);
    assert_eq!(ask_for(probe(false), Vec::new()), code::INVALID_INPUT);
}
