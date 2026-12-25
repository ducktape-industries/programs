//! What a list draws of many requests, asked in one question: what each suggests, the link it came
//! from and the block it last moved in.
use ::program::MockChain;

use super::{
    ASKER, EDDY, ORTHORY, PROGRAM, TASK, answer, ask, asked_choice, chain, choice, from_probe,
    probe,
};
use crate::state::MOVED;
use crate::{Moved, Op, PageRequest, Query, Reply, Suggestion, Target};

type Page = (Vec<Suggestion>, Option<Vec<u8>>);

fn numbered(chain: &MockChain, requests: &[u64], page: PageRequest) -> Page {
    let requests = requests.to_vec();
    let asked = Query::Numbered { requests, page };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Suggestions(page) => {
            let rows = page.items.iter().map(|row| row.read().unwrap());
            (rows.collect(), page.next)
        }
        other => panic!("{other:?}"),
    }
}

fn moved(chain: &MockChain, n: u64) -> Option<Moved> {
    let (mut rows, _) = numbered(chain, &[n], PageRequest::default());
    rows.remove(0).moved
}

fn at(height: u64) -> Option<Moved> {
    let time = height * 1_000;
    Some(Moved { height, time })
}

#[test]
fn many_requests_are_answered_as_asked_a_page_at_a_time_without_one_there_is_none_of() {
    let chain = chain();
    chain.at(5, 5_000);
    let first = ask(&chain, probe(), vec![ORTHORY]);
    let made = from_probe(&chain, &asked_choice("7")).unwrap();
    let made: u64 = abi::decode(&made).unwrap();
    let asked = [made, 99, first];
    let of_choice = Suggestion {
        n: made,
        target: choice("7"),
        from: None,
        moved: at(5),
    };
    let of_op = Suggestion {
        n: first,
        target: probe(),
        from: Some(TASK.into()),
        moved: at(5),
    };
    let (rows, next) = numbered(&chain, &asked, PageRequest::default());
    assert_eq!((rows, next), (vec![of_choice.clone(), of_op.clone()], None));
    let (rows, next) = numbered(&chain, &asked, PageRequest::first(2));
    assert_eq!(rows, [of_choice]);
    let rest = numbered(&chain, &asked, PageRequest::resume(next, 2));
    assert_eq!(rest, (vec![of_op], None));
}

#[test]
fn a_request_moved_in_its_last_answers_block_and_one_taken_back_names_none() {
    let chain = chain();
    let vote = Target::Vote {
        role: "egress".into(),
        op: vec![7],
    };
    chain.at(5, 5_000);
    let n = ask(&chain, vote, vec![ORTHORY, EDDY]);
    chain.at(7, 7_000);
    answer(&chain, ORTHORY, Op::Ran { n }).unwrap();
    assert_eq!(moved(&chain, n), at(7), "still open");
    chain.at(9, 9_000);
    answer(&chain, ASKER, Op::Withdraw { n }).unwrap();
    assert_eq!(moved(&chain, n), None);
}

#[test]
fn a_request_from_before_its_time_was_kept_says_none() {
    let chain = chain();
    let n = ask(&chain, probe(), vec![ORTHORY]);
    chain
        .host(PROGRAM)
        .borrow_mut()
        .state
        .retain(|key, _| !MOVED.owns(key));
    assert_eq!(moved(&chain, n), None);
}
