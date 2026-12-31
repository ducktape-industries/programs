use super::*;
use crate::Runs;
use crate::protocol::{Failed, Source, Turns};
use abi::carrier::{Act, WentBack, valset};

const TOLD: u64 = abi::version::Version::Running as u64;

fn network(size: u8) -> MockHost {
    let seated: Vec<u8> = (1..=size).collect();
    let store = found(&seated, 16).unwrap();
    holds(&store, &[1, 2, 4]);
    let mut start = import();
    start.founding.version = TOLD;
    all(&store, 3, Motion::ImportProtocol(Box::new(start)));
    store
}

fn all(store: &MockHost, height: u64, motion: Motion) {
    let seated = validators(store);
    for key in &seated[..rules::quorum(seated.len())] {
        votes_at(store, key[0], height, motion.clone()).unwrap();
    }
}

fn runs(core: Option<u8>, protocol: u64) -> Runs {
    Runs {
        commit: None,
        core: core.map(|core| binary(core).blob),
        protocol,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
    }
}

fn tells(store: &MockHost, member: u8, height: u64, runs: &Runs) {
    let mut at = env(Origin::Signed(key(member)));
    at.height = height;
    let act = Act::Valset(valset::Act::Runs(Open::of(runs)));
    store
        .attempt(|| Valset::carrier(&store.exec(at), act))
        .unwrap();
}

fn leaves(store: &MockHost, member: u8, decision: u64) {
    let told = Runs {
        leaves: Later(Some(decision)),
        ..runs(None, TOLD)
    };
    tells(store, member, 7, &told);
}

fn goes_back(store: &MockHost, member: u8, decision: u64) {
    let went_back = WentBack {
        core: binary(1).blob,
        decision: Some(decision),
        why: "it did not start".into(),
    };
    let told = Runs {
        went_back: Later(Some(went_back)),
        starts_again: Later(false),
        ..runs(None, TOLD)
    };
    tells(store, member, 7, &told);
}

fn turns(store: &MockHost) -> Option<Turns> {
    match ask(store, Query::Turns) {
        Reply::Turns(turns) => turns.map(|turns| turns.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn away(store: &MockHost) -> Vec<(u8, u64)> {
    let away = turns(store).unwrap().away;
    away.iter()
        .map(|away| (away.key[0], away.decision))
        .collect()
}

fn source(executes: u64) -> Source {
    Source {
        repository: "duck://a-network/forge/core".into(),
        commit: abi::BlobId::Sha1([3; 20]),
        inputs: Vec::new(),
        executes,
    }
}

fn update_from(store: &MockHost, source: &Source) -> Motion {
    let Motion::CoreUpdate(update) = update(store, 1) else {
        panic!()
    };
    let update = CoreUpdate {
        source: Later(Some(Open::of(source))),
        ..update.read().unwrap()
    };
    Motion::CoreUpdate(Open::of(&update))
}

#[test]
fn one_validator_alone_is_away_until_one_has_signed_as_the_new_core() {
    let store = network(4);
    assert_eq!(turns(&store), None);
    all(&store, 6, update_from(&store, &source(TOLD)));
    let started = turns(&store).unwrap();
    assert_eq!((started.decision, started.version), (1, TOLD));
    assert_eq!(started.source.unwrap().read(), Some(source(TOLD)));
    leaves(&store, 2, 1);
    leaves(&store, 3, 1);
    leaves(&store, 2, 1);
    assert_eq!(away(&store), [(2, 1)]);
    tells(&store, 3, 7, &runs(None, TOLD));
    assert!(!turns(&store).unwrap().signed);
    tells(&store, 2, 8, &runs(Some(1), TOLD));
    assert_eq!(
        (away(&store), turns(&store).unwrap().signed),
        (vec![], true)
    );
    leaves(&store, 3, 1);
    leaves(&store, 4, 1);
    assert_eq!(away(&store), [(3, 1), (4, 1)]);
}

#[test]
fn a_core_the_first_goes_back_from_waits_for_another_vote() {
    let store = network(4);
    all(&store, 6, update(&store, 1));
    leaves(&store, 2, 1);
    goes_back(&store, 2, 1);
    let failed = Failed {
        key: key(2),
        why: "it did not start".into(),
    };
    assert_eq!(turns(&store).unwrap().failed, Some(failed));
    leaves(&store, 3, 1);
    assert_eq!(away(&store), []);
    all(&store, 8, update(&store, 1));
    assert_eq!(turns(&store).unwrap().failed, None);
    goes_back(&store, 2, 1);
    assert_eq!(turns(&store).unwrap().failed, None, "an older decision's");
    leaves(&store, 3, 2);
    assert_eq!(away(&store), [(3, 2)]);
}

#[test]
fn one_that_goes_back_after_another_signed_stops_nobody() {
    let store = network(4);
    all(&store, 6, update(&store, 1));
    leaves(&store, 1, 1);
    tells(&store, 1, 7, &runs(Some(1), TOLD));
    leaves(&store, 2, 1);
    goes_back(&store, 2, 1);
    assert_eq!(turns(&store).unwrap().failed, None);
    leaves(&store, 3, 1);
    assert_eq!(away(&store), [(3, 1)]);
}

#[test]
fn a_silent_first_is_passed_by_voting_the_core_again_or_by_voting_it_out() {
    let again = network(7);
    all(&again, 6, update(&again, 1));
    leaves(&again, 2, 1);
    all(&again, 7, update(&again, 1));
    leaves(&again, 3, 2);
    assert_eq!(away(&again), [(2, 1), (3, 2)]);

    for motion in [
        Motion::Remove { key: key(2) },
        Motion::Demote { key: key(2) },
    ] {
        let out = network(4);
        all(&out, 6, update(&out, 1));
        leaves(&out, 2, 1);
        for voter in [1, 3, 4] {
            votes_at(&out, voter, 7, motion.clone()).unwrap();
        }
        leaves(&out, 3, 1);
        assert_eq!(away(&out), [(3, 1)]);
    }
}

#[test]
fn a_member_with_no_seat_takes_no_turn_and_signs_for_no_core() {
    let store = network(4);
    all(&store, 5, Motion::Demote { key: key(4) });
    all(&store, 6, update(&store, 1));
    leaves(&store, 4, 1);
    assert_eq!(away(&store), []);
    tells(&store, 4, 7, &runs(Some(1), TOLD));
    assert!(!turns(&store).unwrap().signed);
}

#[test]
fn a_core_some_validator_runs_already_needs_no_first() {
    let store = network(4);
    tells(&store, 4, 5, &runs(Some(1), TOLD));
    all(&store, 6, update(&store, 1));
    assert!(turns(&store).unwrap().signed);
}

#[test]
fn where_no_node_says_what_it_runs_every_node_moves_at_once() {
    let store = updated_by_three();
    assert_eq!(turns(&store), None);
}

#[test]
fn a_version_begins_only_where_a_quorum_executes_it_and_takes_the_turns_with_it() {
    let store = network(4);
    all(&store, 6, update(&store, 1));
    let previous = Activation {
        version: TOLD,
        from: 5,
    };
    let next = Activation {
        version: TOLD + 1,
        from: 13,
    };
    let begin = Motion::Upgrade(Upgrade { previous, next });
    let vouched = Motion::UpgradeVouched(Upgrade { previous, next });
    for member in [1, 2] {
        tells(&store, member, 8, &runs(Some(1), TOLD + 1));
        let early = votes_at(&store, 1, 9, begin.clone()).unwrap_err();
        let behind = match member {
            1 => "02020202, 03030303, 04040404 move to it first",
            _ => "03030303, 04040404 move to it first",
        };
        assert!(early.message.contains(behind), "{}", early.message);
        assert!(votes_at(&store, 1, 9, vouched.clone()).is_err());
    }
    tells(&store, 3, 9, &runs(Some(1), TOLD + 1));
    all(&store, 10, begin);
    let turns = turns(&store).unwrap();
    assert_eq!((turns.decision, turns.version), (1, TOLD + 1));
    assert_eq!(adopted(&store, TOLD + 1), Some(binary(1).blob));

    let seat = |height, motion| votes_at(&store, 1, height, motion);
    let ready = Motion::Demote { key: key(3) };
    let behind = Motion::Demote { key: key(4) };
    assert!(
        seat(11, ready.clone()).is_err(),
        "two of three are no quorum"
    );
    seat(11, behind).unwrap();
    assert!(seat(11, Motion::Core(core(TOLD + 1))).is_err());
    seat(13, ready).unwrap();
    seat(13, Motion::Core(core(TOLD + 1))).unwrap();
}

#[test]
fn where_no_node_says_what_it_executes_a_version_begins_by_votes_that_vouch_for_it() {
    let store = found(&[1, 2, 3, 4], 16).unwrap();
    all(&store, 3, Motion::ImportProtocol(Box::new(import())));
    let previous = Activation {
        version: 2,
        from: 5,
    };
    let next = Activation {
        version: TOLD,
        from: 13,
    };
    let upgrade = Upgrade { previous, next };
    let unjudged = votes_at(&store, 1, 6, Motion::Upgrade(upgrade)).unwrap_err();
    assert!(
        unjudged.message.contains("upgrade_vouched"),
        "{}",
        unjudged.message
    );
    all(&store, 6, Motion::UpgradeVouched(upgrade));
    let in_force = Query::ProtocolAt { height: next.from };
    assert_eq!(ask(&store, in_force), Reply::ProtocolAt(Some(next)));
}

#[test]
fn a_vote_that_vouches_counts_for_one_validator_alone() {
    let store = found(&[1, 2, 3, 4], 16).unwrap();
    all(&store, 3, Motion::ImportProtocol(Box::new(import())));
    let holds = |held: &[(u8, AccountNumber)]| {
        let agents = held
            .iter()
            .map(|(_, account)| agent(*account, Standing::Active));
        store.identity(roster(held, agents.collect()));
    };
    let vouches = |signer: u8| {
        let mut at = Env {
            sender: Some(Principal::Account(ADA)),
            ..env(Origin::Signed(key(signer)))
        };
        at.height = 6;
        let previous = Activation {
            version: 2,
            from: 5,
        };
        let next = Activation {
            version: TOLD,
            from: 13,
        };
        let motion = Motion::UpgradeVouched(Upgrade { previous, next });
        store.attempt(|| Valset::execute(&store.exec(at), Op::Vote(motion)))?;
        Ok::<Voted, Error>(abi::decode(&store.take_output()).unwrap())
    };
    holds(&[(1, 11), (2, 12), (3, 13), (4, 15)]);
    let all_at_once = vouches(20).unwrap_err();
    assert!(
        all_at_once.message.contains("4 validators"),
        "{}",
        all_at_once.message
    );
    assert_eq!(vouches(1).unwrap(), counted(1));
    assert_eq!(vouches(2).unwrap(), counted(2));
    holds(&[(3, 13)]);
    assert_eq!(vouches(20).unwrap(), Voted::Enacted);
}

#[test]
fn a_core_that_executes_less_than_the_network_follows_is_refused() {
    let store = network(4);
    assert!(votes_at(&store, 1, 6, update_from(&store, &source(TOLD - 1))).is_err());
    votes_at(&store, 1, 6, update_from(&store, &source(TOLD))).unwrap();
}
