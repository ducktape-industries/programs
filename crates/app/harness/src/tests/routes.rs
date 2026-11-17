use super::*;

fn routed(chain: &MockChain, provider: &str, services: &[(&str, Wire)]) -> Result<Vec<u8>, Error> {
    let services = services
        .iter()
        .map(|(service, wire)| RouteService {
            service: (*service).into(),
            wire: *wire,
        })
        .collect();
    let op = Op::SetRoute {
        provider: provider.into(),
        services,
    };
    chain.submit(signed(ADA), PROGRAM, &op)
}

fn provided(chain: &MockChain, provider: &str) {
    commit(
        chain,
        ADA,
        CONFIG,
        &one_conversation(&scout(), pin_of(provider)),
    );
}

fn configured(chain: &MockChain, agent: AccountNumber) -> Configured {
    let asked = Query::Agent { agent };
    let Reply::Agent(Some(setup)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the agent has a setup")
    };
    setup.configured
}

#[test]
fn an_agent_naming_its_provider_is_reached_through_that_route_with_no_model_record() {
    let world = world();
    let chain = &world.chain;
    routed(chain, "anthropic", &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, "anthropic");
    let unasked = configured(chain, world.agent);
    let routed_so = matches!(
        &unasked,
        Configured::Routed { provider, route, window: Window::Unasked, .. }
            if provider == "anthropic" && route.len() == 1
    );
    assert!(routed_so, "{unasked:?}");
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
    let learnt = configured(chain, world.agent);
    let windowed = matches!(
        learnt,
        Configured::Routed {
            window: Window::Tokens(WINDOW),
            ..
        }
    );
    assert!(windowed, "{learnt:?}");
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    let turned = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Turn { .. }));
    assert!(turned, "the model answered through the route");
}

#[test]
fn an_agent_naming_a_provider_with_no_route_asks_nothing_and_says_so() {
    let world = world();
    let chain = &world.chain;
    provided(chain, "openai");
    let read = configured(chain, world.agent);
    let unrouted = matches!(&read, Configured::NoRoute { provider, .. } if provider == "openai");
    assert!(unrouted, "{read:?}");
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(called(chain).is_empty(), "no model is asked");
    let told = notices(chain, thread);
    let said = told
        .iter()
        .any(|text| text.ends_with("names provider openai, which harness has no route for"));
    assert!(said, "{told:?}");
}

#[test]
fn a_route_lists_each_registered_service_once_and_the_anthropic_wire_only_for_anthropic() {
    let world = world();
    let chain = &world.chain;
    let anthropic_wire = [(SERVICE, Wire::AnthropicMessages)];
    assert!(routed(chain, "openai", &anthropic_wire).is_err());
    assert!(routed(chain, "anthropic", &[]).is_err());
    let twice = [(SERVICE, Wire::Harness), (SERVICE, Wire::Harness)];
    routed(chain, "openai", &twice).unwrap();
    let asked = Query::ProviderRoute {
        provider: "openai".into(),
    };
    let Reply::ProviderRoute(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the route is set")
    };
    assert_eq!(
        (row.owner.clone(), row.services.len()),
        (ownership::Party::Account(world.ada), 1)
    );
    let listed = Query::ProviderRoutes {
        page: PageRequest::every(),
    };
    let Reply::ProviderRoutes(page) = chain.query(PROGRAM, &listed).unwrap() else {
        panic!("routes answer as a page")
    };
    assert!(page.items.contains(&row), "{:?}", page.items);
    let remove = Op::RemoveRoute {
        provider: "openai".into(),
    };
    chain.submit(signed(ADA), PROGRAM, &remove).unwrap();
    let Reply::ProviderRoute(None) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the route is removed")
    };
    assert!(chain.submit(signed(ADA), PROGRAM, &remove).is_err());
}

#[test]
fn a_service_that_answers_for_another_provider_than_its_route_asks_no_turn() {
    let world = world();
    let chain = &world.chain;
    routed(chain, "anthropic", &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, "anthropic");
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), "/models/claude-test");
    let model = json!({ "provider": "openai", "window": WINDOW });
    answer(chain, &request, Answer::Output(response(200, model)));
    chain.at(3, 0);
    assert!(called(chain).is_empty(), "no turn is asked");
    let told = notices(chain, thread);
    let said = told
        .iter()
        .any(|text| text.starts_with("service models answers for provider openai, not anthropic"));
    assert!(said, "{told:?}");
}

const BO_RELAY: &str = "bo-relay";

fn asked_of(chain: &MockChain, provider: &str) -> Vec<Called> {
    let on = |call: &Called| call.ask.provider == provider;
    called(chain).into_iter().filter(on).collect()
}

fn managed(
    chain: &MockChain,
    key: &[u8],
    service: &str,
    managed_only: bool,
) -> Result<Vec<u8>, Error> {
    let op = Op::ServeManaged {
        service: service.into(),
        managed_only,
    };
    chain.submit(signed(key), PROGRAM, &op)
}

fn bo_relay_served(chain: &MockChain) {
    let asked = identity::Query::OfKey { key: BO.to_vec() };
    let identity::Reply::Number(Some(bo)) = chain.query(identity::PROGRAM, &asked).unwrap() else {
        panic!("Bo's key acts as Bo")
    };
    let register = halo::Op::Register { owner: bo };
    chain
        .submit(signed(&BO_NODE), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: BO_NODE.to_vec(),
    };
    chain.submit(signed(BO), halo::PROGRAM, &claim).unwrap();
    held_by(BO_RELAY, bo);
    let place = halo::Op::Place {
        node: BO_NODE.to_vec(),
        program: model::PROGRAM.into(),
        code: BlobId::Sha256([9; 32]),
        grants: Vec::new(),
        folder: None,
        listen: Vec::new(),
    };
    chain.submit(signed(BO), halo::PROGRAM, &place).unwrap();
    let account = model::Op::Add {
        node: BO_NODE.to_vec(),
        provider: BO_RELAY.into(),
        name: "bo".into(),
        base: "https://relay.example".into(),
        kind: model::Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    chain.submit(signed(BO), model::PROGRAM, &account).unwrap();
    let ready = model::Op::Account {
        provider: BO_RELAY.into(),
        name: "bo".into(),
        state: model::State::Ready,
    };
    chain
        .submit(signed(&BO_NODE), model::PROGRAM, &ready)
        .unwrap();
}

fn bo_relays(chain: &MockChain) {
    bo_relay_served(chain);
    routed(chain, "eddy", &[(BO_RELAY, Wire::Harness)]).unwrap();
    provided(chain, "eddy");
}

fn kept_from(world: &World, thread: u64) -> bool {
    notices(&world.chain, thread)
        .iter()
        .any(|text| text.contains("serves only the agents its owner"))
}

#[test]
fn a_kept_service_asks_no_model_for_an_agent_another_account_manages() {
    let world = world();
    let chain = &world.chain;
    bo_relays(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(asked_of(chain, BO_RELAY).is_empty(), "no model is asked");
    let told = notices(chain, thread);
    let refused = format!(
        "service {BO_RELAY} serves only the agents its owner (account {}) manages, and this agent's manager is account {}: the model was not asked",
        world.bo, world.ada
    );
    let said = told.iter().any(|text| text.ends_with(&refused));
    assert!(said, "{told:?}");
}

#[test]
fn a_kept_service_serves_its_owners_agents_and_only_its_owner_keeps_it() {
    let world = world();
    let chain = &world.chain;
    assert!(
        managed(chain, BO, SERVICE, true).is_err(),
        "Bo does not own Ada's service"
    );
    assert!(
        managed(chain, ADA, "unregistered", true).is_err(),
        "no such service"
    );
    managed(chain, ADA, SERVICE, true).unwrap();
    provided(chain, "anthropic");
    world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    assert_eq!(provider_body(chain, &request)["model"], MODEL);
}

#[test]
fn a_service_opened_again_keeps_no_agent_out() {
    let world = world();
    let chain = &world.chain;
    bo_relays(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    managed(chain, BO, BO_RELAY, false).unwrap();
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(!kept_from(&world, thread), "{:?}", notices(chain, thread));
}

#[test]
fn a_kept_service_in_a_route_leaves_its_other_services_to_everyone() {
    let world = world();
    let chain = &world.chain;
    bo_relay_served(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    routed(
        chain,
        "shared",
        &[(BO_RELAY, Wire::Harness), (SERVICE, Wire::Harness)],
    )
    .unwrap();
    provided(chain, "shared");
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        asked_of(chain, BO_RELAY).is_empty(),
        "the kept one is passed over"
    );
    assert!(!called(chain).is_empty(), "the open one is asked");
    assert!(!kept_from(&world, thread), "{:?}", notices(chain, thread));
}

#[test]
fn an_open_service_down_beside_a_kept_one_waits_as_unserved_not_kept() {
    let world = world();
    let chain = &world.chain;
    bo_relay_served(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    routed(
        chain,
        "shared",
        &[(BO_RELAY, Wire::Harness), ("down", Wire::Harness)],
    )
    .unwrap();
    provided(chain, "shared");
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        asked_of(chain, BO_RELAY).is_empty(),
        "the kept one is passed over"
    );
    let told = notices(chain, thread);
    assert!(!kept_from(&world, thread), "{told:?}");
    let retried = told.iter().any(|text| {
        text.starts_with("no node holds a ready down account: the model was not asked")
            && text.contains("harness asks the model again")
    });
    assert!(retried, "{told:?}");
}

fn card_serving(chain: &MockChain, agent: AccountNumber) -> Option<u64> {
    let asked = Query::Cards {
        page: PageRequest::every(),
    };
    let Reply::Cards(cards) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness lists its agents")
    };
    let card = cards
        .items
        .into_iter()
        .find(|card| card.setup.agent == agent);
    card.and_then(|card| card.serving)
}

#[test]
fn a_card_counts_the_ready_accounts_a_call_could_pick_over_the_whole_route() {
    let world = world();
    let chain = &world.chain;
    bo_relay_served(chain);
    routed(
        chain,
        "shared",
        &[("down", Wire::Harness), (BO_RELAY, Wire::Harness)],
    )
    .unwrap();
    provided(chain, "shared");
    assert_eq!(
        card_serving(chain, world.agent),
        Some(1),
        "the ready account behind an empty first service is counted"
    );
}

#[test]
fn a_route_kept_from_the_agent_counts_its_ready_account_and_says_why_in_final_errors() {
    let world = world();
    let chain = &world.chain;
    bo_relays(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    assert_eq!(
        card_serving(chain, world.agent),
        Some(1),
        "a node still holds the kept service's account"
    );
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    let asked = Query::FinalErrors {
        agent: world.agent,
        page: PageRequest::every(),
    };
    let Reply::FinalErrors(errors) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness lists the agent's final errors")
    };
    let kept = errors.items.iter().any(|error| {
        error.thread == thread && error.text.contains("serves only the agents its owner")
    });
    assert!(
        kept,
        "why no call is asked is the conversation's final error: {errors:?}"
    );
}

fn shared(
    chain: &MockChain,
    key: &[u8],
    service: &str,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<u8>, Error> {
    let op = Op::ShareService {
        service: service.into(),
        accounts,
    };
    chain.submit(signed(key), PROGRAM, &op)
}

#[test]
fn a_kept_service_serves_the_agents_of_an_account_its_owner_names() {
    let world = world();
    let chain = &world.chain;
    bo_relays(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    assert!(
        shared(chain, ADA, BO_RELAY, vec![world.ada]).is_err(),
        "only Bo names whom Bo's service serves"
    );
    shared(chain, BO, BO_RELAY, vec![world.ada, world.ada]).unwrap();
    let asked = Query::ServiceKept {
        service: BO_RELAY.into(),
        page: crate::PageRequest {
            after: None,
            limit: None,
        },
    };
    let Reply::ServiceKept(kept) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what a service keeps")
    };
    assert_eq!(
        (kept.managed_only, kept.shares.items),
        (true, vec![world.ada])
    );
    shared(chain, BO, BO_RELAY, vec![world.bo]).unwrap();
    let Reply::ServiceKept(replaced) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("harness answers what a service keeps")
    };
    assert_eq!(
        replaced.shares.items,
        vec![world.bo],
        "a list replaces the last"
    );
    shared(chain, BO, BO_RELAY, vec![world.ada]).unwrap();
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        !asked_of(chain, BO_RELAY).is_empty(),
        "the named account's agent asks it"
    );
    assert!(!kept_from(&world, thread), "{:?}", notices(chain, thread));
}

#[test]
fn a_kept_service_named_for_nobody_again_keeps_the_account_out() {
    let world = world();
    let chain = &world.chain;
    bo_relays(chain);
    managed(chain, BO, BO_RELAY, true).unwrap();
    shared(chain, BO, BO_RELAY, vec![world.ada]).unwrap();
    shared(chain, BO, BO_RELAY, Vec::new()).unwrap();
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(asked_of(chain, BO_RELAY).is_empty(), "no model is asked");
    assert!(kept_from(&world, thread), "{:?}", notices(chain, thread));
}

#[test]
fn a_route_named_for_a_label_speaks_the_wire_of_the_provider_it_names_first() {
    let world = world();
    let chain = &world.chain;
    let labelled = "anthropic.ada";
    routed(chain, labelled, &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, labelled);
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    let (request, _) = open_request(chain);
    let info = json!({ "type": "model", "id": MODEL, "max_input_tokens": WINDOW });
    answer(chain, &request, Answer::Output(response(200, info)));
    chain.answer_reads().unwrap();
    chain.at(3, 0);
    let (request, head) = open_request(chain);
    assert_eq!(path(&head), model_wire::TURN);
    let said = reply(json!([{ "type": "text", "text": "Hi." }]), "end_turn", 1000);
    answer(chain, &request, Answer::Output(said));
    chain.at(4, 0);
    let turned = frames(chain, thread)
        .iter()
        .any(|body| matches!(body, Body::Turn { .. }));
    assert!(turned, "{:?}", notices(chain, thread));
    let learnt = configured(chain, world.agent);
    let windowed = matches!(
        learnt,
        Configured::Routed {
            window: Window::Tokens(WINDOW),
            ..
        }
    );
    assert!(windowed, "{learnt:?}");
}

#[test]
fn a_transferred_route_is_its_new_owners_to_report_and_set() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let services = [(SERVICE, Wire::Harness)];
    routed(chain, "openai", &services).unwrap();
    let transfer = ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: crate::tables::PROVIDER_ROUTES.key(&"openai".to_owned()),
        to: ownership::Party::Account(world.bo),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &transfer)
        .unwrap();
    let asked = Query::ProviderRoute {
        provider: "openai".into(),
    };
    let owner = |chain: &MockChain| {
        let Reply::ProviderRoute(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("the route is set")
        };
        row.owner
    };
    let bo = ownership::Party::Account(world.bo);
    assert_eq!(owner(chain), bo);
    assert!(
        routed(chain, "openai", &services).is_err(),
        "Ada's no longer"
    );
    let set = Op::SetRoute {
        provider: "openai".into(),
        services: vec![RouteService {
            service: SERVICE.into(),
            wire: Wire::Harness,
        }],
    };
    chain.submit(signed(BO), PROGRAM, &set).unwrap();
    assert_eq!(owner(chain), bo);
}

#[test]
fn a_route_given_to_a_group_still_serves_its_members() {
    let mut world = world();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    bo_relays(chain);
    let relays = ownership::Op::CreateGroup {
        name: "relays".into(),
        manager: ownership::Party::Account(world.bo),
        members: vec![world.bo, world.ada],
    };
    let made = chain
        .submit(signed(BO), ownership::PROGRAM, &relays)
        .unwrap();
    let group = ownership::Party::Group(abi::decode(&made).unwrap());
    let transfer = ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: crate::tables::PROVIDER_ROUTES.key(&"eddy".to_owned()),
        to: group.clone(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &transfer)
        .unwrap();
    let listed = Query::ProviderRoutes {
        page: PageRequest::every(),
    };
    let Reply::ProviderRoutes(page) = chain.query(PROGRAM, &listed).unwrap() else {
        panic!("routes answer as a page")
    };
    let eddy = page.items.iter().find(|row| row.provider == "eddy");
    assert_eq!(eddy.map(|row| &row.owner), Some(&group));
    let read = configured(chain, world.agent);
    let routed_so = matches!(&read, Configured::Routed { provider, .. } if provider == "eddy");
    assert!(routed_so, "{read:?}");
    let thread = world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(!kept_from(&world, thread), "{:?}", notices(chain, thread));
}

fn prefer(chain: &MockChain, key: &[u8], provider: &str, services: &[(&str, Wire)]) {
    let services = services.iter().map(|(service, wire)| RouteService {
        service: (*service).into(),
        wire: *wire,
    });
    let op = Op::PreferServices {
        provider: provider.into(),
        services: services.collect(),
    };
    chain.submit(signed(key), PROGRAM, &op).unwrap();
}

#[test]
fn a_managers_preferred_service_is_tried_first_for_its_own_agents() {
    let world = world();
    let chain = &world.chain;
    bo_relay_served(chain);
    routed(chain, "shared", &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, "shared");
    prefer(chain, ADA, "shared", &[(BO_RELAY, Wire::Harness)]);
    world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        !asked_of(chain, BO_RELAY).is_empty(),
        "the preferred one is asked"
    );
    assert!(
        asked_of(chain, SERVICE).is_empty(),
        "the route waits behind it"
    );
}

#[test]
fn another_managers_preferred_service_leaves_an_agent_on_its_route() {
    let world = world();
    let chain = &world.chain;
    bo_relay_served(chain);
    routed(chain, "shared", &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, "shared");
    prefer(chain, BO, "shared", &[(BO_RELAY, Wire::Harness)]);
    world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        asked_of(chain, BO_RELAY).is_empty(),
        "Bo's preference is Bo's agents'"
    );
    assert!(!called(chain).is_empty(), "the route is asked");
}

#[test]
fn a_kept_preferred_service_down_falls_back_to_the_route() {
    let world = world();
    let chain = &world.chain;
    routed(chain, "shared", &[(SERVICE, Wire::Harness)]).unwrap();
    provided(chain, "shared");
    prefer(chain, ADA, "shared", &[("unserved", Wire::Harness)]);
    world.mention("m1", "hello");
    chain.at(2, 0);
    assert!(
        !called(chain).is_empty(),
        "the route serves while the preferred one is down"
    );
}

#[test]
fn a_managers_preferred_service_is_asked_before_a_ready_offer_of_its_provider() {
    let mut world = world();
    super::accounts::harness_wired(&world);
    super::accounts::offered(&mut world, &["a"]);
    let chain = &world.chain;
    bo_relay_served(chain);
    prefer(chain, ADA, PROVIDER, &[(BO_RELAY, Wire::Harness)]);
    world.mention("m1", "hello");
    chain.at(4, 0);
    assert!(
        !asked_of(chain, BO_RELAY).is_empty(),
        "the preferred one is asked"
    );
    assert!(
        asked_of(chain, SERVICE).is_empty(),
        "the offer waits behind it"
    );
}
