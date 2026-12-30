//! What a view asks at each of the chain's heads: a question the network refused for good is sent once,
//! until it may be answered otherwise.
use futures::FutureExt;
use node_wire::tells::{Network, SlowBlocks, SlowBlocksAsk};

use super::ask_tests::{Asked, Shop};
use super::{Error, Host};
use crate::methods::{Method, Query, Tells, refusal};

const FOR_GOOD: [&str; 3] = [
    refusal::UNKNOWN_REQUEST,
    ::error::code::UNAUTHORIZED,
    ::error::code::UNSUPPORTED,
];

fn sent_and_refused<D: Method>(asked_on: &Host, request: D::Request, code: &str) -> usize {
    let mut answer = Box::pin(asked_on.ask::<D>(request));
    let mut sent = 0;
    while answer.as_mut().now_or_never().is_none_or(|answer| {
        assert_eq!(answer.err().expect("a refusal").code, code);
        false
    }) {
        let out = asked_on.drain_outbox();
        assert!(!out.is_empty(), "nothing was sent and nothing answered");
        sent += out.len();
        for request in out {
            asked_on.fulfill(request.id, Err(Error::new(code, "no")), true);
        }
    }
    sent
}

fn since(since: u64) -> SlowBlocksAsk {
    SlowBlocksAsk {
        since,
        before: None,
        limit: 1,
    }
}

#[test]
fn what_was_refused_for_good_is_not_sent_again_whatever_part_of_it_is_asked_for() {
    for code in FOR_GOOD {
        let host = Host::default().at_heads();
        assert!(sent_and_refused::<Tells<SlowBlocks>>(&host, since(1), code) > 0);
        assert_eq!(
            sent_and_refused::<Tells<SlowBlocks>>(&host, since(2), code),
            0
        );
        assert!(sent_and_refused::<Tells<Network>>(&host, (), code) > 0);
        assert_eq!(sent_and_refused::<Tells<Network>>(&host, (), code), 0);
    }
}

#[test]
fn a_program_that_refuses_one_question_is_still_asked_another() {
    let host = Host::default().at_heads();
    let code = ::error::code::UNAUTHORIZED;
    assert_eq!(sent_and_refused::<Query<Shop>>(&host, Asked::Open, code), 1);
    assert_eq!(sent_and_refused::<Query<Shop>>(&host, Asked::Open, code), 0);
    let another = Asked::Stock("tea".to_owned());
    assert_eq!(sent_and_refused::<Query<Shop>>(&host, another, code), 1);
}

#[test]
fn what_may_be_answered_later_is_sent_each_time() {
    let passing = [
        refusal::NODE_FAILED,
        refusal::RPC_CLIENT,
        ::error::code::NOT_YET,
        ::error::code::STALE,
    ];
    for code in passing {
        let host = Host::default().at_heads();
        for _ in 0..2 {
            assert_eq!(sent_and_refused::<Tells<Network>>(&host, (), code), 1);
        }
    }
}

#[test]
fn it_is_sent_again_once_asked_anew_and_whenever_no_head_asks() {
    let host = Host::default();
    let at_heads = host.at_heads();
    let code = ::error::code::UNAUTHORIZED;
    assert_eq!(sent_and_refused::<Tells<Network>>(&at_heads, (), code), 1);
    assert_eq!(sent_and_refused::<Tells<Network>>(&host, (), code), 1);
    assert_eq!(sent_and_refused::<Tells<Network>>(&at_heads, (), code), 0);
    host.ask_refused_anew();
    assert_eq!(sent_and_refused::<Tells<Network>>(&at_heads, (), code), 1);
}
