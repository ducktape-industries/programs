//! Approvals on a `MockChain` beside attribution: asking, each signer's answer, what each answer
//! tells the asker, and what a link shows and offers.
use ::program::preview::PreviewBody;
use ::program::within::Sealed;
use ::program::{AccountNumber, Error, MockChain, MockHost, Origin, Program, QueryCtx, code};
use abi::open::Open;
use approvals_trait::Settled;
use attribution::{Actor, Attribution, Object, Reason, Source};
use validators_role::Voter;

use crate::{
    Answered, Approval, Approvals, LinkAction, LinkStatus, Op, OpenRequest, PROGRAM, PageRequest,
    Query, Reply, State, Target, Tone,
};

mod ahead;
mod announced;
mod decisions;
mod deeds;
mod ends;
mod history;
mod origins;
mod panels;
mod passed_on;
mod reads;
mod several;
mod standings;
mod suggestions;
mod two_writers;
mod votes;

const ASKER: AccountNumber = 21;
const ORTHORY: AccountNumber = 15;
const EDDY: AccountNumber = 18;
const STRANGER: AccountNumber = 99;
const PROBE: AccountNumber = 903;
const COMPUTER: AccountNumber = 35;
const RAN_BY_15: &str = "ran by 15: they sent the op themselves and recorded that it applied, so it is done and there is nothing left for you to send";
const TASK: &str = "duck://example-0a1b2c3d/@ducktape-industries/task/7";

fn key(account: AccountNumber) -> Vec<u8> {
    vec![account as u8; 32]
}

fn signed(account: AccountNumber) -> Origin {
    Origin::Signed(key(account))
}

struct Validators;

impl Program for Validators {
    const NAME: &'static str = "valset";
    type Op = ();
    type Query = validators_role::Query;
    type Reply = validators_role::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let validators_role::Query::Voters = query else {
            panic!("approvals asks only who votes for the validators");
        };
        let people = [ORTHORY, EDDY, STRANGER].map(|person| (person, person));
        let voters = people.into_iter().chain([(COMPUTER, ORTHORY)]);
        let voters = voters.map(|(computer, votes)| {
            Open::of(&Voter {
                key: key(computer),
                computer: Some(computer),
                votes: Some(votes),
            })
        });
        Ok(validators_role::Reply::Voters(voters.collect()))
    }
}

fn roles() -> ::program::Roles {
    MockHost::roles_and(
        MockHost::roles_with(abi::role::APPROVALS, PROGRAM),
        notifications_trait::NAME,
        attribution::PROGRAM,
    )
}

fn chain() -> MockChain {
    chain_of(roles())
}

fn chain_of(roles: ::program::Roles) -> MockChain {
    let mut chain = MockChain::founded(roles);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.register(subscriptions::PROGRAM, 906);
    chain.seat::<Approvals>(PROGRAM);
    chain.seat::<Attribution>(attribution::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<Validators>(&MockHost::role(abi::role::VALIDATORS));
    chain.register(PROGRAM, 900);
    chain.register(attribution::PROGRAM, 902);
    chain.register("probe", PROBE);
    chain.seat::<Approvals>("probe");
    for account in [ASKER, ORTHORY, EDDY, STRANGER] {
        chain.hold(key(account), account);
    }
    identity_role::mock::answer_identity(&chain);
    chain
}

fn probe() -> Target {
    Target::Op {
        program: "probe".into(),
        payload: vec![1],
    }
}

fn choice(key: &str) -> Target {
    Target::Choice {
        program: "probe".into(),
        key: key.into(),
        approve: vec![1],
        decline: vec![2],
    }
}

fn asked_choice(key: &str) -> Op {
    Op::Ask {
        target: choice(key),
        why: "a phone asks for github".into(),
        signers: vec![ORTHORY],
    }
}

fn from_probe(chain: &MockChain, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Program("probe".into()), PROGRAM, op)
}

fn settled(by: AccountNumber) -> Op {
    Op::Settle {
        key: "7".into(),
        by,
        approved: true,
    }
}

fn ask(chain: &MockChain, target: Target, signers: Vec<AccountNumber>) -> u64 {
    let asked = Op::AskFrom {
        target,
        why: "let tech write a file".into(),
        signers,
        from: TASK.into(),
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
        object: Object::new(crate::OBJECT, n.to_string()).unwrap(),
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

fn told(chain: &MockChain, recipient: AccountNumber) -> Vec<(Reason, Vec<u8>, Actor)> {
    let asked = attribution::Query::Notices {
        recipient,
        after: 0,
        page: PageRequest::default(),
    };
    match chain.query(attribution::PROGRAM, &asked).unwrap() {
        attribution::Reply::Notices(page) => page
            .items
            .into_iter()
            .map(|notice| {
                (
                    notice.change.reason,
                    notice.change.detail,
                    notice.change.actor,
                )
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn waiting(signer: AccountNumber) -> Query {
    Query::Waiting {
        signer,
        page: PageRequest::default(),
    }
}

fn waiting_for(chain: &MockChain, signer: AccountNumber) -> Vec<OpenRequest> {
    let page = PageRequest::default();
    let asked = Query::WaitingFor { signer, page };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Requests(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_list_of_what_waits_is_as_heavy_as_its_words_and_not_as_its_ops() {
    let chain = chain();
    let heavy = Target::Op {
        program: "files".into(),
        payload: vec![0; 1_000_000],
    };
    let n = ask(&chain, heavy, vec![ORTHORY]);
    let waits = waiting_for(&chain, ORTHORY);
    assert_eq!(waits.iter().map(|it| it.n).collect::<Vec<_>>(), [n]);
    assert_eq!(waits[0].asker, ASKER);
    assert_eq!(waits[0].why, approval(&chain, n).why);
    assert!(abi::encode(&waits).len() < 1_000);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert!(waiting_for(&chain, ORTHORY).is_empty());
}

#[test]
fn a_signer_records_the_run_and_the_asker_hears_it() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(reasons_to(&chain, n, ORTHORY), [Reason::Mention]);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    let approval = approval(&chain, n);
    assert_eq!(approval.state, State::Closed);
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Ran)]);
    assert_eq!(
        reasons_to(&chain, n, ASKER),
        [Reason::Authorship, Reason::Result]
    );
    assert!(reasons_to(&chain, n, ORTHORY).is_empty());
}

#[test]
fn each_change_is_told_as_the_account_whose_op_made_it() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(
        told(&chain, ORTHORY),
        [(Reason::Mention, Vec::new(), Actor::Account(ASKER))]
    );
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(
        told(&chain, ASKER),
        [(
            Reason::Result,
            RAN_BY_15.as_bytes().to_vec(),
            Actor::Account(ORTHORY)
        )]
    );
}

#[test]
fn a_vote_tells_its_asker_the_outcome_once_every_signer_answered() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    let n = ask(&chain, vote, vec![ORTHORY, EDDY]);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(reasons_to(&chain, n, ASKER), [Reason::Authorship]);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(
        told(&chain, ASKER),
        [(
            Reason::Result,
            b"ran by 15, declined by 18".to_vec(),
            Actor::Account(EDDY)
        )]
    );
}

#[test]
fn only_a_signer_still_to_answer_answers_an_open_request() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY, EDDY]);
    let refused = |by, op| answer(&chain, by, op).unwrap_err().code;
    assert_eq!(refused(STRANGER, Op::Ran { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ASKER, Op::Decline { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ORTHORY, Op::Withdraw { n }), code::UNAUTHORIZED);
    assert_eq!(refused(ORTHORY, Op::Ran { n: n + 1 }), code::NOT_FOUND);
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    assert_eq!(answered(&chain, n), [(EDDY, Answered::Declined)]);
    assert_eq!(approval(&chain, n).state, State::Closed);
    assert_eq!(refused(ORTHORY, Op::Ran { n }), code::WRONG_STATE);
    assert_eq!(refused(ASKER, Op::Withdraw { n }), code::WRONG_STATE);
}

#[test]
fn a_vote_takes_every_signers_answer_and_each_casts_their_own() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    chain.at(5, 0);
    let n = ask(&chain, vote, vec![ORTHORY, EDDY]);
    chain.at(9, 0);
    let cast = abi::encode(&validators_role::Op::VoteSince {
        motion: validators_role::Motion::Role {
            role: "egress".into(),
            op: vec![7],
        },
        since: 4,
    });
    let [approve, _] = actions(&chain, n, EDDY).try_into().unwrap();
    assert_eq!(
        (approve.sends[0].program.as_str(), &approve.sends[0].op),
        ("valset", &cast)
    );
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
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
    assert_eq!(
        preview.body,
        PreviewBody::Op {
            program: "valset".into(),
            payload: cast,
        }
    );
}

#[test]
fn a_request_waits_on_its_signers_until_it_closes_and_stays_with_its_asker() {
    let chain = chain();
    let first = ask(&chain, probe(), vec![ORTHORY, EDDY]);
    let second = ask(&chain, probe(), vec![EDDY]);
    assert_eq!(listed(&chain, waiting(ORTHORY)), [first]);
    assert_eq!(listed(&chain, waiting(EDDY)), [first, second]);
    answer(&chain, ORTHORY, Op::Ran { n: first }).unwrap();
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
    let n = ask(&chain, probe(), vec![ORTHORY]);
    type Sends = Vec<(String, Vec<(String, Vec<u8>)>)>;
    let sends = |actions: Vec<LinkAction>| -> Sends {
        actions
            .into_iter()
            .map(|action| {
                let ops = action.sends.into_iter().map(|send| (send.program, send.op));
                (action.label, ops.collect())
            })
            .collect()
    };
    let here = |op: Op| (PROGRAM.to_owned(), abi::encode(&op));
    let run = ("probe".to_owned(), vec![1]);
    assert_eq!(
        sends(actions(&chain, n, ORTHORY)),
        [
            ("Approve".into(), vec![run.clone(), here(Op::Ran { n })]),
            ("Decline".into(), vec![here(Op::Decline { n })])
        ]
    );
    assert_eq!(
        sends(actions(&chain, n, ASKER)),
        [("Withdraw".into(), vec![here(Op::Withdraw { n })])]
    );
    assert!(actions(&chain, n, STRANGER).is_empty());
    assert!(actions(&chain, n + 1, ORTHORY).is_empty());
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert!(actions(&chain, n, ORTHORY).is_empty());
    assert!(actions(&chain, n, ASKER).is_empty());
    let own = ask(&chain, probe(), vec![ASKER, ORTHORY]);
    assert_eq!(
        sends(actions(&chain, own, ASKER)),
        [
            ("Approve".into(), vec![run, here(Op::Ran { n: own })]),
            ("Decline".into(), vec![here(Op::Decline { n: own })]),
            ("Withdraw".into(), vec![here(Op::Withdraw { n: own })])
        ]
    );
    let of_themselves = ask(&chain, probe(), vec![ASKER]);
    let offered = actions(&chain, of_themselves, ASKER).into_iter();
    let offered: Vec<String> = offered.map(|action| action.label).collect();
    assert_eq!(offered, ["Approve", "Decline"]);
}

#[test]
fn a_request_names_signers_and_an_op_of_another_program() {
    let chain = chain();
    let ask_for = |target, signers| {
        let asked = Op::AskFrom {
            target,
            why: String::new(),
            signers,
            from: TASK.into(),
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
    assert_eq!(ask_for(probe(), Vec::new()), code::INVALID_INPUT);
}

fn status(chain: &MockChain, n: u64) -> Option<(String, Tone)> {
    let asked = Query::LinkStatus {
        path: vec![n.to_string()],
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkStatus(status) => status.map(|LinkStatus { word, tone }| (word, tone)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_link_says_how_its_request_stands_once_answered() {
    let chain = chain();
    let word = |word: &str, tone| Some((word.to_owned(), tone));
    let ran = ask(&chain, probe(), vec![ORTHORY]);
    assert_eq!(status(&chain, ran), None);
    answer(&chain, ORTHORY, Op::Ran { n: ran }).unwrap();
    assert_eq!(status(&chain, ran), word("Approved", Tone::Good));
    let declined = ask(&chain, probe(), vec![ORTHORY]);
    answer(&chain, ORTHORY, Op::Decline { n: declined }).unwrap();
    assert_eq!(status(&chain, declined), word("Declined", Tone::Danger));
    let withdrawn = ask(&chain, probe(), vec![ORTHORY]);
    answer(&chain, ASKER, Op::Withdraw { n: withdrawn }).unwrap();
    assert_eq!(status(&chain, withdrawn), word("Withdrawn", Tone::Quiet));
    assert_eq!(status(&chain, withdrawn + 1), None);
    let preview = match chain
        .query(
            PROGRAM,
            &Query::LinkPreview {
                path: vec![ran.to_string()],
                lines: 5,
            },
        )
        .unwrap()
    {
        Reply::LinkPreview(Some(preview)) => preview,
        other => panic!("{other:?}"),
    };
    assert_eq!(preview.title, "let tech write a file");
    assert_eq!(preview.caption, "Asked by account 21 · run by account 15");
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Ask",
            "-",
            "Decline",
            "Withdraw",
            "Ran",
            "-",
            "Settle",
            "WithdrawChoice",
            "Decided",
            "CarryOn",
            "AskFrom",
            "Voted",
            "PassOn",
            "RanAs",
            "AskDecision",
            "AnswerDecision",
            "AnsweredAt",
            "TellEarlier",
        ]
    );
}

#[test]
fn only_its_program_asks_a_choice_and_one_at_a_time_a_key() {
    let chain = chain();
    let refused = chain.submit(signed(STRANGER), PROGRAM, &asked_choice("7"));
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    from_probe(&chain, &asked_choice("7")).unwrap();
    let again = from_probe(&chain, &asked_choice("7")).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
}

type Offered = Vec<(String, Vec<(String, Vec<u8>)>)>;

#[test]
fn a_choice_offers_its_programs_two_ops_and_that_program_settles_it() {
    let chain = chain();
    let n: u64 = abi::decode(&from_probe(&chain, &asked_choice("7")).unwrap()).unwrap();
    let offered: Offered = actions(&chain, n, ORTHORY)
        .into_iter()
        .map(|action| {
            let sends = action.sends.into_iter().map(|sent| (sent.program, sent.op));
            (action.label, sends.collect())
        })
        .collect();
    let probe = |op: u8| vec![("probe".to_owned(), vec![op])];
    assert_eq!(
        offered,
        [
            ("Approve".to_owned(), probe(1)),
            ("Decline".to_owned(), probe(2))
        ]
    );
    let refused = |by, op| answer(&chain, by, op).unwrap_err().code;
    assert_eq!(refused(ORTHORY, Op::Ran { n }), code::INVALID_INPUT);
    assert_eq!(refused(ORTHORY, Op::Decline { n }), code::INVALID_INPUT);
    assert_eq!(refused(ORTHORY, settled(ORTHORY)), code::UNAUTHORIZED);
    let by_stranger = from_probe(&chain, &settled(STRANGER)).unwrap_err();
    assert_eq!(by_stranger.code, code::UNAUTHORIZED);
    from_probe(&chain, &settled(ORTHORY)).unwrap();
    assert_eq!(approval(&chain, n).state, State::Closed);
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Approved)]);
    assert!(listed(&chain, waiting(ORTHORY)).is_empty());
    let status = Query::LinkStatus {
        path: vec![n.to_string()],
    };
    match chain.query(PROGRAM, &status).unwrap() {
        Reply::LinkStatus(Some(status)) => assert_eq!(status.word, "Approved"),
        other => panic!("{other:?}"),
    }
    from_probe(&chain, &settled(ORTHORY)).unwrap();
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Approved)]);
    from_probe(&chain, &asked_choice("7")).unwrap();
}

#[test]
fn its_program_takes_back_a_choice() {
    let chain = chain();
    let n: u64 = abi::decode(&from_probe(&chain, &asked_choice("7")).unwrap()).unwrap();
    let taken_back = Op::WithdrawChoice { key: "7".into() };
    from_probe(&chain, &taken_back).unwrap();
    assert_eq!(approval(&chain, n).state, State::Withdrawn);
    assert!(listed(&chain, waiting(ORTHORY)).is_empty());
    from_probe(&chain, &taken_back).unwrap();
    assert_eq!(approval(&chain, n).state, State::Withdrawn);
    let unasked = Op::WithdrawChoice { key: "8".into() };
    from_probe(&chain, &unasked).unwrap();
}

#[test]
fn a_programs_choice_is_found_by_its_key_while_it_waits() {
    let chain = chain();
    let found = |program: &str, key: &str| {
        let asked = Query::Choice {
            program: program.into(),
            key: key.into(),
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::Choice(n) => n,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(found("probe", "7"), None);
    let asks = |key: &str| {
        let made = from_probe(&chain, &asked_choice(key)).unwrap();
        abi::decode::<u64>(&made).unwrap()
    };
    let (seventh, eighth) = (asks("7"), asks("8"));
    assert_eq!(found("probe", "7"), Some(seventh));
    assert_eq!(found("probe", "8"), Some(eighth));
    assert_eq!(found("another", "7"), None);
    from_probe(&chain, &settled(ORTHORY)).unwrap();
    assert_eq!(found("probe", "7"), None, "settled");
    let taken_back = Op::WithdrawChoice { key: "8".into() };
    from_probe(&chain, &taken_back).unwrap();
    assert_eq!(found("probe", "8"), None, "withdrawn");
}

fn worded(chain: &MockChain, recipient: AccountNumber) -> attribution::Words {
    let asked = attribution::Query::LiveNotices {
        recipient,
        page: attribution::PageRequest::first(1),
    };
    let read = chain.query(attribution::PROGRAM, &asked).unwrap();
    let attribution::Reply::Notices(notices) = read else {
        panic!("LiveNotices answers Notices");
    };
    let seq = notices.items[0].change.seq;
    let asked = attribution::Query::Worded { seq };
    let read = chain.query(attribution::PROGRAM, &asked).unwrap();
    let attribution::Reply::Worded(Some(worded)) = read else {
        panic!("Worded answers the notice");
    };
    worded.words.unwrap()
}

#[test]
fn a_signers_notice_says_who_asks_and_the_askers_says_who_answered() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![EDDY]);
    let asks = worded(&chain, EDDY);
    assert_eq!(asks.title, format!("account {ASKER} asks you to approve"));
    assert_eq!(asks.body, "let tech write a file");
    assert!(asks.waits, "only the signer can answer it");
    assert_eq!(asks.link, ducklink::path(PROGRAM, &[&n.to_string()]));
    answer(&chain, EDDY, Op::Decline { n }).unwrap();
    let told = worded(&chain, ASKER);
    assert_eq!(
        told.title,
        format!("account {EDDY} declined what you asked")
    );
    assert_eq!(told.link, asks.link);
    assert!(!told.waits);
}

#[test]
fn an_op_a_program_needs_signed_is_asked_of_the_person_as_any_other() {
    let chain = chain();
    let to_sign = approvals_trait::Op::AskToSign(approvals_trait::ToSign {
        target: approvals_trait::Target::Op {
            program: "probe".into(),
            op: vec![7],
        },
        why: "let the command start again".into(),
        signers: vec![EDDY],
        from: TASK.into(),
    });
    let to_sign = Sealed::of::<approvals_trait::Op>(&to_sign);
    let asked = chain.submit(Origin::Program("probe".into()), PROGRAM, &to_sign);
    let n = abi::decode::<u64>(&asked.unwrap()).unwrap();
    let target = Target::Op {
        program: "probe".into(),
        payload: vec![7],
    };
    assert_eq!(approval(&chain, n).target, target);
    answer(&chain, EDDY, Op::Ran { n }).unwrap();
    assert_eq!(answered(&chain, n), [(EDDY, Answered::Ran)]);
}

#[test]
fn a_choice_asked_by_the_trait_is_the_askers_own_and_ends_as_it_says() {
    let chain = chain();
    let by_trait = |op: &approvals_trait::Op| {
        let asked = Sealed::of::<approvals_trait::Op>(op);
        chain.submit(Origin::Program("probe".into()), PROGRAM, &asked)
    };
    let asked = approvals_trait::Op::Ask(approvals_trait::Choice {
        key: "7".into(),
        approve: vec![1],
        decline: vec![2],
        why: "a phone asks for github".into(),
        signers: vec![ORTHORY],
        from: Some(TASK.into()),
    });
    let open = || {
        let asked = approvals_trait::Query::Open {
            program: "probe".into(),
            key: "7".into(),
        };
        let asked = Sealed::of::<approvals_trait::Op>(&asked);
        let approvals_trait::Reply::Open(open) = chain.query(PROGRAM, &asked).unwrap();
        open.map(approvals_trait::Number::get)
    };
    assert_eq!(open(), None);
    let n = abi::decode::<u64>(&by_trait(&asked).unwrap()).unwrap();
    assert_eq!(open(), Some(n));
    assert_eq!(approval(&chain, n).target, choice("7"));
    let outsider = Sealed::of::<approvals_trait::Op>(&asked);
    let refused = chain.submit(signed(ASKER), PROGRAM, &outsider).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let settled = |settled| approvals_trait::Op::Settle {
        key: "7".into(),
        settled,
    };
    by_trait(&settled(Settled::Approved { by: ORTHORY })).unwrap();
    assert_eq!(answered(&chain, n), [(ORTHORY, Answered::Approved)]);
    assert_eq!(open(), None);
    let again = abi::decode::<u64>(&by_trait(&asked).unwrap()).unwrap();
    by_trait(&settled(Settled::TakenBack)).unwrap();
    assert_eq!(approval(&chain, again).state, State::Withdrawn);
}

#[test]
fn recording_the_result_is_not_a_second_request_to_run_it() {
    let plain = crate::describe(&Op::Ran { n: 2 });
    assert_eq!(plain.title, "Mark request 2 as completed");
    let empty = Op::RanAs {
        n: 2,
        called: vec![],
    };
    assert_eq!(crate::describe(&empty), plain);
    let named = Op::RanAs {
        n: 2,
        called: vec![crate::Called {
            program: abi::role::IDENTITY.into(),
            path: vec!["9".into()],
            name: "scout".into(),
        }],
    };
    let said = crate::describe(&named);
    assert_eq!(said.title, plain.title);
    assert_eq!(said.fields[0].label, "Names shown");
}
