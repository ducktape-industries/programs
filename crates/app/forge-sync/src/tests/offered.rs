//! The switch for another network's code, as whoever has the link to it finds it.
use ::program::preview::LinkAction;
use crosspond_contract::offered::{GET_NEWER, Offered, TRY_AGAIN, TURN_OFF, TURN_ON};
use crosspond_contract::{Decision, Op as Links};
use store::labels::LinkPreviews;
use validators_role::{Motion, Op as Ballot, Part, Query as Ask, Reply as Said, Voter};

use super::copies::{copy_op, end_copy_op, in_step, is_linked, offered_but_unlinked};
use super::*;
use crate::{CODE, ROLE};

const NODE_AT: &str = "https://node.example.org";

fn path(network: NetworkId) -> Vec<String> {
    let origin = NODE_AT.to_owned();
    let rest = Offered { network, origin }.path().unwrap();
    let whole = [CODE.to_owned()].into_iter().chain(rest);
    whole.chain([REPO.to_owned()]).collect()
}

/// Validators of whom `HOLDER` is the only one.
fn one_votes(host: &MockHost) {
    let answer = |_: Env, request: &[u8]| {
        Ok(abi::encode(&match decoded(request)? {
            Ask::Voters => Said::Voters(vec![Open::of(&Voter {
                key: NODE.to_vec(),
                computer: None,
                votes: Some(HOLDER),
            })]),
            Ask::Votes { .. } => Said::Votes {
                needed: 1,
                page: store::PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                },
            },
            other => return Err(unsupported(other)),
        }))
    };
    let validators = MockHost::role(abi::role::VALIDATORS);
    host.borrow_mut()
        .siblings
        .insert(validators, Box::new(answer));
}

fn called(host: &MockHost, path: Vec<String>) -> Option<String> {
    let asked = Query::LinkPreviews(LinkPreviews {
        paths: vec![path],
        page: crate::PageRequest::default(),
    });
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::LinkPreviews(labels) => labels.items[0].1.clone(),
        other => panic!("{other:?}"),
    }
}

fn offers(host: &MockHost, path: Vec<String>, reader: AccountNumber) -> Vec<LinkAction> {
    let asked = Query::LinkActions { path, reader };
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::LinkActions(offers) => offers,
        other => panic!("{other:?}"),
    }
}

fn labels(host: &MockHost) -> Vec<String> {
    let offers = offers(host, path(THEM), HOLDER).into_iter();
    offers.map(|offer| offer.label).collect()
}

fn sends(host: &MockHost, label: &str, reader: AccountNumber) -> (String, Vec<u8>) {
    let mut offers = offers(host, path(THEM), reader).into_iter();
    let offer = offers.find(|offer| offer.label == label).unwrap();
    let [sent] = offer.sends.try_into().unwrap();
    (sent.program, sent.op)
}

fn by(role: &str, op: &impl borsh::BorshSerialize) -> Part {
    Part::Role {
        role: role.to_owned(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

#[test]
fn one_press_links_the_two_lets_the_code_come_and_begins_the_copy_by_a_name_that_says_whose_it_is()
{
    let (host, world) = host();
    one_votes(&host);
    world.borrow_mut().unlinked = offered_but_unlinked();
    let name = called(&host, path(THEM));
    assert_eq!(name.as_deref(), Some("Code from sealpond"));
    assert_eq!(labels(&host), [TURN_ON]);
    let reach = Links::Reach {
        network: THEM,
        origin: NODE_AT.to_owned(),
    };
    let take = Links::Decide {
        network: THEM,
        decision: Decision::Take {
            role: ROLE.to_owned(),
            welcome: None,
        },
    };
    let copy = Op::Copy {
        network: THEM,
        repo: REPO.into(),
        local: format!("sealpond-{REPO}"),
    };
    let crosspond = abi::role::CROSSPOND;
    let motion = Motion::Together(vec![
        by(crosspond, &reach),
        by(crosspond, &take),
        by(ROLE, &copy),
    ]);
    let (program, alone) = sends(&host, TURN_ON, HOLDER);
    assert_eq!(program, MockHost::role(abi::role::VALIDATORS));
    assert_eq!(
        decoded::<Ballot>(&alone).unwrap(),
        Ballot::Vote(motion.clone())
    );
    let (_, asked) = sends(&host, TURN_ON, STRANGER);
    let Ballot::Propose { motion: same, .. } = decoded(&asked).unwrap() else {
        panic!("whoever has no vote asks for one");
    };
    assert_eq!(same, motion);
}

#[test]
fn what_is_offered_follows_how_the_copy_stands() {
    let (host, world) = host();
    one_votes(&host);
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    assert_eq!(labels(&host), [TRY_AGAIN, TURN_OFF]);
    let seek = crosspond_role::Op::Seek { network: THEM };
    let again = (CROSSPOND.to_owned(), abi::encode(&seek));
    assert_eq!(sends(&host, TRY_AGAIN, STRANGER), again);
    world.borrow_mut().unlinked = None;
    assert_eq!(labels(&host), [TURN_OFF]);
    is_linked(&host);
    assert_eq!(labels(&host), [TURN_OFF]);
    let refusal = abi::Refusal::new(code::NOT_FOUND, "no repository programs");
    answered(&host, 1, Err(refusal));
    assert_eq!(labels(&host), [TRY_AGAIN, TURN_OFF]);
    let syncs = (PROGRAM.to_owned(), abi::encode(&sync_op()));
    assert_eq!(sends(&host, TRY_AGAIN, STRANGER), syncs);
    let (_, off) = sends(&host, TURN_OFF, HOLDER);
    let ends = Ballot::Vote(by(ROLE, &end_copy_op()).motion());
    assert_eq!(decoded::<Ballot>(&off).unwrap(), ends);
    run(&host, signed(HOLDER), end_copy_op()).unwrap();
    assert_eq!(labels(&host), [TURN_ON]);
}

#[test]
fn a_copy_in_step_offers_what_is_new_and_one_whose_role_or_link_closed_to_begin_again() {
    let (host, world) = host();
    one_votes(&host);
    in_step(&host, &world);
    assert_eq!(labels(&host), [GET_NEWER, TURN_OFF]);
    let syncs = (PROGRAM.to_owned(), abi::encode(&sync_op()));
    assert_eq!(sends(&host, GET_NEWER, STRANGER), syncs);
    world.borrow_mut().shut = true;
    assert_eq!(labels(&host), [TURN_ON]);
    world.borrow_mut().closed = true;
    world.borrow_mut().unlinked = offered_but_unlinked();
    assert_eq!(labels(&host), [TURN_ON]);
}

/// Anybody can write such a link.
#[test]
fn a_link_that_names_no_network_known_here_offers_nothing_and_has_no_name() {
    let (host, _) = host();
    one_votes(&host);
    let mut of_another_kind = path(THEM);
    of_another_kind[0] = "from".to_owned();
    let mut short = path(THEM);
    short.pop();
    for nothing in [path([8; 32]), of_another_kind, short, Vec::new()] {
        assert_eq!(called(&host, nothing.clone()), None, "{nothing:?}");
        assert_eq!(offers(&host, nothing.clone(), HOLDER), [], "{nothing:?}");
    }
}
