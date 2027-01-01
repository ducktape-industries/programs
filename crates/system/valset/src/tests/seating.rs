//! How a computer takes a validator's seat: people's votes, then its own word that it follows the
//! network, on networks of every size that has to hear it.
use super::settings::{founding, genesis, named};
use super::*;
use crate::protocol::Activation;
use crate::{Begin, Candidates, Later, Limits, Runs, Seating, Setting};
use abi::carrier::{Act, valset};
use abi::version::Version;

const RULES: u64 = Version::Limits as u64;

pub(super) fn network(validators: &[u8]) -> MockHost {
    let store = reads_invites();
    let params = (
        genesis(validators),
        founding(RULES),
        named(Some(Limits::default())),
    );
    Valset::init(&store.exec(env(Origin::Root)), &abi::encode(&params)).unwrap();
    store
}

pub(super) fn says(caught_up: Option<u64>) -> Runs {
    Runs {
        commit: None,
        core: None,
        protocol: RULES,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(caught_up),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
    }
}

fn at(height: u64, n: u8) -> Env {
    Env {
        height,
        ..env(Origin::Signed(key(n)))
    }
}

fn tells(store: &MockHost, n: u8, height: u64, runs: &Runs) {
    let act = Act::Valset(valset::Act::Runs(Open::of(runs)));
    store
        .attempt(|| Valset::carrier(&store.exec(at(height, n)), act))
        .unwrap();
}

/// The node says at a block that it followed the network at another.
pub(super) fn follows(store: &MockHost, n: u8, height: u64, caught_up: u64) {
    tells(store, n, height, &says(Some(caught_up)));
}

/// A computer that joined and caught up once, before anybody votes for it.
pub(super) fn joins(store: &MockHost, n: u8) {
    run(store, n, enroll(n, Some(invite(1, n)))).unwrap();
    follows(store, n, 2, 1);
}

fn sends(store: &MockHost, n: u8, height: u64, op: Op) -> Result<Voted, Error> {
    store.attempt(|| Valset::execute(&store.exec(at(height, n)), op))?;
    Ok(abi::decode(&store.take_output()).unwrap())
}

fn seats(n: u8) -> Motion {
    Motion::Promote { key: key(n) }
}

fn votes(store: &MockHost, voter: u8, height: u64, motion: Motion) -> Voted {
    sends(store, voter, height, Op::Vote(motion)).unwrap()
}

fn seating(store: &MockHost, n: u8) -> Option<Seating> {
    match ask(store, Query::Seating { key: key(n) }) {
        Reply::Seating(seating) => {
            let its = WhichComputers::These(vec![key(n)]);
            let computer = whole::computers(&whole::now(store), its).pop();
            let told = computer.and_then(|computer| computer.seating);
            assert_eq!(told, seating);
            seating.map(|seating| seating.read().unwrap())
        }
        other => panic!("{other:?}"),
    }
}

fn awaited(store: &MockHost, n: u8) -> Option<u64> {
    seating(store, n).unwrap().awaited
}

fn is_seated(store: &MockHost, n: u8) -> bool {
    validators(store).contains(&key(n))
}

fn is_open(store: &MockHost, motion: &Motion) -> bool {
    let page = PageRequest::default();
    let Reply::Waiting { page, .. } = ask(store, Query::Waiting { page }) else {
        panic!()
    };
    let mut open = page.items.iter().map(|row| row.read().unwrap().motion);
    open.any(|open| open == Open::of(motion))
}

fn why_refused(store: &MockHost, voter: u8, motion: Motion) -> String {
    let refused = store.refused(|| sends(store, voter, 10, Op::Vote(motion)));
    assert_eq!(refused.code, code::WRONG_STATE, "{refused:?}");
    refused.message
}

#[test]
fn a_computer_is_seated_by_the_word_it_says_after_its_votes() {
    let store = network(&[1]);
    joins(&store, 2);
    let counted = Voted::Counted {
        votes: 1,
        needed: 1,
    };
    assert_eq!(votes(&store, 1, 10, seats(2)), counted);
    let stands = Seating {
        refused: None,
        caught_up: Some(1),
        awaited: Some(10),
    };
    assert_eq!(seating(&store, 2), Some(stands));
    follows(&store, 2, 11, 9);
    assert!(!is_seated(&store, 2), "a word from before the call");
    follows(&store, 2, 12, 10);
    assert!(is_seated(&store, 2));
    assert_eq!(decision(&store, &seats(2)), Some(Outcome::Applied));
    assert!(!is_open(&store, &seats(2)));
    assert_eq!(seating(&store, 2), None);
}

fn signs_at(store: &MockHost, height: u64) -> Vec<Vec<u8>> {
    match Valset::query(&store.query(at(height, 1)), Query::EpochValidators).unwrap() {
        Reply::EpochValidators(validators) => {
            let ask = whole::on(store, height);
            assert_eq!(whole::keys(&ask, WhichComputers::Epoch), validators);
            let all = whole::computers(&ask, WhichComputers::All).into_iter();
            let signing = all.filter(|computer| computer.signs);
            let signing: Vec<Vec<u8>> = signing.map(|computer| computer.key).collect();
            assert_eq!(signing, validators);
            validators
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_votes_in_one_epoch_change_whose_signatures_its_blocks_carry_only_as_the_next_one_opens() {
    let store = network(&[1, 2]);
    joins(&store, 3);
    assert_eq!(signs_at(&store, 7), [key(1), key(2)]);
    for voter in [1, 2] {
        votes(&store, voter, 8, seats(3));
    }
    follows(&store, 3, 9, 8);
    assert_eq!(validators(&store), [key(1), key(2), key(3)]);
    assert_eq!(signs_at(&store, 9), [key(1), key(2)]);
    let unseats = Motion::Demote { key: key(1) };
    for voter in [1, 2, 3] {
        votes(&store, voter, 10, unseats.clone());
    }
    assert_eq!(validators(&store), [key(2), key(3)]);
    assert_eq!(signs_at(&store, 11), [key(1), key(2)]);
    assert_eq!(signs_at(&store, 12), [key(2), key(3)]);
    let removes = Motion::Remove { key: key(3) };
    for voter in [2, 3] {
        votes(&store, voter, 13, removes.clone());
    }
    assert_eq!(validators(&store), [key(2)]);
    assert_eq!(signs_at(&store, 15), [key(2), key(3)]);
    assert_eq!(signs_at(&store, 16), [key(2)]);
}

#[test]
fn a_network_goes_on_while_the_computer_it_voted_for_is_off() {
    let store = network(&[1]);
    joins(&store, 2);
    votes(&store, 1, 10, seats(2));
    assert_eq!(validators(&store), [key(1)]);
    let door = Motion::Door { open: true };
    assert_eq!(votes(&store, 1, 50, door), Voted::Enacted);
    assert!(is_open(&store, &seats(2)));
    follows(&store, 2, 90_000, 89_999);
    assert!(is_seated(&store, 2), "it comes on the day after");
}

#[test]
fn votes_taken_back_leave_the_seat_empty_whatever_the_computer_says() {
    let store = network(&[1]);
    joins(&store, 2);
    votes(&store, 1, 10, seats(2));
    sends(&store, 1, 11, Op::Unvote(seats(2))).unwrap();
    assert_eq!(awaited(&store, 2), None);
    follows(&store, 2, 12, 11);
    assert!(!is_seated(&store, 2));
}

#[test]
fn nobody_keeps_a_computers_word_from_counting_once_its_votes_are_in() {
    let store = network(&[1, 2]);
    joins(&store, 3);
    votes(&store, 1, 10, seats(3));
    votes(&store, 1, 15, seats(3));
    assert_eq!(awaited(&store, 3), Some(15));
    votes(&store, 2, 20, seats(3));
    for (voter, height) in [(1, 21), (2, 22), (1, 23)] {
        votes(&store, voter, height, seats(3));
        assert_eq!(awaited(&store, 3), Some(20));
    }
    follows(&store, 3, 24, 20);
    assert!(is_seated(&store, 3));
}

#[test]
fn votes_that_fell_short_call_the_computer_anew_as_they_suffice_again() {
    let store = network(&[1, 2]);
    joins(&store, 3);
    votes(&store, 1, 10, seats(3));
    votes(&store, 2, 20, seats(3));
    sends(&store, 2, 25, Op::Unvote(seats(3))).unwrap();
    follows(&store, 3, 26, 24);
    assert!(!is_seated(&store, 3));
    votes(&store, 2, 30, seats(3));
    assert_eq!(awaited(&store, 3), Some(30));
    assert!(!is_seated(&store, 3), "what it said was before these votes");
    follows(&store, 3, 32, 31);
    assert!(is_seated(&store, 3));
}

#[test]
fn a_computer_whose_votes_suffice_as_a_validator_leaves_is_called_then() {
    let store = network(&[1, 2, 3, 4, 5]);
    joins(&store, 6);
    for voter in [1, 2, 3] {
        votes(&store, voter, 10, seats(6));
    }
    let leaves = |n, height| {
        store
            .attempt(|| Valset::execute(&store.exec(at(height, n)), Op::Leave))
            .unwrap();
    };
    leaves(5, 20);
    assert_eq!(awaited(&store, 6), Some(20));
    assert!(!is_seated(&store, 6));
    leaves(4, 30);
    assert_eq!(awaited(&store, 6), Some(20), "its votes sufficed already");
    follows(&store, 6, 31, 20);
    assert!(is_seated(&store, 6));
}

#[test]
fn what_a_vote_was_allowed_under_is_judged_again_as_the_computer_says_its_word() {
    let store = network(&[1]);
    joins(&store, 2);
    votes(&store, 1, 10, seats(2));
    let unlimited = Motion::Setting(Setting::Limits(None));
    assert_eq!(votes(&store, 1, 11, unlimited), Voted::Enacted);
    follows(&store, 2, 12, 11);
    assert!(!is_seated(&store, 2));
    assert!(!is_open(&store, &seats(2)));
    let stands = seating(&store, 2).unwrap();
    assert_eq!((stands.caught_up, stands.awaited), (Some(11), None));
    assert!(
        stands
            .refused
            .unwrap()
            .contains("no memory limit, so two servers")
    );
}

fn newer() -> Runs {
    Runs {
        protocol: RULES + 1,
        ..says(Some(9))
    }
}

fn begins() -> Motion {
    Motion::Begin(Begin {
        previous: Activation {
            version: RULES,
            from: 0,
        },
        version: RULES + 1,
    })
}

#[test]
fn newer_rules_the_computer_does_not_execute_end_the_vote_for_it() {
    let store = network(&[1]);
    joins(&store, 2);
    votes(&store, 1, 10, seats(2));
    tells(&store, 1, 10, &newer());
    assert_eq!(votes(&store, 1, 11, begins()), Voted::Enacted);
    follows(&store, 2, 12, 11);
    assert!(!is_seated(&store, 2));
    assert!(!is_open(&store, &seats(2)));
}

#[test]
fn a_member_that_is_gone_is_waited_for_no_more() {
    let store = network(&[1]);
    joins(&store, 2);
    votes(&store, 1, 10, seats(2));
    let gone = Motion::Remove { key: key(2) };
    assert_eq!(votes(&store, 1, 11, gone), Voted::Enacted);
    assert_eq!(seating(&store, 2), None);
    run(&store, 2, enroll(2, Some(invite(1, 9)))).unwrap();
    let stands = seating(&store, 2).unwrap();
    assert_eq!((stands.caught_up, stands.awaited), (None, None));
}

#[test]
fn a_computer_that_never_said_it_follows_the_network_is_not_voted_for() {
    let store = network(&[1]);
    run(&store, 2, enroll(2, Some(invite(1, 1)))).unwrap();
    let why = why_refused(&store, 1, seats(2));
    assert!(why.contains("hasn't said yet"), "{why}");
    assert_eq!(seating(&store, 2).unwrap().refused, Some(why));
    tells(&store, 2, 4, &says(None));
    why_refused(&store, 1, seats(2));
}

#[test]
fn a_network_whose_computers_cannot_say_so_seats_no_other() {
    let store = founded();
    run(&store, 3, enroll(3, Some(invite(1, 1)))).unwrap();
    follows(&store, 3, 4, 3);
    let why = why_refused(&store, 1, seats(3));
    assert!(why.contains("newest rules"), "{why}");
}

fn founded_without_limits(validators: &[u8]) -> Result<MockHost, Error> {
    let store = reads_invites();
    let params = (genesis(validators), founding(RULES), named(None));
    Valset::init(&store.exec(env(Origin::Root)), &abi::encode(&params))?;
    Ok(store)
}

#[test]
fn two_computers_validate_only_under_a_memory_limit() {
    let store = founded_without_limits(&[1]).unwrap();
    joins(&store, 2);
    let why = why_refused(&store, 1, seats(2));
    assert!(why.contains("no memory limit"), "{why}");
    let limited = Motion::Setting(Setting::Limits(Some(Limits::default())));
    votes(&store, 1, 11, limited);
    votes(&store, 1, 12, seats(2));
    follows(&store, 2, 13, 12);
    assert!(is_seated(&store, 2));
    let unlimited = Motion::Setting(Setting::Limits(None));
    let why = why_refused(&store, 1, unlimited);
    assert!(why.contains("2 servers"), "{why}");
}

#[test]
fn a_founding_of_two_validators_names_its_limits_or_leaves_them_unsaid() {
    let refused = founded_without_limits(&[1, 2]).err();
    let refused = refused.map(|refused| refused.code);
    assert_eq!(refused, Some(code::WRONG_STATE.into()));
    let store = reads_invites();
    let unsaid = abi::encode(&(genesis(&[1, 2]), founding(RULES)));
    Valset::init(&store.exec(env(Origin::Root)), &unsaid).unwrap();
}

#[test]
fn a_votes_link_says_that_the_computer_is_waited_for() {
    use store::standings::{On, Stage};
    let store = network(&[1, 2]);
    joins(&store, 3);
    let on = |store: &MockHost| {
        let path = [
            crate::OBJECT.to_owned(),
            abi::hex(&vote_id(store, &seats(3))),
        ];
        let ctx = store.query(env(Origin::Root));
        match crate::links::standing(&ctx, &path).unwrap().unwrap().stage {
            Stage::Waiting {
                on: On::Words(words),
            } => words,
            other => panic!("{other:?}"),
        }
    };
    votes(&store, 1, 10, seats(3));
    assert_eq!(on(&store), "1 of 2 approved");
    votes(&store, 2, 11, seats(3));
    assert_eq!(on(&store), "the computer to catch up");
}

fn vote_id(store: &MockHost, motion: &Motion) -> Vec<u8> {
    crate::rules::named(&store.query(env(Origin::Root)), motion)
}

fn candidates(store: &MockHost) -> Candidates {
    match ask(store, Query::Candidates) {
        Reply::Candidates(candidates) => candidates.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_network_asks_for_no_vote_until_six_computers_could_validate_it() {
    let store = network(&[1]);
    for n in 2..=5 {
        joins(&store, n);
        let stands = candidates(&store);
        assert!(stands.need_no_vote(), "{stands:?}");
    }
    run(&store, 6, enroll(6, Some(invite(1, 6)))).unwrap();
    assert!(
        candidates(&store).need_no_vote(),
        "a computer nobody heard from"
    );
    follows(&store, 6, 3, 2);
    let stands = Candidates {
        enough: 6,
        validators: 1,
        caught_up: 5,
        refused: None,
    };
    assert!(stands.could_grow());
    assert_eq!(candidates(&store), stands);
}

#[test]
fn six_computers_of_a_network_with_no_memory_limit_are_counted_beside_why_they_must_wait() {
    let store = founded_without_limits(&[1]).unwrap();
    for n in 2..=6 {
        joins(&store, n);
    }
    let stands = candidates(&store);
    assert!(stands.could_grow(), "{stands:?}");
    assert_eq!(stands.refused, Some(why_refused(&store, 1, seats(2))));
}

#[test]
fn a_computer_behind_the_rules_ahead_counts_only_where_a_vote_could_seat_it() {
    for (validators, could_sit) in [(&[1][..], 1), (&[1, 2, 3][..], 2)] {
        let store = network(validators);
        for n in [7, 8] {
            joins(&store, n);
        }
        tells(&store, 8, 4, &newer());
        for n in validators {
            tells(&store, *n, 10, &newer());
        }
        for n in validators {
            votes(&store, *n, 11, begins());
        }
        let is_seatable = |n: u8| seating(&store, n).unwrap().refused.is_none();
        let by_vote = [7, 8].iter().filter(|n| is_seatable(**n)).count();
        assert_eq!(by_vote, could_sit, "{validators:?}");
        assert_eq!(candidates(&store).caught_up, could_sit as u64);
    }
}
