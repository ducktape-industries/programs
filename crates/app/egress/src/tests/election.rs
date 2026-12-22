//! Election walks a bounded slice of the nodes that run egress, from the last one it elected.
use super::*;

fn vote() -> Origin {
    Origin::Program(MockHost::role(abi::role::VALIDATORS))
}

fn scanned_by_a_request(chain: &MockChain) -> u64 {
    let scanned = || {
        let scanned = [PROGRAM, halo::PROGRAM].map(|of| chain.host(of).borrow().work.scanned);
        scanned.iter().sum::<u64>()
    };
    let before = scanned();
    ask(chain, relay(b""));
    scanned() - before
}

#[test]
fn an_open_election_reads_as_much_however_many_nodes_run_egress() {
    let chain = chain();
    for key in 10u8..10 + store::LISTED as u8 {
        runs_egress(&chain, [key; 32]);
    }
    let few = scanned_by_a_request(&chain);
    for key in 100u8..220 {
        runs_egress(&chain, [key; 32]);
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
        runs_egress(&chain, key);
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
    runs_egress(&chain, ADA);
    runs_egress(&chain, STRANGER);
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
        runs_egress(&chain, key);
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
}

#[test]
fn an_endpoint_service_is_elected_where_egress_is_placed_with_its_grants_whatever_its_code() {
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
    let endpoint = |base: &str| Op::Endpoint {
        service: SERVICE.into(),
        endpoint: Some(Endpoint {
            code,
            needs: vec![Capability::Http],
            base: Some(base.into()),
        }),
    };
    for unfit in [
        "https://pods.example/?q=1",
        "pods.example",
        "ftp://pods.example",
    ] {
        let refused = submit(&chain, OWNER, &endpoint(unfit)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{unfit}");
    }
    submit(&chain, OWNER, &endpoint("https://pods.example/api")).unwrap();
    assert!(serving(&chain, SERVICE).is_empty(), "no node runs egress");
    let placed = [200u8; 32];
    register_node(&chain, placed);
    place(&chain, placed, vec![Capability::Process]);
    assert!(serving(&chain, SERVICE).is_empty(), "it has no http grant");
    place(&chain, placed, vec![Capability::Http]);
    assert_eq!(serving(&chain, SERVICE), [placed.to_vec()]);
    let asked = halo::Query::Placements {
        node: placed.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("halo answers Placements")
    };
    assert_ne!(
        placements[0].code, code,
        "the placement runs egress's live code, not the code the endpoint names"
    );
    for _ in 0..4 {
        ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    }
    assert_eq!(assigned(&chain, placed).len(), 4);
    unplace(&chain, 0);
    ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    let [unserved] = answers(&chain).try_into().unwrap();
    assert_eq!(unserved.unwrap_err().code, code::NOT_FOUND);
    place(&chain, placed, vec![Capability::Http]);
    ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    assert_eq!(assigned(&chain, placed).len(), 5);
}
