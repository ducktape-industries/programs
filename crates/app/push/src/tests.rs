mod batches;
mod linked;
mod registration;
mod says;
mod through;

use super::*;
use crosspond_trait::mock::{self, StandIn};
use crosspond_trait::{Here, Linked};
use program::{Cause, Env, MockChain, MockHost, Origin};
use std::cell::Cell;

const KEY: Key = [42; 32];
const LINK: LinkId = 7;
const MESSAGE: u64 = 81;
const OWNER: u64 = 15;
const GUEST: u64 = 18;

#[test]
fn a_device_is_answered_what_it_asks_of_the_role() {
    conformance::answers::<push_role::Contract, Push>();
}

fn relay() -> RelayAt {
    RelayAt {
        at: "https://push.example.org".into(),
        key: [5; 32],
        web: Some(vec![4; 65]),
    }
}

thread_local! {
    static CLOSED: Cell<bool> = const { Cell::new(false) };
}

struct Crosspond;

impl Program for Crosspond {
    const NAME: &'static str = "bridge";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Crosspond: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl StandIn for Crosspond {
    fn linked(_: &QueryCtx, link: LinkId, _: Option<String>) -> Result<Option<Linked>, Error> {
        let row = crosspond_trait::Link {
            closed: CLOSED.get(),
            ..mock::confirmed([4; 32], "peer", 3)
        };
        Ok((link == LINK).then(|| mock::linked(row, None)))
    }

    fn here(_: &QueryCtx) -> Result<Here, Error> {
        Ok(mock::home([2; 32]))
    }

    fn sent_over(_: &QueryCtx, message: u64, role: &str) -> Result<Option<LinkId>, Error> {
        Ok((message == MESSAGE && role == ROLE).then_some(LINK))
    }
}

struct Roster;

impl Program for Roster {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        use programs_role::{Holder, Query, Reply};
        Ok(match query {
            Query::Names { names, .. } => {
                assert_eq!(names, ["renamed"]);
                programs_role::mock::held(names, Some(Holder::Account(OWNER)))
            }
            Query::Renames(_) => Reply::Renames(Vec::new()),
            Query::Program(_) => Reply::Program {
                height: 1,
                entry: None,
            },
            other => panic!("{other:?}"),
        })
    }
}

fn setup() -> MockHost {
    CLOSED.set(false);
    let host = MockHost::default();
    host.sibling::<Crosspond>(Crosspond::NAME, &MockHost::default());
    host.sibling::<Roster>(Roster::NAME, &MockHost::default());
    host
}

fn env() -> Env {
    Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, Crosspond::NAME),
        ..MockHost::env("renamed")
    }
}

fn delivery(source: &str, seq: u64) -> Env {
    Env {
        cause: Cause::Message(MessageId {
            program: source.to_owned(),
            seq,
        }),
        ..env().from_program(source, Some(GUEST))
    }
}

fn inbound(key: Key) -> Option<Authority> {
    Some(Authority {
        key,
        path: Path::Linked {
            source: End {
                network: [4; 32],
                link: 3,
            },
            relay: End {
                network: [2; 32],
                link: LINK,
            },
        },
    })
}

#[test]
fn only_the_peers_proven_role_changes_its_own_authority() {
    let host = setup();
    let ctx = host.query(env());
    for origin in [
        env().signed(KEY.to_vec(), Some(OWNER)),
        delivery("lookalike", MESSAGE),
        delivery(Crosspond::NAME, MESSAGE + 1),
    ] {
        assert!(delegated(&host.exec(origin), Some(KEY)).is_err());
        assert_eq!(sender(&ctx, Some(LINK)).unwrap(), None);
    }
    let from = host.exec(delivery(Crosspond::NAME, MESSAGE));
    delegated(&from, Some(KEY)).unwrap();
    assert_eq!(sender(&ctx, Some(LINK)).unwrap(), inbound(KEY));
    assert_eq!(sender(&ctx, Some(LINK + 1)).unwrap(), None);
    assert_eq!(sender(&ctx, None).unwrap(), None);
    delegated(&from, Some([8; 32])).unwrap();
    assert_eq!(sender(&ctx, Some(LINK)).unwrap(), inbound([8; 32]));
    assert!(delegated(&host.exec(delivery(Crosspond::NAME, MESSAGE + 1)), None).is_err());
    assert_eq!(sender(&ctx, Some(LINK)).unwrap(), inbound([8; 32]));
    delegated(&from, None).unwrap();
    assert_eq!(sender(&ctx, Some(LINK)).unwrap(), None);
    delegated(&from, Some(KEY)).unwrap();
    CLOSED.set(true);
    assert_eq!(sender(&ctx, Some(LINK)).unwrap(), None);
}

#[test]
fn only_the_holder_or_vote_can_delegate_and_local_delivery_needs_no_link() {
    let host = setup();
    let route = Routed {
        link: Some(LINK),
        key: KEY,
        relay: relay(),
    };
    let guest = host.exec(env().signed(vec![1], Some(GUEST)));
    assert!(may_set_route(&guest).is_err());
    let owner = host.exec(env().signed(vec![2], Some(OWNER)));
    let vote = host.exec(env().from_program("valset", Some(GUEST)));
    may_set_route(&owner).unwrap();
    may_set_route(&vote).unwrap();
    let check = |packet: Packet, key| {
        assert_eq!(packet.to, LINK);
        assert_eq!(packet.role, ROLE);
        let told = abi::decode::<Op>(&packet.op).unwrap();
        assert_eq!(told, Op::Delegated { key });
    };
    let change = delegation(&owner, Some(&route)).unwrap();
    assert_eq!(change.grant, Some((LINK, KEY)));
    assert_eq!(change.revoke, None);
    check(packet(LINK, Some(KEY), OWNER), Some(KEY));
    ROUTED.put(&owner, &route);
    assert_eq!(sender(&owner, None).unwrap(), None);
    assert_eq!(delegation(&owner, Some(&route)).unwrap().revoke, None);
    let change = delegation(&vote, None).unwrap();
    assert_eq!(change.revoke, Some(LINK));
    assert_eq!(change.grant, None);
    check(packet(LINK, None, OWNER), None);
    let moved = delegation(
        &vote,
        Some(&Routed {
            link: Some(9),
            key: KEY,
            relay: relay(),
        }),
    )
    .unwrap();
    assert_eq!(moved.revoke, Some(LINK));
    assert_eq!(moved.grant, Some((9, KEY)));
    ROUTED.remove(&owner);
    let local = Routed {
        link: None,
        key: KEY,
        relay: relay(),
    };
    assert!(delegation(&vote, Some(&local)).unwrap().grant.is_none());
    ROUTED.put(&owner, &local);
    assert_eq!(sender(&owner, None).unwrap(), outbound(&owner).unwrap());
    assert_eq!(sender(&owner, None).unwrap().unwrap().key, KEY);
    assert!(delegation(&owner, None).unwrap().revoke.is_none());
}

fn older(link: Option<LinkId>) -> Route {
    Route {
        link,
        key: KEY,
        relay: Relay {
            at: "https://push.example.org".into(),
            key: [5; 32],
        },
    }
}

#[test]
fn a_route_set_before_relays_named_a_web_key_sends_nothing_and_gives_its_link_back() {
    let host = setup();
    let owner = host.exec(env().signed(vec![2], Some(OWNER)));
    ROUTE.put(&owner, &older(Some(LINK)));
    assert_eq!(outbound(&owner).unwrap(), None);
    assert_eq!(delegation(&owner, None).unwrap().revoke, Some(LINK));
    let here = Routed {
        link: None,
        key: KEY,
        relay: relay(),
    };
    let moved = delegation(&owner, Some(&here)).unwrap();
    assert_eq!((moved.revoke, moved.grant), (Some(LINK), None));

    let mut chain = MockChain::founded(env().roles);
    let push = chain.seat_awaiting::<Push>("renamed");
    chain.seat::<Roster>(Roster::NAME);
    chain.hold([2; 32], OWNER);
    ROUTE.put(&push.exec(env()), &older(None));
    let set = Op::SetRoute {
        route: Some(here.clone()),
    };
    let signed = Origin::Signed(vec![2; 32]);
    chain.submit(signed, "renamed", &set).unwrap();
    let ctx = push.query(env());
    assert_eq!(ROUTE.get(&ctx).unwrap(), None);
    assert_eq!(ROUTED.get(&ctx).unwrap(), Some(here));
}

#[test]
fn the_relay_asks_sender_and_reads_its_reply_in_push_contracts_bytes() {
    for link in [Some(LINK), None] {
        assert_eq!(
            abi::encode(&Query::Sender { link }),
            push_contract::sender_query(link)
        );
    }
    let authority = Authority {
        key: KEY,
        path: Path::Local {
            network: b"network".to_vec(),
        },
    };
    let answered = abi::encode(&Reply::Authority(Some(authority.clone())));
    assert_eq!(
        push_contract::sender_reply(&answered),
        Some(Some(authority))
    );
    let unregistered = abi::encode(&Reply::Authority(None));
    assert_eq!(push_contract::sender_reply(&unregistered), Some(None));
    let another_reply = abi::encode(&Reply::Routed(None));
    assert_eq!(push_contract::sender_reply(&another_reply), None);
}
