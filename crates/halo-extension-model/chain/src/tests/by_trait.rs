//! model asked by its traits alone: a question as the `model` trait puts one, whether a provider
//! answers now, and an op of its own sent on under a name.
use ::program::within::Sealed;
use model_trait::{Answering, Capability, Request};

use super::*;

const NAME: &[u8] = b"call 7";

fn raw(chain: &MockChain, op: &Sealed) {
    let raw = Fake::Raw(op.clone().bytes());
    let someone = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(someone, HARNESS, &raw).unwrap();
}

fn answering(chain: &MockChain, provider: &str, needs: Option<Capability>) -> Answering {
    let provider = provider.to_owned();
    let asked = model_trait::Query::Answering { provider, needs };
    let asked = Sealed::of::<model_trait::Op>(&asked);
    let model_trait::Reply::Answering(answering) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Answering says whether the provider answers")
    };
    answering
}

fn question() -> Head {
    Head {
        method: Method::Post,
        target: "/turn".into(),
        headers: Vec::new(),
    }
}

#[test]
fn a_question_by_the_trait_goes_to_an_account_that_can() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let asked = model_trait::Op::Request(Request {
        provider: "anthropic".into(),
        needs: None,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
    });
    raw(&chain, &Sealed::of::<model_trait::Op>(&asked));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_provider_answers_now_later_or_not_and_says_which() {
    let chain = chain();
    let anthropic = || answering(&chain, "anthropic", None);
    assert_eq!(anthropic(), Answering::Never);
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(anthropic(), Answering::Later, "its node looks at it first");
    let why = "could not open account".to_owned();
    took(&chain, NODE, "anthropic", "a", State::Failed(why.clone())).unwrap();
    assert_eq!(anthropic(), Answering::Held(why));
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(anthropic(), Answering::Now(2));
    let draws = answering(&chain, "anthropic", Some(Capability::Image));
    assert!(matches!(draws, Answering::Held(_)), "{draws:?}");
}

#[test]
fn accounts_that_are_all_limited_answer_later() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    assert_eq!(answering(&chain, "anthropic", None), Answering::Later);
}

#[test]
fn an_op_of_its_own_sent_on_under_a_name_is_stopped_by_it() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let names = |op: Vec<u8>| {
        let asked = Sealed::of::<pending_trait::Op>(&pending_trait::Query::Names { op });
        let pending_trait::Reply::Names(names) = chain.query(PROGRAM, &asked).unwrap();
        names
    };
    let op = abi::encode(&Op::RequestFor {
        provider: "openai".into(),
        capability: Capability::Image,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
    });
    assert!(names(op));
    assert!(!names(abi::encode(&Op::AskUsage)), "it ends in its block");
    let op = abi::encode(&Op::Request {
        provider: "anthropic".into(),
        prefer: None,
        head: question(),
        body: Vec::new(),
        delivery: Delivery::Whole,
        wait: None,
    });
    let name = NAME.to_vec();
    let sent = pending_trait::Op::Named { name, op };
    raw(&chain, &Sealed::of::<pending_trait::Op>(&sent));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    let name = NAME.to_vec();
    raw(&chain, &pending_trait::withdrawal(Delivery::Named { name }));
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn which_requests_wait_is_asked_again_as_one_begins_or_ends_to_wait_and_not_as_another_is_answered()
{
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let named = |name: &str| Delivery::Events {
        deliver: name.as_bytes().to_vec(),
    };
    let every = [named("taken"), named("waits"), named("never asked")];
    let waiting = |asker: &str| {
        let deliveries = every.to_vec();
        let asked = model_trait::Query::Waiting { deliveries };
        let asked = Sealed::of::<model_trait::Op>(&asked);
        let asker = Origin::Program(asker.into());
        chain.stand(|| match chain.query_as(asker, PROGRAM, &asked) {
            Ok(model_trait::Reply::Waiting(waiting)) => waiting,
            other => panic!("Waiting answers those that wait: {other:?}"),
        })
    };
    let nothing = Vec::<String>::new();
    let (waits, standing) = waiting(HARNESS);
    assert!(waits.is_empty());
    request(&chain, HARNESS, None, named("taken"), None);
    assert_eq!(chain.moved(&standing), nothing, "an account has it at once");

    unmatched(&chain, "a");
    request(&chain, HARNESS, None, named("waits"), None);
    assert_ne!(chain.moved(&standing), nothing);
    let (waits, standing) = waiting(HARNESS);
    assert_eq!(waits, [named("waits")]);
    assert!(waiting("another").0.is_empty(), "it asked none of them");

    let answered = Report::End {
        events: 0,
        end: End::Complete(answered_with(200)),
        evidence: evidence(Use::Completed),
    };
    chain.at(4, 0);
    node_says(&chain, NODE, &on_attempt(&chain, 1, answered)).unwrap();
    assert_eq!(answers(&chain, HARNESS).len(), 1);
    assert_eq!(chain.moved(&standing), nothing, "the other waits as before");

    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    assert_eq!(pending(&chain, NODE), [(2, "a".to_owned())]);
    assert_ne!(chain.moved(&standing), nothing);
    assert!(waiting(HARNESS).0.is_empty());
}
