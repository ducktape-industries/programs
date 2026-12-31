//! Whom a waiting vote is told to, on a network whose notifications role is seated.
use ::program::Cause;
use ::program::implements::Called;
use abi::version::Version;
use notifications_trait::Op as Notifies;
use notifications_trait::{Report, Strength};
use notifier_trait::{Actor, Change, Kind as Told, Reason, Reported, Source, Words};

use super::*;
use crate::notices::{begins, carried_out, stops_with};
use crate::protocol::{Activation, Upgrade, after_opening};
use crate::rules::{BLOCK_TIME, Moving};
use crate::{Few, Limits, Part, Setting};

const CID: AccountNumber = 15;
pub(super) const FEED: &str = "feed";

pub(super) fn managed(number: AccountNumber, manager: AccountNumber) -> Profile {
    let kind = Kind::Program {
        script: None,
        manager,
        category: Category::Agent,
        standing: Standing::Active,
    };
    profile(number, kind)
}

pub(super) fn seated(origin: Origin, sender: Option<AccountNumber>) -> Env {
    Env {
        sender: sender.map(Principal::Account),
        roles: MockHost::roles_and(MockHost::roles(), notifications_trait::NAME, FEED),
        ..env(origin)
    }
}

fn network() -> MockHost {
    managed_by_people(found(&[1, 2, 3, 4], 8).unwrap())
}

fn network_of_newest_rules() -> MockHost {
    let store = reads_invites();
    let founded = settings::founding(Version::Prepared as u64);
    let params = (
        settings::genesis(&[1, 2, 3, 4]),
        founded,
        settings::named(Some(Limits::default())),
    );
    Valset::init(&store.exec(env(Origin::Root)), &abi::encode(&params)).unwrap();
    managed_by_people(store)
}

fn managed_by_people(store: MockHost) -> MockHost {
    let agents = vec![managed(11, ADA), managed(12, BOB), managed(13, BOB)];
    let mut roster = roster(&[(1, 11), (2, 12), (3, 13)], agents);
    roster.profiles.insert(CID, profile(CID, Kind::User));
    store.identity(roster);
    store
}

fn books(store: &MockHost, n: u8, account: Option<AccountNumber>, op: Op) {
    let frame = seated(Origin::Signed(key(n)), account);
    store
        .attempt(|| Valset::execute(&store.exec(frame), op))
        .unwrap();
    let booked = (crate::PROGRAM.to_owned(), abi::encode(&Op::Tell));
    let sent = told_apart(store);
    assert_eq!(sent.last(), Some(&booked), "the vote itself tells nobody");
}

pub(super) fn its_own() -> Env {
    seated(Origin::Program(crate::PROGRAM.into()), None)
}

fn sends(store: &MockHost, n: u8, account: Option<AccountNumber>, op: Op) -> Vec<Report> {
    books(store, n, account, op);
    tells(store)
}

fn tells(store: &MockHost) -> Vec<Report> {
    store
        .attempt(|| crate::notices::tell(&store.exec(its_own())))
        .unwrap();
    reported(store)
}

pub(super) fn reported(store: &MockHost) -> Vec<Report> {
    let emitted = store.take_emissions().into_iter();
    let to_the_feed = emitted.filter(|message| message.target == FEED);
    to_the_feed
        .flat_map(|message| {
            let told: Option<Notifies> = Called::opened::<Notifies, _>(&message.payload);
            told.unwrap().reported()
        })
        .collect()
}

pub(super) fn told(report: &Report) -> Vec<AccountNumber> {
    report.relations.iter().map(|to| to.recipient).collect()
}

pub(super) fn words(store: &MockHost, report: &Report) -> Option<Words> {
    words_at(store, 3, report)
}

pub(super) fn asks_words(report: &Report, recipient: AccountNumber) -> Query {
    let change = Change {
        seq: 1,
        source: Source {
            program: crate::PROGRAM.into(),
            object: report.object.clone(),
        },
        revision: 1,
        recipient,
        reason: Reason::Assignment,
        kind: Told::Added,
        detail: Vec::new(),
        actor: report.actor.clone(),
        cause: Cause::Direct,
        height: 3,
    };
    Query::Words {
        change: Box::new(Reported(change)),
    }
}

fn words_at(store: &MockHost, height: u64, report: &Report) -> Option<Words> {
    let asked = store.query(Env {
        height,
        ..seated(Origin::Program(FEED.into()), None)
    });
    match Valset::query(&asked, asks_words(report, BOB)).unwrap() {
        Reply::Words(words) => words.map(|words| *words),
        other => panic!("{other:?}"),
    }
}

fn opens() -> Motion {
    Motion::Door { open: true }
}

#[test]
fn a_waiting_vote_is_told_to_who_manages_the_validators_still_to_vote_until_it_passes() {
    let store = network();
    let first = sends(&store, 20, Some(ADA), Op::Vote(opens()));
    assert_eq!(first.len(), 1);
    assert_eq!(told(&first[0]), [BOB]);
    assert_eq!(first[0].actor, Actor::Account(ADA));
    assert_eq!(first[0].relations[0].strength, Some(Strength::Alert));
    let said = words(&store, &first[0]).unwrap();
    assert_eq!(said.title, "account 10 proposes letting any computer join");
    assert_eq!(said.body, "Your approval is needed.");
    let id = first[0].object.id();
    assert_eq!(said.link.unwrap(), format!("valset/vote/{id}"));
    assert!(said.waits);

    let one_of_two = sends(&store, 2, None, Op::Vote(opens()));
    assert!(one_of_two.is_empty());

    let passed = sends(&store, 3, None, Op::Vote(opens()));
    assert_eq!(passed.len(), 1);
    assert!(told(&passed[0]).is_empty());
    assert_eq!(passed[0].object, first[0].object);
    assert_eq!(words(&store, &first[0]), None);
    assert_eq!(ask(&store, Query::Door), Reply::Door { open: true });
}

#[test]
fn a_waiting_vote_is_told_to_a_person_a_validators_key_is_a_device_of() {
    let store = managed_by_people(found(&[1, 2, 3, 4], 8).unwrap());
    store.identity(roster(&[(1, 11), (2, BOB)], vec![managed(11, ADA)]));
    let first = sends(&store, 20, Some(ADA), Op::Vote(opens()));
    assert_eq!(told(&first[0]), [BOB]);
    let his = sends(&store, 21, Some(BOB), Op::Vote(opens()));
    assert!(told(&his[0]).is_empty(), "his other device cast it");
}

#[test]
fn a_motion_people_were_asked_to_vote_for_is_not_told_beside_its_request() {
    let store = network();
    let asking = |origin: Origin, sender: Option<AccountNumber>| {
        let seated = seated(origin, sender);
        let roles = MockHost::roles_and(seated.roles, abi::role::APPROVALS, approvals::PROGRAM);
        Env { roles, ..seated }
    };
    let asks = Op::Ask {
        motion: opens(),
        note: String::new(),
    };
    for op in [asks, Op::Vote(opens())] {
        let frame = asking(Origin::Signed(key(20)), Some(ADA));
        store
            .attempt(|| Valset::execute(&store.exec(frame), op))
            .unwrap();
    }
    store.take_emissions();
    let itself = asking(Origin::Program(crate::PROGRAM.into()), None);
    store
        .attempt(|| crate::notices::tell(&store.exec(itself)))
        .unwrap();
    assert!(store.take_emissions().is_empty());
}

#[test]
fn a_vote_that_names_a_block_is_told_and_its_notices_taken_back_as_any_other() {
    let store = network();
    let joins = || Op::VoteSince {
        motion: opens(),
        since: 2,
    };
    let first = sends(&store, 20, Some(ADA), joins());
    assert_eq!(told(&first[0]), [BOB]);
    assert!(sends(&store, 2, None, joins()).is_empty());
    let passed = sends(&store, 3, None, joins());
    assert_eq!((passed.len(), told(&passed[0])), (1, vec![]));
    let late = sends(&store, 20, Some(ADA), joins());
    assert!(late.is_empty(), "it passed: nobody is asked again");
}

#[test]
fn a_vote_taken_back_takes_its_notices_back_and_the_same_one_is_told_again() {
    let store = network();
    let first = sends(&store, 20, Some(ADA), Op::Vote(opens()));
    let back = sends(&store, 20, Some(ADA), Op::Unvote(opens()));
    assert_eq!((told(&first[0]), told(&back[0])), (vec![BOB], vec![]));
    let again = sends(&store, 20, Some(ADA), Op::Vote(opens()));
    assert_eq!(told(&again[0]), [BOB]);
}

#[test]
fn a_vote_stands_where_the_accounts_cannot_be_read() {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    books(&store, 1, None, Op::Vote(opens()));
    store.refused(|| crate::notices::tell(&store.exec(its_own())));
    let agents = vec![managed(12, BOB)];
    store.identity(roster(&[(2, 12)], agents));
    let next = sends(&store, 3, None, Op::Vote(opens()));
    assert_eq!(told(&next[0]), [BOB]);
    assert_eq!(next[0].actor, Actor::Key(key(1)), "who proposed it");
    let voters = vec![key(1), key(3)];
    assert_eq!(motions(&store, 3).1[0].voters, voters);
}

#[test]
fn a_vote_whose_block_has_come_is_worded_no_longer_and_its_notice_is_taken_back() {
    let store = reads_invites();
    let founded = settings::founding(Version::Running as u64 - 1);
    let params = abi::encode(&(settings::genesis(&[1, 2, 3, 4]), founded));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    let store = managed_by_people(store);
    let height = 3;
    let Reply::ProtocolAt(Some(previous)) = ask(&store, Query::ProtocolAt { height }) else {
        panic!()
    };
    let from = after_opening(height, 4).unwrap();
    let next = Activation {
        version: previous.version + 1,
        from,
    };
    let change = Upgrade { previous, next };
    let first = sends(&store, 1, None, Op::Vote(Motion::UpgradeVouched(change)));
    let said = words(&store, &first[0]).unwrap();
    assert_eq!(said.title, "account 10 proposes new rules");
    let version = next.version;
    let at_number = format!("Version {version} begins at block {from}.");
    assert_eq!(said.body, format!("{at_number} Your approval is needed."));
    let in_two_hours = Moving {
        now: Some(7_200_000 / (from - height)),
        next: None,
    };
    BLOCK_TIME.put(&store.exec(its_own()), &in_two_hours);
    let from_now = format!("Version {version} begins about 2 hours from now.");
    let said = words(&store, &first[0]).unwrap();
    assert_eq!(said.body, format!("{from_now} Your approval is needed."));
    let asked_at = store.query(Env {
        height,
        ..its_own()
    });
    let counted = begins(&asked_at, &change, "after this was asked").unwrap();
    let after = format!("Version {version} begins about 2 hours after this was asked.");
    assert_eq!(counted, after);
    assert_eq!(words_at(&store, from, &first[0]), None);
    let its_block = Env {
        height: from,
        ..its_own()
    };
    store
        .attempt(|| crate::rules::lapse(&store.exec(its_block)))
        .unwrap();
    let booked = (crate::PROGRAM.to_owned(), abi::encode(&Op::Tell));
    assert_eq!(told_apart(&store), [booked]);
    let over = tells(&store);
    assert_eq!(over.len(), 1);
    assert_eq!(over[0].object, first[0].object);
    assert!(told(&over[0]).is_empty());
}

#[test]
fn a_new_validator_hears_the_votes_that_wait() {
    let store = managed_by_people(seating::network(&[1, 2, 3, 4]));
    seating::joins(&store, 5);
    let agents = vec![managed(11, ADA), managed(14 + 2, CID)];
    store.identity(roster(&[(1, 11), (5, 16)], agents));
    let reads = Op::Vote(Motion::Queries {
        policy: QueryPolicy::Open,
    });
    let waits = sends(&store, 2, None, reads);
    assert_eq!(told(&waits[0]), [ADA]);
    let seats = || Op::Vote(Motion::Promote { key: key(5) });
    let first = sends(&store, 2, None, seats());
    assert_eq!(told(&first[0]), [ADA]);
    sends(&store, 3, None, seats());
    let decided = sends(&store, 4, None, seats());
    assert_eq!(decided[0].object, first[0].object);
    assert!(told(&decided[0]).is_empty(), "no vote is waited for");
    seating::follows(&store, 5, 4, 3);
    let seated = tells(&store);
    let about_reading = seated
        .iter()
        .find(|report| report.object == waits[0].object);
    assert_eq!(told(about_reading.unwrap()), [ADA, CID]);
}

#[test]
fn a_vote_on_a_validator_names_its_computer() {
    let store = network();
    let demote = Op::Vote(Motion::Demote { key: key(4) });
    let first = sends(&store, 20, Some(ADA), demote);
    let said = words(&store, &first[0]).unwrap();
    assert_eq!(
        said.title,
        "account 10 proposes taking node-4 out of the validators"
    );
    let stops = stops_with(Few::of(3).unwrap());
    assert_eq!(
        said.body,
        format!(
            "It stays in the network as an ordinary computer. {stops} Your approval is needed."
        )
    );
}

#[test]
fn whoever_votes_hears_what_one_computer_off_does_to_so_few_validators() {
    let six = "With 6 it goes on with one off, even after two are lost for good and taken out.";
    for (validators, says) in [
        (
            3,
            "With 3 validators the network stops whenever one of them is off or can't be reached.",
        ),
        (
            4,
            "With 4 validators the network goes on with one of them off, until 1 is lost for good and taken out: then the 3 left all have to be on.",
        ),
        (
            5,
            "With 5 validators the network goes on with one of them off, until 2 are lost for good and taken out: then the 3 left all have to be on.",
        ),
    ] {
        let few = Few::of(validators).unwrap();
        assert_eq!(stops_with(few), format!("{says} {six}"));
    }
}

#[test]
fn a_vote_that_takes_a_computer_out_whole_says_so_alone_and_among_others() {
    let store = network();
    let role = abi::role::HALO.to_owned();
    let op = abi::encode(&halo_role::Op::TakeOut { node: key(4) });
    let among_others = Part::Role {
        role: role.clone(),
        op: op.clone(),
        with: Vec::new(),
    };
    let first = sends(&store, 20, Some(ADA), Op::Vote(Motion::Role { role, op }));
    let said = words(&store, &first[0]).unwrap();
    let title = "account 10 proposes removing node-4 from the network";
    assert_eq!(said.title, title);
    let first_digits = &abi::hex(&key(4))[..8];
    assert_eq!(
        carried_out(&[among_others]),
        format!("take the computer {first_digits} out of the network")
    );
    let stops = stops_with(Few::of(3).unwrap());
    assert_eq!(said.body, format!("{stops} Your approval is needed."));
}

#[test]
fn a_setting_is_told_with_what_it_replaces() {
    let store = network_of_newest_rules();
    for (setting, title, instead) in [
        (
            Setting::MemberCap { members: 40 },
            "account 10 proposes a new computer limit",
            "40 instead of 16.",
        ),
        (
            Setting::BlockTime { millis: 1500 },
            "account 10 proposes a new save interval",
            "1.5 seconds.",
        ),
        (
            Setting::PreparationMemory { bytes: 2048 << 20 },
            "account 10 proposes a new memory limit for preparing updates",
            "2048 MB instead of 1024 MB.",
        ),
    ] {
        let vote = Op::Vote(Motion::Setting(setting));
        let first = sends(&store, 20, Some(ADA), vote);
        let said = words(&store, &first[0]).unwrap();
        assert_eq!(said.title, title);
        assert_eq!(said.body, format!("{instead} Your approval is needed."));
    }
}
