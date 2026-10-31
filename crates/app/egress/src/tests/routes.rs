//! A routed service on a MockChain beside resources: a request naming no run goes where Pick
//! places it, past capacity too, a named one goes by its tag, and a picked request that fails ends
//! its placement.
use super::*;
use resources::{Isolation, KindSpec, Offer, OfferId, Reach, Terms};

const KIND: &str = "compute";
const LAT: &str = "pods-lat";
const PROVIDER: &[u8] = b"provider-key";

fn on_resources(chain: &MockChain, key: &[u8], op: &resources::Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), resources::PROGRAM, op)
}

fn routed() -> (MockChain, AccountNumber) {
    let mut chain = chain();
    chain.seat::<resources::Resources>(resources::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let create = identity::Op::Create {
        name: "Provider".into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain
        .submit(
            Origin::Signed(PROVIDER.to_vec()),
            identity::PROGRAM,
            &create,
        )
        .unwrap();
    let provider: AccountNumber = abi::decode(&made).unwrap();
    for service in [SERVICE, LAT] {
        let register = Op::Register {
            service: service.into(),
        };
        submit(&chain, OWNER, &register).unwrap();
    }
    let assign = Op::Assign {
        service: LAT.into(),
        nodes: vec![ADA.to_vec()],
    };
    submit(&chain, OWNER, &assign).unwrap();
    serve(&chain, ADA, &[LAT]).unwrap();
    let spec = KindSpec {
        meters: Vec::new(),
        slot: "one pod".into(),
        lapse: None,
        notary: None,
        walk: 4,
    };
    let kind = resources::Op::RegisterKind {
        name: KIND.into(),
        spec,
    };
    on_resources(&chain, OWNER, &kind).unwrap();
    let admit = resources::Op::Admit {
        kind: KIND.into(),
        provider,
    };
    on_resources(&chain, OWNER, &admit).unwrap();
    on_resources(
        &chain,
        PROVIDER,
        &resources::Op::Offer {
            offer: lat1(Vec::new()),
        },
    )
    .unwrap();
    let register = identity::Op::RegisterProgram {
        program: PROGRAM.into(),
    };
    chain
        .submit(Origin::Root, identity::PROGRAM, &register)
        .unwrap();
    let owner = Origin::Signed(OWNER.to_vec());
    let create = identity::Op::CreateAgent {
        name: "Router".into(),
    };
    let made = chain
        .submit(owner.clone(), identity::PROGRAM, &create)
        .unwrap();
    let router: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: router,
        script: Some(identity::Script {
            calls: PROGRAM.into(),
            config: String::new(),
        }),
    };
    chain.submit(owner, identity::PROGRAM, &script).unwrap();
    let route = Route {
        kind: KIND.into(),
        class: String::new(),
        segment: 2,
        account: router,
        labels: Vec::new(),
    };
    let routing = Op::Route {
        service: SERVICE.into(),
        route: Some(route),
    };
    submit(&chain, OWNER, &routing).unwrap();
    (chain, provider)
}

fn lat1(labels: Vec<(String, String)>) -> Offer {
    Offer {
        name: "lat1".into(),
        kind: KIND.into(),
        labels,
        capacity: 1,
        reach: Reach::Egress {
            service: LAT.into(),
            node: Vec::new(),
        },
        terms: Terms {
            serves: None,
            notarizes: false,
        },
        isolation: Isolation::Container,
    }
}

fn ask_as_an_agent(chain: &MockChain, target: &str) {
    let register = identity::Op::RegisterProgram {
        program: ASKER.into(),
    };
    let _ = chain.submit(Origin::Root, identity::PROGRAM, &register);
    let owner = Origin::Signed(OWNER.to_vec());
    let create = identity::Op::CreateAgent {
        name: format!("Scout{}", target.len()),
    };
    let made = chain
        .submit(owner.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: ASKER.into(),
            config: "/scout.md".into(),
        }),
    };
    chain.submit(owner, identity::PROGRAM, &script).unwrap();
    let request = http_request(SERVICE, target, Vec::new());
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::CallAs(agent, request),
        )
        .unwrap();
}

fn holds(chain: &MockChain, provider: AccountNumber) -> usize {
    let asked = resources::Query::Holds {
        offer: OfferId {
            provider,
            name: "lat1".into(),
        },
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    };
    let resources::Reply::Assignments(page) = chain.query(resources::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    page.items.len()
}

#[test]
fn a_create_goes_where_pick_places_it_past_capacity_and_a_named_call_by_its_tag() {
    let (chain, provider) = routed();
    ask_as_an_agent(&chain, "/v1/pods");
    ask_as_an_agent(&chain, "/v1/pods");
    for id in [1, 2] {
        assert_eq!(request_row(&chain, id).unwrap().request.service(), LAT);
    }
    assert_eq!(holds(&chain, provider), 2);
    let tag = resources::tag_of(provider, "lat1");
    ask_as_an_agent(&chain, &format!("/v1/pods/lat1-{tag}-7/exec"));
    assert_eq!(request_row(&chain, 3).unwrap().request.service(), LAT);
    assert_eq!(holds(&chain, provider), 2);
}

#[test]
fn a_picked_create_the_provider_refuses_ends_its_placement_and_answers_the_asker() {
    let (chain, provider) = routed();
    ask_as_an_agent(&chain, "/v1/pods");
    assert_eq!(holds(&chain, provider), 1);
    let Reply::Placed(placed) = chain.query(PROGRAM, &Query::Placed { id: 1 }).unwrap() else {
        panic!()
    };
    assert!(placed.is_some());
    chain.at(2, 0);
    let full = http::Response {
        status: 503,
        headers: Vec::new(),
        body: b"full".to_vec(),
    };
    answer(&chain, ADA, 1, Answer::Output(abi::encode(&full))).unwrap();
    assert_eq!(holds(&chain, provider), 0);
    let closed: Reply = chain.query(PROGRAM, &Query::Placed { id: 1 }).unwrap();
    assert_eq!(closed, Reply::Placed(None));
    let heard: http::Response = abi::decode(answers(&chain)[0].as_deref().unwrap()).unwrap();
    assert_eq!(heard.status, 503);
}

#[test]
fn a_tag_no_offer_holds_is_refused_and_only_the_owner_routes() {
    let (chain, provider) = routed();
    let held = resources::tag_of(provider, "lat1");
    let unheld = if held == "0000" { "0001" } else { "0000" };
    ask_as_an_agent(&chain, &format!("/v1/pods/lat1-{unheld}-7/exec"));
    assert_eq!(
        answers(&chain)[0].as_ref().unwrap_err().code,
        code::NOT_FOUND
    );
    let unrouting = Op::Route {
        service: SERVICE.into(),
        route: None,
    };
    assert!(submit(&chain, OTHER, &unrouting).is_err());
    submit(&chain, OWNER, &unrouting).unwrap();
    let Reply::Route(route) = chain
        .query(
            PROGRAM,
            &Query::Route {
                service: SERVICE.into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(route, None);
}

#[test]
fn a_placement_its_provider_ended_first_leaves_the_request_to_close_and_answer() {
    let (chain, provider) = routed();
    ask_as_an_agent(&chain, "/v1/pods");
    let Reply::Placed(Some((request, attempt))) =
        chain.query(PROGRAM, &Query::Placed { id: 1 }).unwrap()
    else {
        panic!()
    };
    let report = resources::Op::Report {
        request,
        attempt,
        outcome: Some(resources::Outcome::Failed),
        readings: Vec::new(),
        evidence: None,
    };
    on_resources(&chain, PROVIDER, &report).unwrap();
    assert_eq!(holds(&chain, provider), 0);
    chain.at(2, 0);
    let refused = http::Response {
        status: 500,
        headers: Vec::new(),
        body: Vec::new(),
    };
    answer(&chain, ADA, 1, Answer::Output(abi::encode(&refused))).unwrap();
    assert!(request_row(&chain, 1).is_none());
    assert_eq!(answers(&chain).len(), 1);
}

#[test]
fn an_unregistered_service_takes_its_route_with_it() {
    let (chain, provider) = routed();
    let unregister = Op::Unregister {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &unregister).unwrap();
    let route: Reply = chain
        .query(
            PROGRAM,
            &Query::Route {
                service: SERVICE.into(),
            },
        )
        .unwrap();
    assert_eq!(route, Reply::Route(None));
    ask_as_an_agent(&chain, "/v1/pods");
    assert_eq!(holds(&chain, provider), 0);
    assert!(answers(&chain)[0].is_err());
}

#[test]
fn a_route_with_labels_picks_only_an_offer_that_meets_them() {
    let (chain, provider) = routed();
    let Reply::Route(Some(route)) = chain
        .query(
            PROGRAM,
            &Query::Route {
                service: SERVICE.into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let builds = Route {
        labels: vec![resources::Selector::Is("builds".into(), "yes".into())],
        ..route
    };
    let routing = Op::Route {
        service: SERVICE.into(),
        route: Some(builds),
    };
    submit(&chain, OWNER, &routing).unwrap();
    ask_as_an_agent(&chain, "/v1/pods");
    assert_eq!(holds(&chain, provider), 0);
    assert!(answers(&chain)[0].is_err());
    let labelled = lat1(vec![("builds".into(), "yes".into())]);
    on_resources(&chain, PROVIDER, &resources::Op::Offer { offer: labelled }).unwrap();
    ask_as_an_agent(&chain, "/v1/pods");
    assert_eq!(holds(&chain, provider), 1);
}
