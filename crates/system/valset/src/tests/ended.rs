// That the network is over, as its people are told and as anybody reads it.
use abi::open::Later;
use notifications_trait::{Report, Strength};
use notifier_trait::Actor;
use scheduler_role::When;

use super::notices::{FEED, its_own, managed, reported, seated, told, words};
use super::*;
use crate::Ended;

const COMPUTER: AccountNumber = 11;
const AGENT: AccountNumber = 12;

fn network() -> MockHost {
    let store = found(&[1], 8).unwrap();
    let computer = managed(COMPUTER, ADA);
    store.identity(roster(&[(1, COMPUTER)], vec![computer]));
    store
}

/// Ada alone, with an agent of hers.
fn network_of_one_person(who_manages_its_computer: AccountNumber) -> MockHost {
    let store = found(&[1], 8).unwrap();
    let agents = vec![
        managed(COMPUTER, who_manages_its_computer),
        managed(AGENT, ADA),
    ];
    let mut roster = roster(&[(1, COMPUTER)], agents);
    roster.profiles.remove(&BOB);
    store.identity(roster);
    store
}

fn says(store: &MockHost, n: u8, account: AccountNumber, ended: bool) {
    let frame = seated(Origin::Signed(key(n)), Some(account));
    let vote = Op::Vote(Motion::End { ended });
    store
        .attempt(|| Valset::execute(&store.exec(frame), vote))
        .unwrap();
    let telling = abi::encode(&Op::TellEnded { after: None });
    let booked = (crate::PROGRAM.to_owned(), telling);
    assert!(told_apart(store).contains(&booked));
}

fn tells(store: &MockHost) -> Vec<Report> {
    store
        .attempt(|| crate::ended::tell(&store.exec(its_own()), None))
        .unwrap();
    reported(store)
}

/// When the last run of the telling has the end be told, and the block of that end.
fn is_told_at(store: &MockHost) -> (When, u64) {
    store
        .attempt(|| crate::ended::tell(&store.exec(its_own()), None))
        .unwrap();
    let mut booked = store.take_emissions();
    booked.retain(|message| message.target != FEED);
    let [booked] = &booked[..] else {
        panic!("{booked:?}")
    };
    let booked = abi::decode(&booked.payload).unwrap();
    let scheduler_role::Op::Book { when, payload, .. } = booked else {
        panic!("{booked:?}")
    };
    match abi::decode(&payload).unwrap() {
        Op::EndedTold { height } => (when, height),
        other => panic!("{other:?}"),
    }
}

fn over(store: &MockHost) -> Option<Ended> {
    let settings = whole::runs_by(&whole::now(store), None);
    settings.ended.0.map(|ended| ended.read().unwrap())
}

#[test]
fn everybody_but_who_ended_the_network_is_told_that_it_is_over_and_by_whom() {
    for (n, account) in [(20, ADA), (1, COMPUTER)] {
        let store = network();
        assert_eq!(over(&store), None);
        says(&store, n, account, true);
        let Env { time, height, .. } = env(Origin::Root);
        let ended = Ended {
            by: Some(ADA),
            at: time,
            height,
            told: Later(false),
        };
        assert_eq!(over(&store), Some(ended));

        let reports = tells(&store);
        let to: Vec<AccountNumber> = reports.iter().flat_map(told).collect();
        assert_eq!(to, [BOB]);
        let his = reports.iter().find(|report| told(report) == [BOB]).unwrap();
        assert_eq!(his.actor, Actor::Account(ADA));
        assert_eq!(his.relations[0].strength, Some(Strength::Alert));
        let said = words(&store, his).unwrap();
        assert_eq!(said.title, "net has ended");
        let body =
            "account 10 ended it. Its messages, pages and files go once its computers are off.";
        assert_eq!(said.body, body);
    }
}

#[test]
fn a_network_that_goes_on_after_all_takes_back_what_it_told() {
    let store = network();
    let end = |ended: bool| Op::Vote(Motion::End { ended });
    assert_eq!(refused(&store, 1, end(false)), code::WRONG_STATE);
    says(&store, 20, ADA, true);
    let first = tells(&store);
    assert_eq!(refused(&store, 1, end(true)), code::WRONG_STATE);

    says(&store, 20, ADA, false);
    assert_eq!(over(&store), None);
    let back = tells(&store);
    let objects = |reports: &[Report]| -> Vec<_> {
        let of = reports.iter().map(|report| report.object.clone());
        of.collect()
    };
    assert_eq!(objects(&back), objects(&first));
    assert!(back.iter().all(|report| told(report).is_empty()));
    assert_eq!(words(&store, &first[0]), None);
}

#[test]
fn the_end_is_told_once_whoever_it_was_told_to_had_the_time_to_hear_it() {
    let Env { time, height, .. } = env(Origin::Root);
    let store = network();
    says(&store, 20, ADA, true);
    let (when, of) = is_told_at(&store);
    assert_eq!((when, of), (When::Time(time + 90_000), height));
    assert_eq!(over(&store).unwrap().told, Later(false));
    let is_told = |of: u64| {
        store
            .attempt(|| crate::ended::told(&store.exec(its_own()), of))
            .unwrap();
        over(&store).map(|ended| ended.told.0)
    };
    assert_eq!(is_told(of - 1), Some(false), "an end taken back before it");
    assert_eq!(is_told(of), Some(true));
    says(&store, 20, ADA, false);
    assert_eq!(is_told(of), None, "it goes on after all");

    let alone = network_of_one_person(ADA);
    says(&alone, 20, ADA, true);
    assert_eq!(is_told_at(&alone).0, When::Height(height + 1));
    let hears_it_of_her_agent = network_of_one_person(AGENT);
    says(&hears_it_of_her_agent, 1, COMPUTER, true);
    assert_eq!(over(&hears_it_of_her_agent).unwrap().by, Some(AGENT));
    assert_eq!(
        is_told_at(&hears_it_of_her_agent).0,
        When::Time(time + 90_000)
    );
}
