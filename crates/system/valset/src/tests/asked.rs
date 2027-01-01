//! The votes people are asked for: valset beside approvals, awaits and the scheduler, on a network
//! where Ada manages one validator, Bob two and nobody the fourth.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, MockChain, ProgramId};
use abi::carrier::{Act, valset};
use approvals::{Answered, Approval, State, Target};
use identity_role::mock::Profiles as _;
use store::Map;

use super::notices::managed;
use super::*;
use crate::asked::UNDER;
use crate::protocol::{Activation, Binary, Platform, Upgrade, after_opening};
use crate::rules::named;
use crate::{Asked, Begin, CoreUpdate, Later, Limits, Runs};

const RULES: u64 = abi::version::Version::Running as u64;
const PUBLISHER: &str = "a-network/release";
pub(super) const NOTE: &str = "Pictures open at once.";
pub(super) const ADAS: u8 = 20;
pub(super) const BOBS: u8 = 21;
const NOBODYS: u8 = 4;
pub(super) const EPOCHS: u64 = 12;
/// The blocks what a vote books runs in: the telling, then what that takes back.
const SETTLED: u64 = 3;

pub(super) fn network() -> MockChain {
    network_of(roles())
}

pub(super) fn roles() -> abi::Roles {
    MockHost::roles_with(abi::role::APPROVALS, approvals::PROGRAM)
}

pub(super) fn network_of(roles: abi::Roles) -> MockChain {
    network_with(roles, settings::named(Some(Limits::default())))
}

pub(super) fn network_with(roles: abi::Roles, settings: BTreeMap<String, Vec<u8>>) -> MockChain {
    let mut chain = MockChain::founded(roles);
    chain.seat_awaiting::<Valset>(crate::PROGRAM);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    for (program, account) in [
        (crate::PROGRAM, 900),
        (approvals::PROGRAM, 901),
        (PUBLISHER, 902),
    ] {
        chain.register(program, account);
    }
    for (user, holds) in [(ADA, ADAS), (BOB, BOBS)] {
        chain.profile(profile(user, Kind::User));
        chain.hold(key(holds), user);
    }
    for (agent, manager, validator) in [(11, ADA, 1), (12, BOB, 2), (13, BOB, 3)] {
        chain.profile(managed(agent, manager));
        chain.hold(key(validator), agent);
    }
    let params = (
        settings::genesis(&[1, 2, 3, NOBODYS]),
        settings::founding(RULES),
        settings,
    );
    chain.init(crate::PROGRAM, &params).unwrap();
    passes(&chain, 6);
    chain
}

pub(super) fn passes(chain: &MockChain, blocks: u64) {
    let now = chain.env(crate::PROGRAM);
    chain.at(now.height + blocks, now.time + blocks);
}

pub(super) fn sends(chain: &MockChain, signer: u8, op: &Op) -> Result<(), Error> {
    chain.submit(Origin::Signed(key(signer)), crate::PROGRAM, op)?;
    passes(chain, SETTLED);
    Ok(())
}

pub(super) fn asks_for(motion: &Motion) -> Op {
    Op::Propose {
        motion: motion.clone(),
        note: NOTE.into(),
        from: None,
    }
}

pub(super) fn asks(chain: &MockChain, motion: &Motion) {
    sends(chain, ADAS, &asks_for(motion)).unwrap();
}

pub(super) fn requests(chain: &MockChain, signer: AccountNumber) -> Vec<Approval> {
    let page = PageRequest::default();
    let waiting = approvals::Query::Waiting { signer, page };
    match chain.query(approvals::PROGRAM, &waiting).unwrap() {
        approvals::Reply::Approvals(page) => page.items,
        other => panic!("{other:?}"),
    }
}

pub(super) fn request(chain: &MockChain, signer: AccountNumber) -> Approval {
    let [request] = requests(chain, signer).try_into().unwrap();
    request
}

fn answers(chain: &MockChain, signer: u8, request: &Approval, answered: &Answered) {
    let Target::Choice {
        program,
        approve,
        decline,
        ..
    } = &request.target
    else {
        panic!("{request:?}");
    };
    let op = match answered {
        Answered::Approved => approve,
        _ => decline,
    };
    let signed = Origin::Signed(key(signer));
    chain.submit_raw(signed, program.clone(), op).unwrap();
    passes(chain, SETTLED);
}

pub(super) fn approves(chain: &MockChain, signer: u8, request: &Approval) {
    answers(chain, signer, request, &Answered::Approved);
}

pub(super) fn became(chain: &MockChain, request: &Approval) -> (State, Vec<Answered>) {
    let read = approvals::Query::Approval { n: request.n };
    match chain.query(approvals::PROGRAM, &read).unwrap() {
        approvals::Reply::Approval(Some(now)) => {
            let answers = now.answers.into_iter().map(|answer| answer.answered);
            (now.state, answers.collect())
        }
        other => panic!("{other:?}"),
    }
}

pub(super) fn asked(chain: &MockChain) -> Vec<Asked> {
    let page = PageRequest::every();
    match chain.query(crate::PROGRAM, &Query::Asked { page }).unwrap() {
        Reply::Asked(page) => page.items.iter().map(|row| row.read().unwrap()).collect(),
        other => panic!("{other:?}"),
    }
}

pub(super) fn outcome(chain: &MockChain, motion: &Motion) -> Option<Outcome> {
    let motion = motion.clone();
    match chain.query(crate::PROGRAM, &Query::Decision { motion }) {
        Ok(Reply::Decision(decision)) => decision.map(|decision| decision.outcome),
        other => panic!("{other:?}"),
    }
}

pub(super) fn opens() -> Motion {
    Motion::Door { open: true }
}

pub(super) fn core(chain: &MockChain, node: u8) -> Motion {
    let Ok(Reply::Decisions(previous)) = chain.query(crate::PROGRAM, &Query::Decisions) else {
        panic!()
    };
    let binary = |of: u8| Binary {
        blob: chain.put_blob("core", vec![of; 3]).unwrap(),
        len: 3,
    };
    let linux = Platform {
        name: "linux-x86_64".into(),
        node: binary(node),
        halo: binary(100),
    };
    Motion::CoreUpdate(Open::of(&CoreUpdate {
        previous,
        platforms: vec![linux],
        source: Later(None),
    }))
}

pub(super) fn files(motion: &Motion) -> Vec<BlobId> {
    let Motion::CoreUpdate(update) = motion else {
        panic!("{motion:?}");
    };
    let update = update.read().unwrap();
    let mut files: Vec<BlobId> = crate::schedule::files(&update.platforms).collect();
    files.sort();
    files
}

/// Ends the upload that brought a core's files, so that they last as long as valset holds them.
pub(super) fn its_upload_ends(chain: &MockChain, motion: &Motion) {
    let host = chain.host(crate::PROGRAM);
    for file in files(motion) {
        host.borrow_mut().holders.insert(file, BTreeSet::new());
    }
}

pub(super) fn valset_holds(chain: &MockChain) -> Vec<BlobId> {
    let host = chain.host(crate::PROGRAM);
    let mut held: Vec<BlobId> = host.borrow().lines.values().copied().collect();
    held.sort();
    held
}

fn in_force(chain: &MockChain) -> Activation {
    let height = chain.env(crate::PROGRAM).height;
    match chain.query(crate::PROGRAM, &Query::ProtocolAt { height }) {
        Ok(Reply::ProtocolAt(Some(activation))) => activation,
        other => panic!("{other:?}"),
    }
}

fn node_executes(chain: &MockChain, validator: u8, protocol: u64) {
    let runs = Runs {
        commit: None,
        core: None,
        protocol,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
    };
    its_node_tells(chain, validator, &runs);
}

fn every_node_executes(chain: &MockChain, protocol: u64) {
    for validator in [1, 2, 3, NOBODYS] {
        node_executes(chain, validator, protocol);
    }
}

fn its_node_tells(chain: &MockChain, member: u8, runs: &Runs) {
    let act = Act::Valset(valset::Act::Runs(Open::of(runs)));
    chain.carry(&key(member), crate::PROGRAM, act).unwrap();
}

/// The node of a member says that it follows the network.
fn follows(chain: &MockChain, member: u8) {
    let block = chain.env(crate::PROGRAM).height;
    its_node_tells(chain, member, &seating::says(Some(block)));
    passes(chain, SETTLED);
}

/// Joins a computer whose person is account 15, on a network that asks about something else.
fn joins(chain: &MockChain) {
    let invited = signed(
        1,
        Grant {
            network: chain.env(crate::PROGRAM).chain_id,
            nonce: [7; 16],
            expires: u64::MAX,
        },
    );
    chain.host(crate::PROGRAM).borrow_mut().verifier =
        Some(Box::new(|_, key, _, message, signature| {
            signature == [key, message].concat()
        }));
    chain.profile(profile(15, Kind::User));
    chain.profile(managed(14 + 2, 15));
    chain.hold(key(5), 16);
    sends(chain, 5, &enroll(5, Some(invited))).unwrap();
}

pub(super) fn next_rules(chain: &MockChain) -> Motion {
    every_node_executes(chain, RULES + 1);
    Motion::Begin(Begin {
        previous: in_force(chain),
        version: RULES + 1,
    })
}

pub(super) fn both_approve(chain: &MockChain) {
    for (signer, user) in [(ADAS, ADA), (BOBS, BOB)] {
        let request = request(chain, user);
        approves(chain, signer, &request);
    }
}

#[test]
fn each_person_gets_one_request_and_their_approval_is_their_own_vote() {
    let chain = network();
    asks(&chain, &opens());
    let (adas, bobs) = (request(&chain, ADA), request(&chain, BOB));
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB]);
    assert_eq!(
        bobs.why,
        "account 10 asks you to approve letting any computer join\n\
         Pictures open at once.\n\
         It happens once 3 of 4 have approved.\n\
         If you decline, nothing changes."
    );
    approves(&chain, BOBS, &bobs);
    let approved = (State::Closed, vec![Answered::Approved]);
    assert_eq!(became(&chain, &bobs), approved);
    assert_eq!(asked(&chain)[0].waits_on, [ADA]);
    assert_eq!(outcome(&chain, &opens()), None, "two votes of three");
    approves(&chain, ADAS, &adas);
    assert_eq!(became(&chain, &adas), approved);
    assert_eq!(outcome(&chain, &opens()), Some(Outcome::Applied));
    assert_eq!(asked(&chain), []);
}

fn came_from(chain: &MockChain, request: &Approval) -> Option<String> {
    let origins = approvals::Query::LinkOrigins(store::labels::LinkPreviews {
        paths: vec![vec![request.n.to_string()]],
        page: PageRequest::first(1),
    });
    match chain.query(approvals::PROGRAM, &origins).unwrap() {
        approvals::Reply::LinkOrigins(mut page) => page.items.remove(0).1,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_request_links_its_vote_on_this_network_by_its_name_and_genesis() {
    let chain = network();
    asks(&chain, &opens());
    let env = chain.env(crate::PROGRAM);
    let vote = named(&chain.host(crate::PROGRAM).query(env), &opens());
    let link = format!("duck://net-01010101/valset/vote/{}", abi::hex(&vote));
    assert_eq!(came_from(&chain, &request(&chain, ADA)), Some(link));
}

#[test]
fn nobody_is_asked_for_a_computer_halo_manages_and_the_others_still_are() {
    let chain = network();
    let halo = 903;
    chain.register("halo", halo);
    chain.profile(managed(17, halo));
    chain.hold(key(NOBODYS), 17);
    asks(&chain, &opens());
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB]);
    let waits = [ADA, BOB, halo].map(|who| requests(&chain, who).len());
    assert_eq!(waits, [1, 1, 0]);
}

#[test]
fn a_request_names_what_the_vote_is_for_in_one_sentence() {
    let chain = network();
    let read_by = |policy| Motion::Queries { policy };
    for (motion, called) in [
        (
            read_by(QueryPolicy::Open),
            "letting anyone read this workspace",
        ),
        (
            read_by(QueryPolicy::Signed),
            "letting anyone with a key read this workspace",
        ),
        (
            Motion::Demote { key: key(NOBODYS) },
            "taking node-4 off the list of servers",
        ),
    ] {
        asks(&chain, &motion);
        let why = request(&chain, ADA).why;
        let headline = format!("account 10 asks you to approve {called}");
        assert!(why.starts_with(&headline), "{why}");
        both_approve(&chain);
    }
}

#[test]
fn a_vote_cast_elsewhere_settles_its_request_and_one_that_passes_takes_the_rest_back() {
    let chain = network();
    asks(&chain, &opens());
    let (adas, bobs) = (request(&chain, ADA), request(&chain, BOB));
    sends(&chain, BOBS, &Op::Vote(opens())).unwrap();
    let approved = (State::Closed, vec![Answered::Approved]);
    assert_eq!(became(&chain, &bobs), approved);
    sends(&chain, NOBODYS, &Op::Vote(opens())).unwrap();
    assert_eq!(outcome(&chain, &opens()), Some(Outcome::Applied));
    assert_eq!(became(&chain, &adas), (State::Withdrawn, vec![]));
    approves(&chain, ADAS, &adas);
    assert_eq!(motions(&chain), [], "a late approval opens nothing anew");
}

#[test]
fn a_computer_that_is_gone_is_no_longer_voted_out_nor_is_anyone_asked_to() {
    let out = |n: u8| Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&halo_role::Op::TakeOut { node: key(n) }),
    };
    const NO_MEMBER: u8 = 9;
    for gone in [3, NO_MEMBER] {
        let chain = network();
        asks(&chain, &out(gone));
        let adas = request(&chain, ADA);
        sends(&chain, NOBODYS, &Op::Vote(out(gone))).unwrap();
        sends(&chain, NOBODYS, &Op::Vote(out(1))).unwrap();
        assert_eq!(motions(&chain).len(), 2);
        let halo = Origin::Program(MockHost::role(abi::role::HALO));
        let taken_out = Op::TakenOut { key: key(gone) };
        chain.submit(halo, crate::PROGRAM, &taken_out).unwrap();
        passes(&chain, SETTLED);
        assert_eq!(motions(&chain).len(), 1, "the other computer's vote stands");
        assert_eq!(asked(&chain), []);
        assert_eq!(became(&chain, &adas), (State::Withdrawn, vec![]));
    }
}

pub(super) fn motions(chain: &MockChain) -> Vec<Open<crate::Waiting>> {
    let page = PageRequest::default();
    match chain.query(crate::PROGRAM, &Query::Waiting { page }) {
        Ok(Reply::Waiting { page, .. }) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_nodes_own_vote_takes_back_the_request_to_who_manages_it() {
    let chain = network();
    asks(&chain, &opens());
    let adas = request(&chain, ADA);
    sends(&chain, 1, &Op::Vote(opens())).unwrap();
    assert_eq!(became(&chain, &adas), (State::Withdrawn, vec![]));
    assert_eq!(asked(&chain)[0].waits_on, [BOB]);
}

#[test]
fn who_declines_or_takes_a_vote_back_is_asked_again_only_by_a_new_ask() {
    let chain = network();
    asks(&chain, &opens());
    let bobs = request(&chain, BOB);
    answers(&chain, BOBS, &bobs, &Answered::Declined);
    let declined = (State::Closed, vec![Answered::Declined]);
    assert_eq!(became(&chain, &bobs), declined);
    sends(&chain, BOBS, &Op::Decline(opens())).unwrap();
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    sends(&chain, ADAS, &Op::Unvote(opens())).unwrap();
    let after = asked(&chain).remove(0);
    assert_eq!((after.waits_on, after.declined), (vec![], vec![BOB, ADA]));
    assert_eq!(requests(&chain, ADA), []);
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    assert_eq!(asked(&chain)[0].declined, [BOB]);
    sends(&chain, ADAS, &Op::Unvote(opens())).unwrap();
    asks(&chain, &opens());
    both_approve(&chain);
    assert_eq!(outcome(&chain, &opens()), Some(Outcome::Applied));
}

#[test]
fn an_ask_sent_again_takes_the_place_of_the_one_before_it() {
    let chain = network();
    asks(&chain, &opens());
    let before = request(&chain, ADA);
    let again = Op::Ask {
        motion: opens(),
        note: "Anyone can then add a computer.".into(),
    };
    sends(&chain, BOBS, &again).unwrap();
    assert_eq!(became(&chain, &before), (State::Withdrawn, vec![]));
    let now = request(&chain, ADA).why;
    assert!(now.starts_with("account 14 asks you to approve"), "{now}");
    assert!(now.contains("Anyone can then add a computer."), "{now}");
}

#[test]
fn a_newer_core_is_asked_for_in_place_of_the_one_before_it() {
    let chain = network();
    let (first, second) = (core(&chain, 1), core(&chain, 2));
    asks(&chain, &first);
    let replaced = request(&chain, ADA);
    let release = || Origin::Program(ProgramId::from(PUBLISHER));
    chain
        .submit(release(), crate::PROGRAM, &asks_for(&second))
        .unwrap();
    passes(&chain, SETTLED);
    assert_eq!(became(&chain, &replaced), (State::Withdrawn, vec![]));
    let why = request(&chain, ADA).why;
    let headline = "release asks for your approval to update the software this workspace runs\n";
    assert!(why.starts_with(headline), "{why}");
    both_approve(&chain);
    assert_eq!(outcome(&chain, &first), None);
    assert_eq!(outcome(&chain, &second), Some(Outcome::Applied));
}

#[test]
fn the_files_of_a_core_are_held_for_as_long_as_people_are_asked_for_it() {
    let chain = network();
    let (first, second) = (core(&chain, 1), core(&chain, 2));
    for motion in [&first, &second] {
        its_upload_ends(&chain, motion);
    }
    for motion in [&first, &first, &second] {
        asks(&chain, motion);
        assert_eq!(valset_holds(&chain), files(motion));
    }
    both_approve(&chain);
    assert_eq!(outcome(&chain, &second), Some(Outcome::Applied));
    assert_eq!(valset_holds(&chain), files(&second), "as the voted core");
}

#[test]
fn a_core_voted_once_more_keeps_the_files_that_valset_alone_holds() {
    let chain = network();
    for _ in 0..2 {
        let motion = core(&chain, 1);
        its_upload_ends(&chain, &motion);
        for voter in [ADAS, BOBS] {
            sends(&chain, voter, &Op::Vote(motion.clone())).unwrap();
        }
        assert_eq!(outcome(&chain, &motion), Some(Outcome::Applied));
        assert_eq!(valset_holds(&chain), files(&motion));
    }
}

#[test]
fn a_core_asked_for_before_new_rules_are_decided_is_asked_again_once_they_begin() {
    let chain = network();
    let asked_first = core(&chain, 1);
    its_upload_ends(&chain, &asked_first);
    asks(&chain, &asked_first);
    let rules = next_rules(&chain);
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(rules.clone())).unwrap();
    }
    assert_eq!(outcome(&chain, &rules), Some(Outcome::Applied));
    assert_eq!(requests(&chain, ADA), [], "the new rules are not active");
    let waits = asked(&chain).remove(0);
    assert_eq!((waits.waits_on, waits.note), (vec![], NOTE.to_owned()));
    assert_eq!(valset_holds(&chain), files(&asked_first));
    passes(&chain, EPOCHS);
    assert_eq!(in_force(&chain).version, RULES + 1);
    both_approve(&chain);
    assert_eq!(outcome(&chain, &asked_first), None);
    let went_on = waits.motion.read().unwrap();
    assert_eq!(outcome(&chain, &went_on), Some(Outcome::Applied));
}

#[test]
fn who_declined_a_core_is_not_asked_for_it_again_as_newer_rules_begin() {
    let chain = network();
    asks(&chain, &core(&chain, 1));
    let bobs = request(&chain, BOB);
    answers(&chain, BOBS, &bobs, &Answered::Declined);
    let rules = next_rules(&chain);
    for voter in [ADAS, BOBS] {
        sends(&chain, voter, &Op::Vote(rules.clone())).unwrap();
    }
    passes(&chain, EPOCHS);
    assert_eq!(in_force(&chain).version, RULES + 1);
    assert_eq!(requests(&chain, ADA).len(), 1);
    assert_eq!(requests(&chain, BOB), []);
    assert_eq!(asked(&chain).remove(0).declined, [BOB]);
}

#[test]
fn what_an_earlier_build_was_asked_for_is_found_by_the_next_ask() {
    let chain = network();
    let (older, newer) = (core(&chain, 1), core(&chain, 2));
    asks(&chain, &older);
    let before = request(&chain, ADA);
    let newest = Map::<String, Vec<u8>>::new("asked-newest/");
    let its_own = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let ctx = its_own();
    for place in UNDER.all(&ctx).unwrap() {
        UNDER.remove(&ctx, &place);
    }
    newest.put(&ctx, &"core".to_owned(), &named(&ctx, &older));
    drop(ctx);
    moves::walked(its_own, crate::upgrade::MOVES);
    assert_eq!(newest.all(&its_own()).unwrap(), []);
    asks(&chain, &newer);
    assert_eq!(became(&chain, &before), (State::Withdrawn, vec![]));
    let [now] = asked(&chain).try_into().unwrap();
    assert_eq!(now.motion, Open::of(&newer));
}

#[test]
fn a_core_asked_for_while_a_decision_is_still_ahead_waits_for_it() {
    let chain = network();
    let rules = next_rules(&chain);
    sends(&chain, ADAS, &Op::Vote(rules.clone())).unwrap();
    let in_this_block = |signer: u8, op: &Op| {
        let signed = Origin::Signed(key(signer));
        chain.submit(signed, crate::PROGRAM, op)
    };
    in_this_block(BOBS, &Op::Vote(rules)).unwrap();
    let next = core(&chain, 1);
    let Motion::CoreUpdate(update) = &next else {
        panic!()
    };
    let mut unheld = update.read().unwrap();
    unheld.platforms[0].node.blob = abi::BlobId::Sha256([9; 32]);
    let unheld = Motion::CoreUpdate(Open::of(&unheld));
    assert!(in_this_block(ADAS, &asks_for(&unheld)).is_err());
    in_this_block(ADAS, &asks_for(&next)).unwrap();
    assert_eq!(in_force(&chain).version, RULES);
    assert_eq!(requests(&chain, ADA), []);
    passes(&chain, EPOCHS);
    both_approve(&chain);
    assert_eq!(outcome(&chain, &next), Some(Outcome::Applied));
}

#[test]
fn rules_that_name_no_block_begin_at_the_first_they_can_whenever_the_vote_passes() {
    let chain = network();
    let rules = next_rules(&chain);
    asks(&chain, &rules);
    let why = request(&chain, ADA).why;
    assert!(why.contains("This cannot be undone"), "{why}");
    passes(&chain, 4 * EPOCHS);
    let passed_at = chain.env(crate::PROGRAM).height + 1;
    both_approve(&chain);
    let began = passed_at..=passed_at + EPOCHS;
    passes(&chain, EPOCHS);
    let now = in_force(&chain);
    assert_eq!(now.version, RULES + 1);
    assert!(began.contains(&now.from), "{now:?}");
}

fn rules_asked(chain: &MockChain) -> Option<Motion> {
    match chain.query(crate::PROGRAM, &Query::RulesAsked) {
        Ok(Reply::RulesAsked(asked)) => asked?.read()?.motion.read(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_rules_people_are_asked_for_are_the_last_asked_that_can_still_begin() {
    let chain = network();
    let begin = next_rules(&chain);
    asks(&chain, &opens());
    assert_eq!(rules_asked(&chain), None);
    asks(&chain, &begin);
    assert_eq!(rules_asked(&chain), Some(begin));
    let now = chain.env(crate::PROGRAM).height;
    let upgrade = Motion::Upgrade(Upgrade {
        previous: in_force(&chain),
        next: Activation {
            version: RULES + 1,
            from: after_opening(now + EPOCHS, 4).unwrap(),
        },
    });
    asks(&chain, &upgrade);
    assert_eq!(rules_asked(&chain), Some(upgrade));
    passes(&chain, 2 * EPOCHS);
    assert_eq!(rules_asked(&chain), None, "its block came with no vote");
}

#[test]
fn people_are_asked_for_newer_rules_once_enough_of_their_nodes_execute_them() {
    let chain = network();
    let rules = Motion::Begin(Begin {
        previous: in_force(&chain),
        version: RULES + 1,
    });
    let now_execute = |validator: u8, protocol: u64| {
        node_executes(&chain, validator, protocol);
        passes(&chain, SETTLED);
    };
    asks(&chain, &rules);
    now_execute(1, RULES + 1);
    now_execute(2, RULES + 1);
    assert_eq!(requests(&chain, ADA), [], "two of four validators");
    assert!(asked(&chain)[0].waits_on.is_empty());
    let too_early = sends(&chain, ADAS, &Op::Vote(rules.clone())).unwrap_err();
    assert_eq!(too_early.code, code::WRONG_STATE);

    now_execute(3, RULES + 1);
    let first = request(&chain, ADA);
    now_execute(3, RULES);
    assert_eq!(became(&chain, &first), (State::Withdrawn, vec![]));
    assert!(asked(&chain)[0].waits_on.is_empty());

    now_execute(3, RULES + 1);
    both_approve(&chain);
    assert_eq!(outcome(&chain, &rules), Some(Outcome::Applied));
    passes(&chain, EPOCHS);
    assert_eq!(in_force(&chain).version, RULES + 1);
}

#[test]
fn a_seat_given_meanwhile_is_asked_too() {
    let chain = network();
    asks(&chain, &opens());
    joins(&chain);
    follows(&chain, 5);
    for voter in [1, 2, 3] {
        let seats = Op::Vote(Motion::Promote { key: key(5) });
        sends(&chain, voter, &seats).unwrap();
    }
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB]);
    follows(&chain, 5);
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB, 15]);
    request(&chain, 15);
}

#[test]
fn nobody_is_asked_for_a_seat_that_waits_for_the_computers_word_alone() {
    let chain = network();
    joins(&chain);
    let seats = Motion::Promote { key: key(5) };
    let never_on = sends(&chain, ADAS, &asks_for(&seats)).unwrap_err();
    assert!(never_on.message.contains("hasn't said yet"), "{never_on:?}");
    follows(&chain, 5);
    asks(&chain, &seats);
    let hers = request(&chain, ADA);
    assert!(hers.why.contains("once it is on and has caught up"));
    for voter in [2, 3, NOBODYS] {
        sends(&chain, voter, &Op::Vote(seats.clone())).unwrap();
    }
    assert!(asked(&chain)[0].waits_on.is_empty());
    assert!(requests(&chain, ADA).is_empty());
    let again = sends(&chain, ADAS, &asks_for(&seats)).unwrap_err();
    assert!(again.message.contains("enough have approved"), "{again:?}");
    follows(&chain, 5);
    assert_eq!(outcome(&chain, &seats), Some(Outcome::Applied));
    assert!(asked(&chain).is_empty());
}

#[test]
fn whoever_is_asked_reads_when_a_network_of_so_few_validators_stops() {
    let out = |n: u8| crate::Part::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&halo_role::Op::TakeOut { node: key(n) }),
        with: Vec::new(),
    };
    for (unseats, left) in [
        (Motion::Demote { key: key(NOBODYS) }, 3),
        (Motion::Together(vec![out(3), out(NOBODYS)]), 2),
    ] {
        let chain = network();
        asks(&chain, &unseats);
        let why = request(&chain, ADA).why;
        let stops = crate::notices::stops_with(crate::Few::of(left).unwrap());
        let said: Vec<&str> = why.lines().filter(|line| line.contains("stops")).collect();
        assert_eq!(said, [stops], "{why}");
    }
}

#[test]
fn where_nobody_hands_on_what_identity_says_who_takes_votes_on_asks_for_what_is_open() {
    let chain = network();
    asks(&chain, &opens());
    let carol = 15;
    let carols = 22;
    chain.profile(profile(carol, Kind::User));
    chain.hold(key(carols), carol);
    let taken_on = Op::TellAsked { after: None };
    let too_early = sends(&chain, carols, &taken_on).unwrap_err();
    assert_eq!(too_early.code, code::UNAUTHORIZED);
    chain.profile(managed(16, carol));
    chain.hold(key(NOBODYS), 16);
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB]);
    sends(&chain, carols, &taken_on).unwrap();
    assert_eq!(asked(&chain)[0].waits_on, [ADA, BOB, carol]);
    let hers = request(&chain, carol);
    sends(&chain, carols, &taken_on).unwrap();
    assert_eq!(request(&chain, carol), hers, "said twice, it asks once");
    approves(&chain, carols, &hers);
    let voters = motions(&chain).remove(0).read().unwrap().voters;
    assert_eq!(voters, [key(NOBODYS)]);
}

#[test]
fn an_ask_that_reaches_nobody_or_could_not_be_voted_for_is_refused() {
    let chain = network();
    let closed_already = Motion::Door { open: false };
    let refused = sends(&chain, ADAS, &asks_for(&closed_already)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let begun_already = Motion::Begin(Begin {
        previous: in_force(&chain),
        version: RULES,
    });
    let refused = sends(&chain, ADAS, &asks_for(&begun_already)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let unasked = sends(&chain, ADAS, &Op::Decline(opens())).unwrap_err();
    assert_eq!(unasked.code, code::WRONG_STATE);
    chain.profile(managed(12, ADA));
    chain.profile(managed(13, ADA));
    chain.profile(agent(11, Standing::Suspended));
    sends(&chain, ADAS, &Op::Vote(opens())).unwrap();
    let nobody = sends(&chain, ADAS, &asks_for(&opens())).unwrap_err();
    assert!(nobody.message.starts_with("nobody is left to ask"));
    assert_eq!(asked(&chain), []);
}
