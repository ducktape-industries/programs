use super::*;
use crate::discovery::{Written, discovered, met, request, told};
use crate::relay::{Sought, Walked, walk};
use abi::prove::{Asked, Found, Prove, Proved, Proven};
use abi::role::halo::http;
use crosspond_contract::{PROGRAM, halos_key, low_key};

const ATTEMPT: crosspond_contract::Attempt = crosspond_contract::Attempt {
    approval: 4,
    number: 1,
};

fn written(location: u64) -> Found {
    Found::Written {
        value: Vec::new(),
        proof: proof(location),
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

#[test]
fn only_the_halos_row_under_its_own_header_goes_to_consensus() {
    let row = asked(halos_key(), Some(42));
    let (head, body) = request("https://node.example/", vec![row.clone()]);
    assert_eq!(head.method, http::Method::Post);
    assert_eq!(head.target, "https://node.example/v1/prove");
    let asked: Prove = abi::decode(&body).unwrap();
    assert_eq!(asked.program, PROGRAM);
    assert_eq!(asked.rows, [row]);
    let halos = vec![relay(1, "wss://current.example"), relay(2, "")];
    let written = Written {
        header: header(),
        value: abi::encode(&halos),
        proof: proof(8),
    };
    let op = discovered(ATTEMPT, Some(written)).unwrap();
    assert!(!landable(&op, HOME));
    let failed = Op::DiscoveryFailed {
        attempt: ATTEMPT,
        why: "offline".into(),
    };
    assert!(!landable(&failed, HOME));
    assert_eq!(
        op,
        Op::Discovered {
            attempt: ATTEMPT,
            header: header(),
            halos,
            proof: proof(8)
        }
    );
    assert!(discovered(ATTEMPT, None).is_err());
}

#[test]
fn a_public_node_that_refuses_proves_nothing_and_an_unsettled_header_meets_no_one() {
    let refused = http::Response {
        status: 400,
        headers: vec![],
        body: abi::encode(&proved(Vec::new())),
    };
    assert!(told(refused).is_err());
    let unsettled = Written {
        header: header(),
        value: abi::encode(&crosspond_contract::Coordinators::default()),
        proof: proof(8),
    };
    assert!(met(FAR, unsettled).is_err());
}
