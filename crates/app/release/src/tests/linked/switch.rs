//! The switch for another network's updates, as whoever has the link to it finds it.
use ::program::preview::LinkAction;
use crosspond_contract::offered::{Offered, TURN_OFF, TURN_ON};
use validators_role::{Motion, Op as Vote, Part, Voter};

use super::*;
use crate::{FROM, ROLE};

const NODE: &str = "https://node.example.org";

fn path(network: NetworkId) -> Vec<String> {
    let origin = NODE.to_owned();
    let rest = Offered { network, origin }.path().unwrap();
    std::iter::once(FROM.to_owned()).chain(rest).collect()
}

fn called(chain: &MockChain, path: Vec<String>) -> Option<String> {
    let asked = Query::LinkPreviews(store::labels::LinkPreviews {
        paths: vec![path],
        page: PageRequest::default(),
    });
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkPreviews(labels) => labels.items[0].1.clone(),
        other => panic!("{other:?}"),
    }
}

fn offers(chain: &MockChain, path: Vec<String>) -> Vec<LinkAction> {
    let asked = Query::LinkActions { path, reader: RING };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkActions(offers) => offers,
        other => panic!("{other:?}"),
    }
}

/// What the switch's only button, `label`, has the validators decide.
fn asked_by(chain: &MockChain, label: &str) -> Vote {
    let offers = offers(chain, path(THERE_NETWORK));
    let [offer] = offers.as_slice() else {
        panic!("{offers:?}");
    };
    assert_eq!(offer.label, label);
    let [sent] = offer.sends.as_slice() else {
        panic!("{:?}", offer.sends);
    };
    assert_eq!(sent.program, MockHost::role(abi::role::VALIDATORS));
    abi::decode(&sent.op).unwrap()
}

fn by(role: &str, op: &impl borsh::BorshSerialize) -> Part {
    Part::Role {
        role: role.to_owned(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

/// A network gives its programs what names it likes, and may have its links kept by one that is no crosspond.
#[test]
fn the_switch_is_offered_where_crosspond_links_the_networks_under_whatever_name_it_runs() {
    const LINKS_THEM: &str = "here/links";
    let called_where_crosspond_runs_as = |runs_as: &'static str| {
        let host = host();
        let programs = move |env: Env, request: &[u8]| match decoded(request)? {
            programs_role::Query::Program(asked) if asked == CROSSPOND => {
                let entry = Entry {
                    program: runs_as.into(),
                    code: LIVE,
                    params: Vec::new(),
                };
                Ok(abi::encode(&programs_role::Reply::Program {
                    height: env.height,
                    entry: Some(entry),
                }))
            }
            _ => asks_programs(env, request),
        };
        {
            let mut held = host.borrow_mut();
            held.siblings.insert("programs".into(), Box::new(programs));
            held.siblings
                .insert(LINKS_THEM.into(), Box::new(asks_crosspond));
        }
        let env = Env {
            roles: MockHost::roles_and(roles(), abi::role::CROSSPOND, LINKS_THEM),
            ..base()
        };
        crate::offered::label(&host.query(env), &path(confirming::OFFERED)).unwrap()
    };
    let called = called_where_crosspond_runs_as(LINKS_THEM);
    assert_eq!(called.as_deref(), Some("Updates from harbor"));
    assert_eq!(called_where_crosspond_runs_as(CROSSPOND), None);
}

#[test]
fn a_followed_network_is_turned_off_and_then_on_again_in_the_order_its_programs_take() {
    let chain = founded();
    let switch = path(THERE_NETWORK);
    assert_eq!(
        called(&chain, switch).as_deref(),
        Some("Updates from there")
    );
    let dropped = drops(THERE_NETWORK, STABLE);
    let Vote::Propose { motion, .. } = asked_by(&chain, TURN_OFF) else {
        panic!("whoever has no vote asks for one");
    };
    assert_eq!(motion, by(ROLE, &dropped).motion());
    vote(&chain, PROGRAM, &dropped);
    let Vote::Propose { motion, note, .. } = asked_by(&chain, TURN_ON) else {
        panic!("whoever has no vote asks for one");
    };
    let reach = crosspond::Op::Reach {
        network: THERE_NETWORK,
        origin: NODE.to_owned(),
    };
    let lets_it = programs::Op::LetUpdate {
        account: OWN,
        may: true,
    };
    let parts = vec![
        by(abi::role::CROSSPOND, &reach),
        by(abi::role::CROSSPOND, &takes_releases_from(THERE_NETWORK)),
        by(ROLE, &wants(THERE_NETWORK, STABLE)),
        by(abi::role::PROGRAMS, &lets_it),
    ];
    assert_eq!(motion, Motion::Together(parts));
    assert!(note.contains("From then on there decides"), "{note}");
}

/// A request is rung on phones and stands among what waits, also where it is taken back a block later.
#[test]
fn whoever_turns_updates_on_is_asked_for_the_right_to_install_only_where_that_vote_left_it_out() {
    let lets_it = programs::Op::LetUpdate {
        account: OWN,
        may: true,
    };
    let asked_after = |turned_on: &dyn Fn(&MockChain)| {
        let chain = founded();
        vote(&chain, PROGRAM, &drops(THERE_NETWORK, STABLE));
        all_is_heard(&chain);
        takes_what_was_asked(&chain);
        vote(&chain, PROGRAM, &wants(THERE_NETWORK, STABLE));
        turned_on(&chain);
        all_is_heard(&chain);
        takes_what_was_asked(&chain)
    };
    let in_one_vote = asked_after(&|chain| drop(vote(chain, "programs", &lets_it)));
    assert_eq!(in_one_vote, []);
    let off_again = asked_after(&|chain| drop(vote(chain, PROGRAM, &drops(THERE_NETWORK, STABLE))));
    assert_eq!(off_again, []);
    let alone = asked_after(&|_| {});
    let [validators_role::Op::Propose { motion, .. }] = alone.as_slice() else {
        panic!("one ask: {alone:?}");
    };
    assert_eq!(*motion, by(abi::role::PROGRAMS, &lets_it).motion());
}

/// A request to everybody who votes leaves out the vote of who asks it, so somebody whose votes are all it
/// takes would be asked by themselves.
#[test]
fn whoever_decides_alone_votes_and_asks_nobody() {
    let chain = founded();
    let voter = Voter {
        key: vec![1; 32],
        computer: None,
        votes: Some(RING),
    };
    VOTERS.with_borrow_mut(|voters| voters.push(voter));
    let votes = Vote::Vote(by(ROLE, &drops(THERE_NETWORK, STABLE)).motion());
    assert_eq!(asked_by(&chain, TURN_OFF), votes);
}

/// It is followed still, and goes on as it was where crosspond lets its releases in again.
#[test]
fn a_followed_network_whose_releases_crosspond_shuts_out_is_off_and_can_be_turned_on() {
    let chain = founded();
    vote(&chain, CROSSPOND, &takes_releases_no_more(THERE_NETWORK));
    all_is_heard(&chain);
    assert_eq!(followed_of(&chain, THERE_NETWORK), None);
    asked_by(&chain, TURN_ON);
    vote(&chain, CROSSPOND, &takes_releases_from(THERE_NETWORK));
    assert!(followed_of(&chain, THERE_NETWORK).unwrap().auto);
    asked_by(&chain, TURN_OFF);
}

/// A press sends ops of the crosspond that is here, and another program may read them as something else.
#[test]
fn nothing_is_offered_where_another_program_links_networks() {
    let chain = founded();
    let another = "ducktape-industries/another";
    let env = Env {
        roles: MockHost::roles_and(chain_roles(), abi::role::CROSSPOND, another),
        ..MockHost::env(PROGRAM)
    };
    let ctx = chain.host(PROGRAM).query(env);
    let switch = path(THERE_NETWORK);
    assert_eq!(crate::offered::label(&ctx, &switch).unwrap(), None);
    assert_eq!(crate::offered::actions(&ctx, &switch, RING).unwrap(), []);
}

#[test]
fn a_link_that_only_says_a_network_is_there_offers_nothing_and_has_no_name() {
    let chain = founded();
    let mut of_another_kind = path(THERE_NETWORK);
    of_another_kind[0] = "to".to_owned();
    let mut short = path(THERE_NETWORK);
    short.pop();
    for nothing in [path(FAR_NETWORK), of_another_kind, short, Vec::new()] {
        assert_eq!(called(&chain, nothing.clone()), None, "{nothing:?}");
        assert_eq!(offers(&chain, nothing.clone()), [], "{nothing:?}");
    }
    vote(&chain, CROSSPOND, &crosspond::Op::Close { link: OPENED });
    assert_eq!(called(&chain, path(THERE_NETWORK)), None);
    assert_eq!(offers(&chain, path(THERE_NETWORK)), []);
}
