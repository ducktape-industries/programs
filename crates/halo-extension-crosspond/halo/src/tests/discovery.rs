use super::*;
use crate::discovery::{Met, Page, met, page, request};
use abi::prove::{Asked, Prove, Proved, Proven as Row};
use abi::role::halo::http;
use crosspond_contract::{Coordinator, Coordinators, PROGRAM, halos_key, meeting_key};

const ATTEMPT: crosspond_contract::Attempt = crosspond_contract::Attempt {
    approval: 4,
    number: 1,
};

fn answer(found: Found) -> http::Response {
    answered(halos_key(), found)
}

fn answered(key: Vec<u8>, found: Found) -> http::Response {
    let body = Proved {
        header: header(),
        rows: vec![Row { key, found }],
    };
    http::Response {
        status: 200,
        headers: vec![],
        body: abi::encode(&body),
    }
}

#[test]
fn only_the_halos_row_under_its_own_header_goes_to_consensus() {
    let (head, body) = request("https://node.example/", halos_key(), Some(42));
    assert_eq!(head.method, http::Method::Post);
    assert_eq!(head.target, "https://node.example/v1/prove");
    let asked: Prove = abi::decode(&body).unwrap();
    assert_eq!(asked.program, PROGRAM);
    assert_eq!(
        asked.rows,
        [Asked {
            key: halos_key(),
            value: None,
            before: Some(42)
        }]
    );
    let halos = vec![relay(1, "wss://current.example"), relay(2, "")];
    let response = answer(Found::Written {
        value: abi::encode(&halos),
        proof: proof(8),
    });
    let Page::Proven(op) = page(ATTEMPT, Some(42), response).unwrap() else {
        panic!()
    };
    assert!(!landable(&op, HOME));
    assert!(!landable(
        &Op::DiscoveryFailed {
            attempt: ATTEMPT,
            why: "offline".into()
        },
        HOME
    ));
    assert_eq!(
        *op,
        Op::Discovered {
            attempt: ATTEMPT,
            header: header(),
            halos,
            proof: proof(8)
        }
    );
}

#[test]
fn only_a_progressing_proof_page_can_continue() {
    assert!(matches!(
        page(ATTEMPT, None, answer(Found::Before(10))).unwrap(),
        Page::Earlier(10)
    ));
    for found in [Found::Before(10), Found::Absent, Found::Unheld, written(0)] {
        assert!(page(ATTEMPT, Some(10), answer(found)).is_err());
    }
    let mut bad = answer(Found::Before(9));
    bad.status = 400;
    assert!(page(ATTEMPT, Some(10), bad).is_err());
    let mut wrong = answer(Found::Before(9));
    let mut body: Proved = abi::decode(&wrong.body).unwrap();
    body.rows[0].key = b"other".to_vec();
    wrong.body = abi::encode(&body);
    assert!(page(ATTEMPT, None, wrong).is_err());
}

#[test]
fn the_meeting_row_is_asked_alone_and_an_unkept_one_is_no_failure() {
    let (head, body) = request("https://node.example", meeting_key(), None);
    assert_eq!(head.target, "https://node.example/v1/prove");
    let asked: Prove = abi::decode(&body).unwrap();
    assert_eq!(
        asked.rows,
        [Asked {
            key: meeting_key(),
            value: None,
            before: None
        }]
    );
    let unkept = met(FAR, None, answered(meeting_key(), Found::Absent)).unwrap();
    assert!(matches!(unkept, Met::Unkept));
    let earlier = met(FAR, None, answered(meeting_key(), Found::Before(10))).unwrap();
    assert!(matches!(earlier, Met::Earlier(10)));
    assert!(met(FAR, Some(10), answered(meeting_key(), Found::Before(10))).is_err());
    assert!(met(FAR, None, answered(halos_key(), Found::Absent)).is_err());
    let meeting = Coordinators {
        sequence: 2,
        list: vec![Coordinator {
            key: vec![4; 32],
            at: "relay.there.example:9100".into(),
        }],
    };
    let written = Found::Written {
        value: abi::encode(&meeting),
        proof: proof(8),
    };
    let unsettled_header = answered(meeting_key(), written);
    assert!(met(FAR, None, unsettled_header).is_err());
}
