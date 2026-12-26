use super::*;
use contract::handed::{Code, Done, Work};

fn work() -> Work {
    Work {
        prompt: "Which of these tests reads a clock?".into(),
        model: "gemini-4-hydrogen-high".into(),
        code: Some(Code {
            remote: "duck://pond-00000000/@ducktape-industries/forge/tools".into(),
            node: None,
            commit: "a".repeat(40),
        }),
    }
}

fn hand(chain: &MockChain, owner: u64, delivery: Delivery) {
    let op = Op::Hand {
        owner,
        work: work(),
        delivery,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &Fake::Call(op))
        .unwrap();
}

fn signed_in(chain: &MockChain, node: [u8; 32], name: &str) -> u64 {
    let add = Op::Add {
        node: node.to_vec(),
        name: name.into(),
        base: handed::BASE.into(),
        kind: Kind::Grant,
        sealed: b"sealed".to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &add)
        .unwrap();
    took(chain, node, handed::PROVIDER, name, State::Ready).unwrap();
    account_of(chain, OWNER_KEY)
}

fn kept_work(chain: &MockChain, id: u64) -> Option<Work> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    WORKS.get(&ctx, &id).unwrap()
}

fn refusal(chain: &MockChain) -> String {
    let last = answers(chain, HARNESS).pop().unwrap();
    format!("{:?}", last.unwrap_err())
}

#[test]
fn work_goes_to_its_owners_account_and_its_answer_comes_back_to_whoever_handed_it() {
    let chain = chain();
    let owner = signed_in(&chain, NODE, "eddy");
    hand(&chain, owner, Delivery::Whole);
    assert_eq!(pending(&chain, NODE), [(1, "eddy".to_owned())]);
    assert_eq!(kept_work(&chain, 1), Some(work()));

    let done = abi::encode(&Done {
        answer: "Two of them.".into(),
        patch: String::new(),
        not_done: Vec::new(),
    });
    let answered = Report::Answer(Answer::Output(done.clone()), evidence(Use::Completed));
    chain.at(2, 0);
    node_says(&chain, NODE, &on_attempt(&chain, 1, answered)).unwrap();
    assert_eq!(answers(&chain, HARNESS).pop().unwrap().unwrap(), done);
    assert_eq!(kept_work(&chain, 1), None);
}

#[test]
fn an_account_works_for_its_owner_alone_and_answers_no_turn() {
    let chain = chain();
    let owner = signed_in(&chain, NODE, "eddy");
    hand(&chain, owner + 1, Delivery::Whole);
    assert!(refusal(&chain).contains("has no Google Antigravity account"));
    assert!(pending(&chain, NODE).is_empty());

    request_of(
        &chain,
        HARNESS,
        handed::PROVIDER,
        None,
        Delivery::Whole,
        None,
    );
    assert!(refusal(&chain).contains("answers no agent"));
    assert!(pending(&chain, NODE).is_empty());
    let ready = Query::Ready {
        provider: handed::PROVIDER.into(),
    };
    assert!(matches!(
        chain.query(PROGRAM, &ready).unwrap(),
        Reply::Ready(0)
    ));
}

#[test]
fn work_that_was_lost_or_met_a_limit_fails_and_is_never_done_again() {
    let chain = chain();
    let owner = signed_in(&chain, NODE, "first");
    signed_in(&chain, OTHER, "second");

    hand(&chain, owner, Delivery::Whole);
    let lost = Report::Answer(
        Answer::Lost("the halo restarted".into()),
        evidence(Use::Unconfirmed),
    );
    chain.at(2, 0);
    node_says(&chain, NODE, &on_attempt(&chain, 1, lost)).unwrap();
    assert!(refusal(&chain).contains("hand it over again"));

    hand(&chain, owner, Delivery::Whole);
    chain.at(3, 0);
    node_says(&chain, NODE, &denied(&chain, 2, None)).unwrap();
    assert!(refusal(&chain).contains(LIMITED));

    assert!(pending(&chain, NODE).is_empty());
    assert!(pending(&chain, OTHER).is_empty());
    assert!(queued(&chain).is_empty());
    assert_eq!([1, 2].map(|id| kept_work(&chain, id)), [None, None]);

    hand(&chain, owner, Delivery::Whole);
    assert_eq!(pending(&chain, OTHER), [(3, "second".to_owned())]);
}

#[test]
fn work_an_account_cannot_take_now_is_refused_at_once_with_why() {
    let chain = chain();
    let owner = signed_in(&chain, NODE, "eddy");
    hand(&chain, owner, Delivery::Whole);
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 1, None)).unwrap();
    hand(&chain, owner, Delivery::Whole);
    assert!(refusal(&chain).contains("takes no work now: it is limited"));

    let signed_out = "sign in again".to_owned();
    took(
        &chain,
        NODE,
        handed::PROVIDER,
        "eddy",
        State::Failed(signed_out),
    )
    .unwrap();
    hand(&chain, owner, Delivery::Whole);
    assert!(refusal(&chain).contains("sign in again"));

    hand(&chain, owner, streamed());
    assert!(refusal(&chain).contains("answered whole"));
}

#[test]
fn withdrawn_work_leaves_no_row_for_its_node_to_go_on_with() {
    let chain = chain();
    let owner = signed_in(&chain, NODE, "eddy");
    let name = b"mine".to_vec();
    hand(&chain, owner, Delivery::Named { name: name.clone() });
    assert!(kept_work(&chain, 1).is_some());
    let withdraw = Op::Withdraw {
        delivery: Delivery::Named { name },
    };
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            HARNESS,
            &Fake::Call(withdraw),
        )
        .unwrap();
    assert_eq!(kept_work(&chain, 1), None);
}

#[test]
fn usage_is_asked_of_a_handed_account_as_of_every_login() {
    let chain = chain();
    signed_in(&chain, NODE, "eddy");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let index = (
        NODE.to_vec(),
        (handed::PROVIDER.to_owned(), "eddy".to_owned()),
    );
    CHECKS.remove(&ctx, &index);
    drop(ctx);
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &Op::AskUsage)
        .unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(CHECKS.get(&ctx, &index).unwrap().is_some());
}
