//! Who serves a service: nobody from Register, anyone, an Assign list, or the keys of the accounts
//! an ownership policy admits, asked at each election.
use super::*;

fn policed_chain() -> MockChain {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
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
    serve(&chain, ADA, &[SERVICE]).unwrap();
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
    serve(&chain, ADA, &[SERVICE]).unwrap();
    serve(&chain, BO, &[SERVICE]).unwrap();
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
        serve(&chain, key, &[SERVICE]).unwrap();
    }
    assert_eq!(
        serving(&chain, SERVICE),
        [ADA.to_vec()],
        "Bo's account is not admitted and STRANGER's key has none"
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
        (3, 1),
        "keys admitted after they served serve with no new Serve"
    );
    let mut both = vec![ADA.to_vec(), BO.to_vec()];
    both.sort();
    assert_eq!(serving(&chain, SERVICE), both);
}

#[test]
fn a_policy_open_to_anyone_serves_each_key_that_has_an_account() {
    let chain = policed_chain();
    account(&chain, BO, "Bo");
    let open = ownership::Op::Create {
        name: "anyone".into(),
        write: ownership::Writers::Anyone,
    };
    let made = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &open)
        .unwrap();
    choose(&chain, Servers::Policy(abi::decode(&made).unwrap())).unwrap();
    serve(&chain, STRANGER, &[SERVICE]).unwrap();
    serve(&chain, BO, &[SERVICE]).unwrap();
    assert_eq!(serving(&chain, SERVICE), [BO.to_vec()]);
    for _ in 0..2 {
        asked(&chain);
    }
    assert_eq!(assigned(&chain, BO).len(), 2);
    assert!(refusals(&chain).is_empty());
}

#[test]
fn a_service_from_before_servers_keeps_its_empty_list_open() {
    let chain = policed_chain();
    let ctx = chain.host(PROGRAM).exec(MockHost::env(PROGRAM));
    crate::state::SERVERS.remove(&ctx, &SERVICE.to_owned());
    assert_eq!(chosen(&chain), Some(Servers::Anyone));
    serve(&chain, ADA, &[SERVICE]).unwrap();
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec()]);
    asked(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
}
