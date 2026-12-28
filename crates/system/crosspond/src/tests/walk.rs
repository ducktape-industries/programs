//! A row is asked a page of the log at a time until it is found or the log ends, every page under one
//! close.
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use abi::prove::{Asked, Found, Proved, Proven};

use super::*;
use crate::walk::{Sought, Walked, walk};

fn proof(location: u64) -> StateProof {
    StateProof {
        location,
        proof: vec![7; 8],
    }
}

fn written(location: u64) -> Found {
    Found::Written {
        value: Vec::new(),
        proof: proof(location),
    }
}

fn header() -> Header {
    Header {
        kind: CertificateKind::Ed25519SimplexFinalize,
        block: vec![3; 4],
        certificate: Vec::new(),
        roots: Vec::new(),
        roots_proof: Vec::new(),
        validators: Vec::new(),
        validators_proof: proof(0),
    }
}

fn ready<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("a walk over pages already in hand waited"),
    }
}

fn asked(key: Vec<u8>, before: Option<u64>) -> Asked {
    Asked {
        key,
        value: None,
        before,
    }
}

fn proved(rows: Vec<(Vec<u8>, Found)>) -> Proved {
    Proved {
        header: header(),
        rows: rows
            .into_iter()
            .map(|(key, found)| Proven { key, found })
            .collect(),
    }
}

type Script = Vec<(u64, Vec<(Vec<u8>, Found)>)>;

fn walked(rows: &[Vec<u8>], script: Script) -> (Result<Walked, Error>, Vec<Vec<Asked>>) {
    let mut asks = Vec::new();
    let mut script = script.into_iter();
    let first = rows.iter().cloned().map(Sought::newest).collect();
    let page = async |rows: Vec<Asked>| {
        asks.push(rows);
        let (close, told) = script.next().expect("the walk ends with its script");
        Ok((close, proved(told)))
    };
    let walked = ready(walk(first, page));
    (walked, asks)
}

#[test]
fn a_walk_asks_each_row_page_by_page_until_it_is_written_or_absent() {
    let (old, new, none) = (low_key(1, 1), low_key(1, 2), low_key(1, 3));
    let script = vec![
        (
            7,
            vec![
                (old.clone(), Found::Before(90)),
                (new.clone(), written(95)),
                (none.clone(), Found::Before(90)),
            ],
        ),
        (
            7,
            vec![
                (old.clone(), Found::Before(40)),
                (none.clone(), Found::Before(40)),
            ],
        ),
        (
            7,
            vec![(old.clone(), written(3)), (none.clone(), Found::Absent)],
        ),
    ];
    let (walked, asks) = walked(&[old.clone(), new, none.clone()], script);
    let Walked { close, found, .. } = walked.unwrap();
    assert_eq!(close, 7);
    assert_eq!(found, [written(3), written(95), Found::Absent]);
    assert_eq!(
        asks[2],
        [asked(old, Some(40)), asked(none, Some(40))],
        "a found row is asked no more"
    );
}

#[test]
fn a_walk_that_meets_another_close_starts_again_under_it() {
    let (old, new) = (low_key(1, 1), low_key(1, 2));
    let both = |of_old| vec![(old.clone(), of_old), (new.clone(), written(95))];
    let script = vec![
        (7, both(Found::Before(90))),
        (11, vec![(old.clone(), written(3))]),
        (11, both(written(4))),
    ];
    let (walked, asks) = walked(&[old.clone(), new.clone()], script);
    let Walked { close, found, .. } = walked.unwrap();
    assert_eq!(close, 11);
    assert_eq!(found, [written(4), written(95)]);
    assert_eq!(
        asks[2],
        [asked(old.clone(), None), asked(new.clone(), None)]
    );
}

#[test]
fn a_walk_refuses_a_page_that_does_not_advance_or_answers_another_row_or_holds_too_little() {
    let key = low_key(1, 1);
    let stuck = vec![
        (7, vec![(key.clone(), Found::Before(10))]),
        (7, vec![(key.clone(), Found::Before(10))]),
    ];
    let other = vec![(7, vec![(low_key(1, 2), Found::Before(10))])];
    let none = vec![(7, Vec::new())];
    let unheld = vec![(7, vec![(key.clone(), Found::Unheld)])];
    for script in [stuck, other, none, unheld] {
        assert!(walked(std::slice::from_ref(&key), script).0.is_err());
    }
}

fn found_at(close: u64, row: Sought, answers: &[Found]) -> (Found, Vec<Option<u64>>) {
    let mut told = answers.iter().cloned();
    let mut before = Vec::new();
    let walked = ready(walk(vec![row], async |asked: Vec<Asked>| {
        before.extend(asked.iter().map(|asked| asked.before));
        let rows = asked
            .into_iter()
            .map(|asked| Proven {
                key: asked.key,
                found: told
                    .next()
                    .expect("one page more was asked than the log has"),
            })
            .collect();
        let header = header();
        Ok((close, Proved { header, rows }))
    }));
    (walked.unwrap().found.pop().unwrap(), before)
}

#[test]
fn a_row_is_paged_back_only_while_the_close_may_hold_it() {
    let row = |since| Sought::holding(vec![1], Vec::new()).since(since);
    let further = [Found::Before(2_048), Found::Before(1_024), written(7)];
    for held in [Some(9), Some(3), None] {
        let (found, before) = found_at(9, row(held), &further);
        assert_eq!(found, written(7));
        assert_eq!(before, [None, Some(2_048), Some(1_024)]);
    }
    let (found, before) = found_at(9, row(Some(10)), &further);
    assert_eq!(found, Found::Absent);
    assert_eq!(before, [None]);
}

#[test]
fn a_row_beside_others_is_paged_back_only_while_the_close_holds_one_of_them() {
    let paged = |sent: u64| {
        let mut pages = 0;
        let packet = Sought::newest(vec![1]).since(Some(sent));
        let low = Sought::newest(vec![2]).beside();
        let walked = ready(walk(vec![packet, low], async |asked: Vec<Asked>| {
            pages += 1;
            let rows = asked
                .into_iter()
                .map(|asked| Proven {
                    found: match asked.before {
                        None => Found::Before(1_024),
                        Some(_) => written(asked.key[0].into()),
                    },
                    key: asked.key,
                })
                .collect();
            let header = header();
            Ok((9, Proved { header, rows }))
        }));
        (walked.unwrap().found, pages)
    };
    assert_eq!(paged(9), (vec![written(1), written(2)], 2));
    assert_eq!(paged(10), (vec![Found::Absent, Found::Absent], 1));
}

#[test]
fn a_row_the_close_holds_at_another_value_is_not_the_one_asked() {
    let changed = Sought::holding(vec![1], vec![5]);
    let (found, before) = found_at(9, changed, &[written(7)]);
    assert_eq!(found, Found::Absent);
    assert_eq!(before, [None]);
}
