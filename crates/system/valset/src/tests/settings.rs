// What the vote moves: the limits the kernel asks for, as founded, voted and taken off.
use super::*;
use crate::protocol::{Activation, Founding, Upgrade};
use crate::{Limits, NextLimits, Setting};
use abi::kernel::{self, validators as asked};
use abi::version::Version;
use std::collections::BTreeMap;

const EPOCH_LENGTH: u64 = 4;
const LIMITED: u64 = Version::Limits as u64;

fn limits(limits: Option<Limits>) -> Motion {
    Motion::Setting(Setting::Limits(limits))
}

fn named(limits: Option<Limits>) -> BTreeMap<String, Vec<u8>> {
    BTreeMap::from([(asked::LIMITS.to_owned(), abi::encode(&limits))])
}

fn genesis(validators: &[u8]) -> Genesis {
    Genesis {
        validators: validators.iter().map(|n| member(*n)).collect(),
        member_cap: 16,
        queries: QueryPolicy::Signed,
    }
}

fn founding(version: u64) -> Founding {
    Founding {
        genesis: [1; 32],
        epoch_length: EPOCH_LENGTH,
        version,
    }
}

fn founded_on(validators: &[u8], limits: Option<Limits>) -> MockHost {
    let store = MockHost::default();
    let mut settings = named(limits);
    settings.insert("a_later_setting".to_owned(), vec![9; 40]);
    let params = abi::encode(&(genesis(validators), founding(LIMITED), settings));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    store
}

fn at(height: u64, origin: Origin) -> Env {
    Env {
        height,
        ..env(origin)
    }
}

fn vote_at(store: &MockHost, height: u64, motion: Motion) -> Result<(), Error> {
    let env = at(height, Origin::Signed(key(1)));
    store.attempt(|| Valset::execute(&store.exec(env), Op::Vote(motion)))
}

fn limits_at(store: &MockHost, height: u64) -> (Option<Limits>, Option<NextLimits>) {
    match Valset::query(&store.query(at(height, Origin::Root)), Query::Limits).unwrap() {
        Reply::Limits { now, next } => (now, next),
        other => panic!("{other:?}"),
    }
}

fn told_the_kernel(store: &MockHost, height: u64) -> BTreeMap<String, Vec<u8>> {
    let read = kernel::Read::Validators(asked::Read::Settings);
    let bytes = Valset::kernel_read(&store.query(at(height, Origin::Root)), read).unwrap();
    match abi::decode(&bytes).unwrap() {
        asked::Reply::Settings(settings) => settings,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_limits_are_answered_as_founded_and_as_voted_from_the_next_epoch_on() {
    let own = Some(Limits::default());
    let least = Some(Limits::LEAST);
    let store = founded_on(&[1], own);
    assert_eq!(limits_at(&store, 1), (own, None));
    assert_eq!(told_the_kernel(&store, 3), named(own));
    let mut now = own;
    for (epoch, voted) in (0..).zip([least, None, own]) {
        let from = (epoch + 1) * EPOCH_LENGTH;
        let coming = |limits| Some(NextLimits { limits, from });
        vote_at(&store, from - 3, limits(voted)).unwrap();
        assert_eq!(limits_at(&store, from - 1), (now, coming(voted)));
        assert_eq!(told_the_kernel(&store, from - 1), named(voted));
        let again = vote_at(&store, from - 2, limits(voted)).unwrap_err();
        assert_eq!(again.code, code::WRONG_STATE);
        assert_eq!(limits_at(&store, from), (voted, None));
        assert_eq!(told_the_kernel(&store, from), named(voted));
        now = voted;
    }
}

#[test]
fn a_vote_taken_back_in_its_own_epoch_leaves_what_was_in_force() {
    let own = Some(Limits::default());
    let store = founded_on(&[1], own);
    vote_at(&store, 1, limits(None)).unwrap();
    vote_at(&store, 2, limits(own)).unwrap();
    assert_eq!(limits_at(&store, 2).0, own);
    assert_eq!(limits_at(&store, 4), (own, None));
}

#[test]
fn a_network_takes_a_vote_on_limits_only_where_its_protocol_enforces_them() {
    let store = MockHost::default();
    let before = founding(LIMITED - 1);
    let params = abi::encode(&(genesis(&[1]), before));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    let voted = Some(Limits::default());
    let refused = |height| {
        let refused = vote_at(&store, height, limits(voted)).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE, "block {height}");
    };
    refused(1);
    let upgrade = Upgrade {
        previous: Activation {
            version: LIMITED - 1,
            from: 0,
        },
        next: Activation {
            version: LIMITED,
            from: 9,
        },
    };
    vote_at(&store, 5, Motion::Upgrade(upgrade)).unwrap();
    refused(7);
    assert_eq!(limits_at(&store, 8), (None, None));
    assert!(told_the_kernel(&store, 11).is_empty());
    let unlimited = vote_at(&store, 9, limits(None)).unwrap_err();
    assert_eq!(unlimited.code, code::WRONG_STATE);
    vote_at(&store, 9, limits(voted)).unwrap();
    assert_eq!(limits_at(&store, 12), (voted, None));

    let unrecorded = found(&[1], 16).unwrap();
    let refused = vote_at(&unrecorded, 1, limits(voted)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn limits_the_vote_that_raises_them_again_could_not_run_on_are_refused() {
    let store = founded_on(&[1], None);
    let least = Limits::LEAST;
    let short = [
        Limits {
            fuel: least.fuel - 1,
            ..least
        },
        Limits {
            memory_bytes: least.memory_bytes - 1,
            ..least
        },
        Limits {
            block_fuel: least.block_fuel - 1,
            ..least
        },
    ];
    for short in short {
        assert_eq!(
            refused(&store, 1, Op::Vote(limits(Some(short)))),
            code::INVALID_INPUT
        );
    }
    assert_eq!(limits_at(&store, 3), (None, None));
}

#[test]
fn a_setting_waits_for_its_votes_where_waiting_alone_tells_of_it() {
    let store = founded_on(&[1, 2], Some(Limits::default()));
    assert!(matches!(
        vote(&store, 1, limits(None)).unwrap(),
        Voted::Counted {
            votes: 1,
            needed: 2
        }
    ));
    let page = PageRequest::default();
    let query = Query::Waiting { page: page.clone() };
    let Reply::Waiting { page: waiting, .. } = ask(&store, query) else {
        panic!()
    };
    let rows = waiting.items.iter().map(|row| row.read().unwrap().motion);
    assert_eq!(rows.collect::<Vec<_>>(), [Open::of(&limits(None))]);
    let older = [
        Query::Motions { page: page.clone() },
        Query::Ballots { page },
    ];
    for query in older {
        let Reply::Motions { page, .. } = ask(&store, query) else {
            panic!()
        };
        assert!(page.items.is_empty());
    }
    assert_eq!(vote(&store, 2, limits(None)).unwrap(), Voted::Enacted);
}
