use super::*;
use approvals_contract::{Answer as Decision, Answered, Approval, State, Target};
use halo_contract::Capability;

const SIGNER: u64 = 12;
const RELAY: &[u8] = &[0x34; 32];
const FIRST: Attempt = Attempt {
    approval: 6,
    number: 1,
};
const PERMITTED: Item<bool> = Item::new("permitted");

fn grants(enabled: bool) -> halo::Grants {
    let mut grants = vec![Capability::Submit, Capability::Lane];
    if enabled {
        grants.insert(0, Capability::Http);
    }
    halo::Grants {
        grants,
        targets: Vec::new(),
    }
}

struct Permissions;
impl Program for Permissions {
    const NAME: &'static str = halo::PROGRAM;
    type Op = ();
    type Query = halo::Query;
    type Reply = halo::Reply;

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let granted = grants(PERMITTED.get(ctx)?.unwrap_or_default());
        let slot = halo::Placement {
            id: 1,
            node: RELAY.to_vec(),
            program: PROGRAM.into(),
            code: abi::BlobId::Sha256([3; 32]),
            grants: granted.grants.clone(),
            folder: None,
            by: SIGNER,
            since: 1,
        };
        match query {
            halo::Query::Lane { name } => {
                let listed = rig::lane(name, halo::Class::Client);
                Ok(halo::Reply::Lane(Some(listed)))
            }
            halo::Query::SlotOf { program, node } if program == PROGRAM => {
                Ok(halo::Reply::SlotOf((node == RELAY).then_some(slot)))
            }
            halo::Query::SlotsOf { program, .. } if program == PROGRAM => {
                Ok(halo::Reply::SlotsOf {
                    height: ctx.env().height,
                    placements: vec![slot],
                    next: None,
                })
            }
            halo::Query::Grants { program } if program == PROGRAM => {
                Ok(halo::Reply::Grants(Some(granted)))
            }
            other => panic!("crosspond asks halo no {other:?} here"),
        }
    }
}

struct Requests;
impl Program for Requests {
    const NAME: &'static str = approvals_contract::PROGRAM;
    type Op = ();
    type Query = approvals_contract::Query;
    type Reply = approvals_contract::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let approvals_contract::Query::Approval { n } = query else {
            panic!()
        };
        let vote = halo::Op::Grants {
            program: if n == 5 { BOARD } else { PROGRAM }.into(),
            grants: Some(grants(true)),
        };
        let decision = Decision {
            by: if n == 4 { ALICE } else { SIGNER },
            height: 3,
            answered: if n == 2 {
                Answered::Declined
            } else {
                Answered::Ran
            },
        };
        Ok(approvals_contract::Reply::Approval(Some(Approval {
            n,
            asker: if n == 3 { SIGNER } else { ALICE },
            target: Target::Vote {
                role: role::HALO.to_owned(),
                op: abi::encode(&vote),
            },
            why: String::new(),
            signers: vec![SIGNER],
            height: 2,
            state: if n == 1 { State::Open } else { State::Closed },
            answers: if n == 1 { vec![] } else { vec![decision] },
        })))
    }
}

fn permit(chain: &MockChain, enabled: bool) {
    PERMITTED.put(
        &chain.host(halo::PROGRAM).exec(MockHost::env(halo::PROGRAM)),
        &enabled,
    );
}

fn offer() -> MockChain {
    let mut chain = seated_at_founding(roles());
    chain.seat::<Permissions>(halo::PROGRAM);
    chain.seat::<Requests>(approvals_contract::PROGRAM);
    chain.at(0, GENESIS);
    let anchor = Anchor {
        network: THERE,
        name: THERE_NAME.into(),
        epoch_length: EPOCH_LENGTH,
        epoch: 1,
        kind: CertificateKind::Ed25519SimplexFinalize,
        validators: seat_keys(&[1, 2, 3]),
        relays: vec![],
        ports: vec![PORT.into()],
    };
    chain
        .init(
            PROGRAM,
            &Founding {
                offered: vec![anchor],
                ..Founding::default()
            },
        )
        .unwrap();
    chain.at(1, GENESIS);
    let prepare = Op::Introduce {
        invitation: Invitation {
            network: THERE,
            origin: "https://node.example".into(),
            asker: ALICE,
            signer: SIGNER,
        },
    };
    assert!(submit(&chain, USER, &prepare).is_err());
    vote(&chain, &prepare).unwrap();
    chain.at(4, GENESIS);
    chain
}

fn pending(chain: &MockChain) -> Option<Introduction> {
    ask(chain, &Query::Introduction, |answer| match answer {
        Reply::Introduction(value) => Some(value),
        _ => None,
    })
}

fn response() -> Op {
    let built = there(vec![Epoch::seated(&[1, 2, 3], vec![])])
        .pop()
        .unwrap();
    Op::Discovered {
        attempt: FIRST,
        header: built.header,
        halos: joining_relays(),
        proof: built.relays,
    }
}

#[test]
fn the_ask_the_answer_and_the_enacted_grant_are_all_required() {
    let chain = offer();
    let connect = Op::Connect { approval: 6 };
    assert!(submit(&chain, USER, &connect).is_err());
    permit(&chain, true);
    assert!(submit(&chain, STRANGER, &connect).is_err());
    for approval in 1..=5 {
        assert!(submit(&chain, USER, &Op::Connect { approval }).is_err());
    }
    assert_eq!(pending(&chain).unwrap().discovery, Discovery::Offered);
    let reply = response();
    assert!(submit(&chain, STRANGER, &reply).is_err());
    submit(&chain, USER, &connect).unwrap();
    assert_eq!(
        pending(&chain).unwrap().discovery,
        Discovery::Requested(FIRST)
    );
    assert!(link_of(&chain, LINK).is_none());
    permit(&chain, false);
    assert!(submit(&chain, RELAY, &reply).is_err());
    assert!(link_of(&chain, LINK).is_none());
}

#[test]
fn a_signed_header_and_the_exact_halos_row_open_the_offer_once() {
    let chain = offer();
    permit(&chain, true);
    submit(&chain, USER, &Op::Connect { approval: 6 }).unwrap();
    let reply = response();
    let mut mixed = reply.clone();
    let Op::Discovered { halos, .. } = &mut mixed else {
        panic!()
    };
    halos[0].key = vec![8; 32];
    assert!(submit(&chain, RELAY, &mixed).is_err());
    let mut unsigned = reply.clone();
    let Op::Discovered { header, .. } = &mut unsigned else {
        panic!()
    };
    header.certificate.clear();
    assert!(submit(&chain, RELAY, &unsigned).is_err());
    assert!(link_of(&chain, LINK).is_none());
    assert_eq!(
        code_of(submit(&chain, STRANGER, &reply)),
        code::UNAUTHORIZED
    );
    submit(&chain, RELAY, &reply).unwrap();
    assert!(pending(&chain).is_none());
    let link = link_of(&chain, LINK).unwrap();
    assert_eq!(link.network, THERE);
    assert!(link.header.is_some());
    assert_eq!(link.peer, None);
    let relays = ask(
        &chain,
        &Query::Relays {
            after: None,
            limit: None,
        },
        |answer| match answer {
            Reply::Relays { relays, .. } => Some(relays),
            _ => None,
        },
    );
    assert_eq!(relays, [(LINK, joining_relays())]);
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert!(submit(&chain, RELAY, &reply).is_err());
    assert!(link_of(&chain, LINK + 1).is_none());
}

#[test]
fn a_manual_link_supersedes_the_pending_request() {
    let chain = offer();
    permit(&chain, true);
    submit(&chain, USER, &Op::Connect { approval: 6 }).unwrap();
    vote(&chain, &Op::Link { network: THERE }).unwrap();
    assert!(pending(&chain).is_none());
    assert!(submit(&chain, RELAY, &response()).is_err());
    assert!(link_of(&chain, LINK).unwrap().header.is_none());
}

#[test]
fn a_reported_failure_rearms_only_on_the_askers_new_attempt() {
    let chain = offer();
    permit(&chain, true);
    let connect = Op::Connect {
        approval: FIRST.approval,
    };
    submit(&chain, USER, &connect).unwrap();
    let why = String::from("the public node refused the proof");
    let failed = Op::DiscoveryFailed {
        attempt: FIRST,
        why: why.clone(),
    };
    assert_eq!(
        code_of(submit(&chain, STRANGER, &failed)),
        code::UNAUTHORIZED
    );
    submit(&chain, RELAY, &failed).unwrap();
    assert_eq!(
        pending(&chain).unwrap().discovery,
        Discovery::Failed {
            attempt: FIRST,
            why
        }
    );
    assert!(link_of(&chain, LINK).is_none());
    submit(&chain, USER, &connect).unwrap();
    let second = Attempt { number: 2, ..FIRST };
    assert_eq!(
        pending(&chain).unwrap().discovery,
        Discovery::Requested(second)
    );
    assert!(submit(&chain, RELAY, &failed).is_err());
    let mut result = response();
    assert!(submit(&chain, RELAY, &result).is_err());
    let Op::Discovered { attempt, .. } = &mut result else {
        panic!()
    };
    *attempt = second;
    submit(&chain, RELAY, &result).unwrap();
    assert!(pending(&chain).is_none());
}

#[test]
fn a_network_whose_halos_name_no_address_is_discovered_all_the_same() {
    let chain = offer();
    permit(&chain, true);
    submit(&chain, USER, &Op::Connect { approval: 6 }).unwrap();
    let halos = vec![Relay {
        key: vec![3; 32],
        at: String::new(),
    }];
    let epoch = Epoch {
        rows: vec![(halos_key(), abi::encode(&halos))],
        ..Epoch::seated(&[1, 2, 3], vec![])
    };
    let built = there(vec![epoch]).pop().unwrap();
    let reply = Op::Discovered {
        attempt: FIRST,
        header: built.header,
        halos,
        proof: built.relays,
    };
    submit(&chain, RELAY, &reply).unwrap();
    assert!(link_of(&chain, LINK).is_some());
}
