//! Who serves a service: nobody from Register, anyone, an Assign list, or the keys of the accounts
//! an ownership policy admits, asked at each election.
use super::*;

fn policed_chain() -> MockChain {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    registered(&chain);
    chain
}

fn choose(chain: &MockChain, servers: Servers) -> Result<Vec<u8>, Error> {
    let op = Op::Servers {
        service: SERVICE.into(),
        servers,
    };
    submit(chain, OWNER, &op)
}

fn chosen(chain: &MockChain) -> Option<Servers> {
    let asked = Query::Servers {
        service: SERVICE.into(),
    };
    let Reply::Servers(servers) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Servers answers Servers");
    };
    servers
}

fn account(chain: &MockChain, key: [u8; 32], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain
        .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

fn listing(accounts: &[AccountNumber]) -> ownership::Writers {
    let parties = accounts
        .iter()
        .map(|account| ownership::Party::Account(*account));
    ownership::Writers::Listed(parties.collect())
}

fn policy(chain: &MockChain, accounts: &[AccountNumber]) -> ownership::PolicyId {
    let create = ownership::Op::Create {
        name: "serving".into(),
        write: listing(accounts),
    };
    let made = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

fn asked(chain: &MockChain) {
    ask(chain, http_request(SERVICE, "/v1/messages", Vec::new()));
}

fn refusals(chain: &MockChain) -> Vec<String> {
    let refused = answers(chain)
        .into_iter()
        .map(|answer| answer.unwrap_err().code);
    refused.collect()
}

#[test]
fn a_registered_service_is_served_by_nobody_until_its_owner_chooses() {
    let chain = policed_chain();
    assert_eq!(chosen(&chain), Some(Servers::Nobody));
    runs_egress(&chain, ADA);
    assert!(serving(&chain, SERVICE).is_empty());
    asked(&chain);
    assert_eq!(refusals(&chain), [code::NOT_FOUND]);
    let not_owner = Op::Servers {
        service: SERVICE.into(),
        servers: Servers::Anyone,
    };
    let refused = submit(&chain, OTHER, &not_owner).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    choose(&chain, Servers::Anyone).unwrap();
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec()]);
    asked(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
    assert_eq!(refusals(&chain).len(), 1);
}

#[test]
fn an_empty_assign_closes_a_service_and_a_list_serves_its_keys() {
    let chain = policed_chain();
    choose(&chain, Servers::Anyone).unwrap();
    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    let assign = |nodes: Vec<Vec<u8>>| Op::Assign {
        service: SERVICE.into(),
        nodes,
    };
    submit(&chain, OWNER, &assign(Vec::new())).unwrap();
    assert_eq!(chosen(&chain), Some(Servers::Nobody));
    assert!(serving(&chain, SERVICE).is_empty());
    submit(&chain, OWNER, &assign(vec![BO.to_vec()])).unwrap();
    assert_eq!(chosen(&chain), None, "the Assign list decides");
    assert_eq!(serving(&chain, SERVICE), [BO.to_vec()]);
    choose(&chain, Servers::Nobody).unwrap();
    let Reply::Service(Some(row)) = chain
        .query(
            PROGRAM,
            &Query::Service {
                name: SERVICE.into(),
            },
        )
        .unwrap()
    else {
        panic!("the service is registered");
    };
    assert!(row.nodes.is_empty(), "Servers replaces the Assign list");
}

#[test]
fn a_policy_serves_the_keys_of_the_accounts_it_admits_at_each_election() {
    let chain = policed_chain();
    let ada = account(&chain, ADA, "Ada");
    let bo = account(&chain, BO, "Bo");
    let admitting = policy(&chain, &[ada]);
    let unknown = choose(&chain, Servers::Policy(admitting + 100)).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
    choose(&chain, Servers::Policy(admitting)).unwrap();
    assert_eq!(chosen(&chain), Some(Servers::Policy(admitting)));
    for key in [ADA, BO, STRANGER] {
        runs_egress(&chain, key);
    }
    assert_eq!(
        serving(&chain, SERVICE),
        [ADA.to_vec()],
        "neither Bo's account nor the one STRANGER's node was given is admitted"
    );
    for _ in 0..2 {
        asked(&chain);
    }
    assert_eq!(assigned(&chain, ADA).len(), 2);
    assert!(refusals(&chain).is_empty());
    assert!(assigned(&chain, BO).is_empty());
    let narrowed = ownership::Op::Edit {
        name: "serving".into(),
        policy: admitting,
        write: ownership::Writers::Owner,
    };
    chain
        .submit(
            Origin::Signed(OWNER.to_vec()),
            ownership::PROGRAM,
            &narrowed,
        )
        .unwrap();
    asked(&chain);
    assert_eq!(refusals(&chain), [code::NOT_FOUND]);
    assert!(serving(&chain, SERVICE).is_empty());
    let readmitted = ownership::Op::Edit {
        name: "serving".into(),
        policy: admitting,
        write: listing(&[ada, bo]),
    };
    chain
        .submit(
            Origin::Signed(OWNER.to_vec()),
            ownership::PROGRAM,
            &readmitted,
        )
        .unwrap();
    for _ in 0..2 {
        asked(&chain);
    }
    assert_eq!(
        (assigned(&chain, ADA).len(), assigned(&chain, BO).len()),
        (2, 2),
        "a node admitted later answers with nothing sent of its own"
    );
    let mut both = vec![ADA.to_vec(), BO.to_vec()];
    both.sort();
    assert_eq!(serving(&chain, SERVICE), both);
}

#[test]
fn a_policy_open_to_anyone_serves_each_key_that_has_an_account() {
    let chain = policed_chain();
    account(&chain, BO, "Bo");
    let revoked = identity::Op::Revoke {
        account: account(&chain, STRANGER, "Stranger"),
    };
    let by_the_vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain
        .submit(by_the_vote, identity::PROGRAM, &revoked)
        .unwrap();
    let open = ownership::Op::Create {
        name: "anyone".into(),
        write: ownership::Writers::Anyone,
    };
    let made = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &open)
        .unwrap();
    choose(&chain, Servers::Policy(abi::decode(&made).unwrap())).unwrap();
    runs_egress(&chain, STRANGER);
    runs_egress(&chain, BO);
    assert_eq!(serving(&chain, SERVICE), [BO.to_vec()]);
    for _ in 0..2 {
        asked(&chain);
    }
    assert_eq!(assigned(&chain, BO).len(), 2);
    assert!(refusals(&chain).is_empty());
}

#[test]
fn a_service_from_before_servers_with_no_endpoint_is_served_by_no_one() {
    let chain = policed_chain();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    crate::state::SERVERS.remove(&ctx, &SERVICE.to_owned());
    let cleared = Op::Endpoint {
        service: SERVICE.into(),
        endpoint: None,
    };
    submit(&chain, OWNER, &cleared).unwrap();
    assert_eq!(chosen(&chain), Some(Servers::Nobody));
    runs_egress(&chain, ADA);
    assert!(serving(&chain, SERVICE).is_empty());
    asked(&chain);
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(refusals(&chain), [code::NOT_FOUND]);
}

fn by_the_vote(chain: &MockChain, op: &Op) {
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, PROGRAM, op).unwrap();
}

#[test]
fn a_registered_service_outlives_the_web_and_stops_on_a_node_whose_owner_takes_http_back() {
    let chain = policed_chain();
    let endpoint = endpoint_needing(&chain, SERVICE, vec![Capability::Http]);
    submit(&chain, OWNER, &endpoint).unwrap();
    choose(&chain, Servers::Anyone).unwrap();
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Http]);
    let off = Op::Servers {
        service: HTTP.into(),
        servers: Servers::Nobody,
    };
    let refused = submit(&chain, OWNER, &off).unwrap_err();
    let ask = "Ask the person who manages each validator's computer, never the computer's own account, to send this op as a vote of the role egress";
    assert!(refused.message.ends_with(ask), "{refused}");
    by_the_vote(&chain, &off);
    assert!(serving(&chain, HTTP).is_empty());
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec()]);
    let allow = halo::Op::Allow {
        node: ADA.to_vec(),
        grants: vec![Capability::Submit],
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), halo::PROGRAM, &allow)
        .unwrap();
    assert!(serving(&chain, SERVICE).is_empty());
}

#[test]
fn a_service_no_one_chose_servers_for_is_answered_by_any_node_with_its_endpoints_grants() {
    let chain = founded(MockHost::roles());
    let unchosen = |service: &str| {
        let asked = Query::Servers {
            service: service.into(),
        };
        let Reply::Servers(servers) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Servers answers Servers");
        };
        servers
    };
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit]);
    for service in RESERVED {
        assert_eq!(unchosen(service), Some(Servers::Nobody), "{service}");
        assert!(serving(&chain, service).is_empty(), "{service}");
    }
    ask(&chain, relay(b""));
    assert_eq!(refusals(&chain), [code::NOT_FOUND]);
    let endpoint = endpoint_needing(&chain, RELAY, vec![Capability::Http]);
    let refused = submit(&chain, OWNER, &endpoint).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    by_the_vote(&chain, &endpoint);
    assert_eq!(unchosen(RELAY), Some(Servers::Anyone));
    assert!(
        serving(&chain, RELAY).is_empty(),
        "a node whose egress lacks the grant does not answer"
    );
    place(&chain, ADA, vec![Capability::Http]);
    assert_eq!(serving(&chain, RELAY), [ADA.to_vec()]);
    ask(&chain, relay(b""));
    assert_eq!(assigned(&chain, ADA).len(), 1);
}

#[test]
fn http_alone_is_answered_without_an_endpoint_and_only_with_the_http_grant() {
    let chain = founded(MockHost::roles());
    for service in RESERVED {
        let open = Op::Servers {
            service: service.into(),
            servers: Servers::Anyone,
        };
        by_the_vote(&chain, &open);
    }
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit]);
    assert!(serving(&chain, HTTP).is_empty());
    place(&chain, ADA, vec![Capability::Http]);
    assert_eq!(serving(&chain, HTTP), [ADA.to_vec()]);
    assert!(serving(&chain, RELAY).is_empty());
    assert!(serving(&chain, CROSSPOND).is_empty());
}

#[test]
fn the_vote_that_turns_the_web_on_or_off_says_what_agents_can_then_do() {
    use describe::{Value, field};
    let turned = |servers| {
        let service = HTTP.to_owned();
        crate::describe(&Op::Servers { service, servers })
    };
    let on = turned(Servers::Anyone);
    assert_eq!(on.title, "Turn web access on");
    assert_eq!(on.fields, [field("then", Value::text(crate::TURNED_ON))]);
    let off = turned(Servers::Nobody);
    assert_eq!(off.title, "Turn web access off");
    assert_eq!(off.fields, [field("then", Value::text(crate::TURNED_OFF))]);
}
