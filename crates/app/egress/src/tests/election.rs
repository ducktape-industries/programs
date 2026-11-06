//! Election walks a bounded slice of the keys serving a service, from the last key it elected.
use super::*;

fn vote() -> Origin {
    Origin::Program(MockHost::role(abi::role::VALIDATORS))
}

fn scanned_by_a_request(chain: &MockChain) -> u64 {
    let before = chain.host(PROGRAM).borrow().work.scanned;
    ask(chain, relay(b""));
    chain.host(PROGRAM).borrow().work.scanned - before
}

#[test]
fn an_open_election_reads_as_much_however_many_keys_serve() {
    let chain = chain();
    for key in 10u8..10 + store::LISTED as u8 {
        serve(&chain, [key; 32], &[RELAY]).unwrap();
    }
    let few = scanned_by_a_request(&chain);
    for key in 100u8..220 {
        serve(&chain, [key; 32], &[RELAY]).unwrap();
    }
    assert_eq!(scanned_by_a_request(&chain), few);
    let elected: Vec<Vec<u8>> = (1..=2)
        .map(|id| request_row(&chain, id).unwrap().node)
        .collect();
    assert_eq!(elected, [[10u8; 32].to_vec(), [11u8; 32].to_vec()]);
}

#[test]
fn the_election_goes_round_from_the_last_key_it_elected() {
    let chain = chain();
    for key in [ADA, BO, STRANGER] {
        serve(&chain, key, &[RELAY]).unwrap();
    }
    for _ in 0..4 {
        ask(&chain, relay(b""));
    }
    let elected: Vec<Vec<u8>> = (1..=4)
        .map(|id| request_row(&chain, id).unwrap().node)
        .collect();
    assert_eq!(
        elected,
        [ADA.to_vec(), BO.to_vec(), STRANGER.to_vec(), ADA.to_vec()]
    );
}

#[test]
fn only_the_vote_narrows_an_egress_own_service() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    serve(&chain, STRANGER, &[HTTP]).unwrap();
    let narrow = Op::Assign {
        service: HTTP.into(),
        nodes: vec![ADA.to_vec()],
    };
    assert_eq!(
        submit(&chain, OWNER, &narrow).unwrap_err().code,
        code::UNAUTHORIZED
    );
    chain.submit(vote(), PROGRAM, &narrow).unwrap();
    assert_eq!(serving(&chain, HTTP), [ADA.to_vec()]);
    for _ in 0..2 {
        ask(&chain, http_request(HTTP, MESSAGES, Vec::new()));
    }
    assert_eq!(assigned(&chain, ADA).len(), 2);
    let closed = Op::Assign {
        service: HTTP.into(),
        nodes: Vec::new(),
    };
    chain.submit(vote(), PROGRAM, &closed).unwrap();
    assert!(
        serving(&chain, HTTP).is_empty(),
        "an empty list admits nobody"
    );
    let open = Op::Servers {
        service: HTTP.into(),
        servers: Servers::Anyone,
    };
    assert_eq!(
        submit(&chain, OWNER, &open).unwrap_err().code,
        code::UNAUTHORIZED
    );
    chain.submit(vote(), PROGRAM, &open).unwrap();
    let mut both = vec![ADA.to_vec(), STRANGER.to_vec()];
    both.sort();
    assert_eq!(serving(&chain, HTTP), both);
}

#[test]
fn serving_answers_a_page_and_its_next_resumes_it() {
    let chain = chain();
    for key in [ADA, BO, STRANGER] {
        serve(&chain, key, &[RELAY]).unwrap();
    }
    let page = |page: PageRequest| {
        let asked = Query::ServingPage {
            service: RELAY.into(),
            page,
        };
        let Reply::ServingPage(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        page
    };
    let first = page(PageRequest::first(2));
    assert_eq!(first.items, [ADA.to_vec(), BO.to_vec()]);
    let rest = page(PageRequest::resume(first.next, 2));
    assert_eq!((rest.items, rest.next), (vec![STRANGER.to_vec()], None));
    let asked = Query::Serving {
        service: RELAY.into(),
    };
    let Reply::Serving(first) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(first, [ADA.to_vec(), BO.to_vec(), STRANGER.to_vec()]);
}

#[test]
fn an_endpoint_election_finds_the_one_covering_key_among_many_that_do_not() {
    use crate::{Capability, Endpoint};
    let chain = chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let open = Op::Servers {
        service: SERVICE.into(),
        servers: Servers::Anyone,
    };
    submit(&chain, OWNER, &open).unwrap();
    let wasm = b"\0asm".to_vec();
    let code = blob_id(HashKind::Sha256, "program", &wasm).unwrap();
    chain.host(PROGRAM).borrow_mut().blobs.insert(
        code,
        Blob {
            kind: "program".into(),
            body: wasm,
        },
    );
    let endpoint = Op::Endpoint {
        service: SERVICE.into(),
        endpoint: Some(Endpoint {
            code,
            needs: vec![Capability::Http],
        }),
    };
    submit(&chain, OWNER, &endpoint).unwrap();
    for key in 10u8..35 {
        serve(&chain, [key; 32], &[SERVICE]).unwrap();
    }
    let covering = [200u8; 32];
    serve(&chain, covering, &[SERVICE]).unwrap();
    let http = Op::Offer {
        capabilities: vec![Capability::Http, Capability::Chain],
    };
    submit(&chain, &covering, &http).unwrap();
    for _ in 0..4 {
        ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    }
    assert_eq!(assigned(&chain, covering).len(), 4);
    let nothing = Op::Offer {
        capabilities: Vec::new(),
    };
    submit(&chain, &covering, &nothing).unwrap();
    ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    let [unserved] = answers(&chain).try_into().unwrap();
    assert_eq!(unserved.unwrap_err().code, code::NOT_FOUND);
    submit(&chain, &covering, &http).unwrap();
    ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    assert_eq!(assigned(&chain, covering).len(), 5);
}

#[test]
fn every_capability_the_abi_decodes_has_a_bit_of_its_own_and_is_listed() {
    use crate::Capability;
    let decoded: Vec<Capability> = (0..=u8::MAX)
        .filter_map(|tag| abi::decode::<Capability>(&[tag]).ok())
        .collect();
    assert_eq!(decoded, Capability::ALL);
    let mut bits: Vec<u32> = decoded.iter().map(crate::rules::bit).collect();
    assert!(bits.iter().all(|bit| bit.count_ones() == 1));
    bits.sort_unstable();
    bits.dedup();
    assert_eq!(bits.len(), Capability::ALL.len());
}
