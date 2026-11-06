//! Who owns a service's key: the guard's record of it and the policy that narrows assigning it.
use super::*;
use crate::state::{SERVICES, Service};

fn owned_chain() -> MockChain {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain
}

fn record(chain: &MockChain) -> Option<ownership::Record> {
    let query = ownership::Query::Record {
        program: PROGRAM.into(),
        key: SERVICES.key(&SERVICE.to_owned()),
    };
    let ownership::Reply::Record(record) = chain.query(ownership::PROGRAM, &query).unwrap() else {
        panic!("Record answers a record");
    };
    record
}

fn assign(nodes: &[[u8; 32]]) -> Op {
    Op::Assign {
        service: SERVICE.into(),
        nodes: nodes.iter().map(|key| key.to_vec()).collect(),
    }
}

#[test]
fn egress_claims_each_service_it_registers() {
    assert_eq!(SERVICES.kind(), Some(<Service as store::Kind>::KIND));
    assert_eq!(<Service as store::Kind>::KIND, "egress.service");
}

#[test]
fn a_service_is_its_registrants_and_its_policy_decides_who_assigns() {
    let chain = owned_chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let record = record(&chain).expect("the guard recorded the service");
    assert_eq!(record.kind.as_deref(), Some("egress.service"));
    let ownership::Party::Account(owner) = record.owner else {
        panic!("an account registered it");
    };
    let anyone = access::Op::Set {
        program: PROGRAM.into(),
        key: service_key(SERVICE),
        list: Some(::program::Ownership::Anyone),
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), "access", &anyone)
        .unwrap();
    let refused = submit(&chain, OTHER, &assign(&[BO])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "its registrant's alone");
    let open = ownership::Op::Create {
        name: "open".into(),
        write: ownership::Writers::Anyone,
    };
    let opened = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &open)
        .unwrap();
    let relink_open = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: SERVICES.key(&SERVICE.to_owned()),
        policy: abi::decode(&opened).unwrap(),
    };
    chain
        .submit(
            Origin::Signed(OWNER.to_vec()),
            ownership::PROGRAM,
            &relink_open,
        )
        .unwrap();
    submit(&chain, OTHER, &assign(&[BO])).unwrap();
    let strict = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &strict)
        .unwrap();
    let policy: ownership::PolicyId = abi::decode(&made).unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: SERVICES.key(&SERVICE.to_owned()),
        policy,
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &relink)
        .unwrap();
    let refused = submit(&chain, OTHER, &assign(&[ADA])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    submit(&chain, OWNER, &assign(&[ADA])).unwrap();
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
    assert_eq!(
        (row.owner, row.nodes),
        (ownership::Party::Account(owner), vec![ADA.to_vec()])
    );
}

fn account_of_key(chain: &MockChain, key: &[u8]) -> AccountNumber {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(account)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key acts as an account");
    };
    account
}

fn service_owner(chain: &MockChain) -> ownership::Party {
    let asked = Query::Service {
        name: SERVICE.into(),
    };
    let Reply::Service(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the service is registered");
    };
    row.owner
}

#[test]
fn a_transferred_service_is_its_new_owners_to_report_assign_route_and_keep() {
    let chain = owned_chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let other = account_of_key(&chain, OTHER);
    let transfer = ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: SERVICES.key(&SERVICE.to_owned()),
        to: ownership::Party::Account(other),
    };
    chain
        .submit(
            Origin::Signed(OWNER.to_vec()),
            ownership::PROGRAM,
            &transfer,
        )
        .unwrap();
    let other_party = ownership::Party::Account(other);
    assert_eq!(service_owner(&chain), other_party);
    let listed = Query::Services {
        page: PageRequest::every(),
    };
    let Reply::Services(page) = chain.query(PROGRAM, &listed).unwrap() else {
        panic!("Services answers a page");
    };
    assert_eq!(page.items[0].owner, other_party);
    let refused = submit(&chain, OWNER, &assign(&[ADA])).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "its last owner");
    submit(&chain, OTHER, &assign(&[ADA])).unwrap();
    let unrouted = Op::Route {
        service: SERVICE.into(),
        route: None,
    };
    let refused = submit(&chain, OWNER, &unrouted).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "access asks the new owner"
    );
    submit(&chain, OTHER, &unrouted).unwrap();
    submit(&chain, OTHER, &assign(&[])).unwrap();
    let unregister = Op::Unregister {
        service: SERVICE.into(),
    };
    submit(&chain, OTHER, &unregister).unwrap();
    let refused = submit(&chain, OWNER, &register).unwrap_err();
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "reserved to the new owner"
    );
    submit(&chain, OTHER, &register).unwrap();
    assert_eq!(service_owner(&chain), other_party);
}

#[test]
fn a_service_given_to_a_group_is_listed_as_the_groups_and_stays_registered() {
    let chain = owned_chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let anyone = access::Op::Set {
        program: PROGRAM.into(),
        key: service_key(SERVICE),
        list: Some(::program::Ownership::Anyone),
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), "access", &anyone)
        .unwrap();
    let owner = account_of_key(&chain, OWNER);
    let keepers = ownership::Op::CreateGroup {
        name: "keepers".into(),
        manager: ownership::Party::Account(owner),
        members: vec![owner],
    };
    let made = chain
        .submit(Origin::Signed(OWNER.to_vec()), ownership::PROGRAM, &keepers)
        .unwrap();
    let group = ownership::Party::Group(abi::decode(&made).unwrap());
    let transfer = ownership::Op::Transfer {
        program: PROGRAM.into(),
        key: SERVICES.key(&SERVICE.to_owned()),
        to: group.clone(),
    };
    chain
        .submit(
            Origin::Signed(OWNER.to_vec()),
            ownership::PROGRAM,
            &transfer,
        )
        .unwrap();
    assert_eq!(service_owner(&chain), group);
    let listed = Query::Services {
        page: PageRequest::every(),
    };
    let Reply::Services(page) = chain.query(PROGRAM, &listed).unwrap() else {
        panic!("Services answers a page");
    };
    assert_eq!(page.items[0].owner, group);
    submit(&chain, OWNER, &assign(&[ADA])).unwrap();
    submit(&chain, OWNER, &assign(&[])).unwrap();
    let unregister = Op::Unregister {
        service: SERVICE.into(),
    };
    let refused = submit(&chain, OWNER, &unregister).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    assert_eq!(service_owner(&chain), group);
}

#[test]
fn only_whom_the_services_policy_admits_routes_it_or_sets_its_endpoint() {
    let chain = owned_chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let anyone = access::Op::Set {
        program: PROGRAM.into(),
        key: service_key(SERVICE),
        list: Some(::program::Ownership::Anyone),
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), "access", &anyone)
        .unwrap();
    let unrouted = Op::Route {
        service: SERVICE.into(),
        route: None,
    };
    let no_endpoint = Op::Endpoint {
        service: SERVICE.into(),
        endpoint: None,
    };
    for op in [&unrouted, &no_endpoint] {
        let refused = submit(&chain, OTHER, op).unwrap_err();
        assert_eq!(
            refused.code,
            code::UNAUTHORIZED,
            "the service's policy decides"
        );
        submit(&chain, OWNER, op).unwrap();
    }
}
