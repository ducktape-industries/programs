// What the vote moves: the limits and the block time the kernel asks for, as founded, voted and
// taken off, and the member cap, in force at once.
use super::*;
use crate::protocol::{Activation, Founding, Upgrade};
use crate::{Limits, MAX_MEMBERS, NextBlockTime, NextLimits, NextPreparationMemory, Setting};
use abi::kernel::{self, validators as asked};
use abi::version::Version;
use std::collections::BTreeMap;

const EPOCH_LENGTH: u64 = 4;
const LIMITED: u64 = Version::Limits as u64;
const GROWN: u64 = Version::Growth as u64;
const FOUNDED_MS: u64 = 1_000;
const FULL: u8 = 16;

fn limits(limits: Option<Limits>) -> Motion {
    Motion::Setting(Setting::Limits(limits))
}

pub(super) fn named(limits: Option<Limits>) -> BTreeMap<String, Vec<u8>> {
    BTreeMap::from([(asked::LIMITS.to_owned(), abi::encode(&limits))])
}

pub(super) fn genesis(validators: &[u8]) -> Genesis {
    Genesis {
        validators: validators.iter().map(|n| member(*n)).collect(),
        member_cap: 16,
        queries: QueryPolicy::Signed,
    }
}

pub(super) fn founding(version: u64) -> Founding {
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
        Reply::Limits { now, next } => {
            let settings = whole::runs_by(&whole::on(store, height), None);
            assert_eq!((settings.limits, settings.next_limits), (now, next));
            (now, next)
        }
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

fn its_node_executes(store: &MockHost, protocol: u64) {
    use abi::carrier::{Act, valset};
    let runs = crate::Runs {
        commit: None,
        core: None,
        protocol,
        leaves: crate::Later(None),
        went_back: crate::Later(None),
        starts_again: crate::Later(false),
        caught_up: crate::Later(None),
        keeps_logs: crate::Later(false),
        in_app: crate::Later(false),
        reads_given: crate::Later(false),
    };
    let mut at = env(Origin::Signed(key(1)));
    at.height = 4;
    let act = Act::Valset(valset::Act::Runs(crate::Open::of(&runs)));
    store
        .attempt(|| Valset::carrier(&store.exec(at), act))
        .unwrap();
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
    its_node_executes(&store, upgrade.next.version);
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
    let least = || limits(Some(Limits::LEAST));
    assert!(matches!(
        vote(&store, 1, least()).unwrap(),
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
    assert_eq!(rows.collect::<Vec<_>>(), [Open::of(&least())]);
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
    assert_eq!(vote(&store, 2, least()).unwrap(), Voted::Enacted);
}

fn cap(members: u32) -> Motion {
    Motion::Setting(Setting::MemberCap { members })
}

fn pace(millis: u64) -> Motion {
    Motion::Setting(Setting::BlockTime { millis })
}

fn grown() -> MockHost {
    let store = reads_invites();
    let mut settings = named(Some(Limits::default()));
    let founded = abi::encode(&FOUNDED_MS);
    settings.insert(asked::BLOCK_TIME_MS.to_owned(), founded);
    let params = abi::encode(&(genesis(&[1]), founding(GROWN), settings));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    store
}

fn cap_of(store: &MockHost) -> u32 {
    match ask(store, Query::MemberCap) {
        Reply::MemberCap { members } => members,
        other => panic!("{other:?}"),
    }
}

fn pace_at(store: &MockHost, height: u64) -> (Option<u64>, Option<NextBlockTime>) {
    match Valset::query(&store.query(at(height, Origin::Root)), Query::BlockTime).unwrap() {
        Reply::BlockTime { now, next } => {
            let settings = whole::runs_by(&whole::on(store, height), None);
            assert_eq!((settings.block_time, settings.next_block_time), (now, next));
            (now, next)
        }
        other => panic!("{other:?}"),
    }
}

fn told_pace(store: &MockHost, height: u64) -> Option<Vec<u8>> {
    told_the_kernel(store, height)
        .get(asked::BLOCK_TIME_MS)
        .cloned()
}

#[test]
fn a_vote_admits_the_member_past_the_founding_cap() {
    let store = grown();
    for n in 2..=FULL {
        run(&store, n, enroll(n, Some(invite(1, n)))).unwrap();
    }
    let next = FULL + 1;
    assert_eq!(
        refused(&store, next, enroll(next, Some(invite(1, next)))),
        code::CAPACITY
    );
    assert_eq!(cap_of(&store), u32::from(FULL));
    assert_eq!(vote(&store, 1, cap(40)).unwrap(), Voted::Enacted);
    run(&store, next, enroll(next, Some(invite(1, next)))).unwrap();
    assert_eq!(held(&store, next), Some(membership(next, Role::Resident)));
    assert_eq!(cap_of(&store), 40);
}

#[test]
fn a_cap_below_the_membership_keeps_every_member_and_admits_no_other() {
    let store = grown();
    for n in 2..=4 {
        run(&store, n, enroll(n, Some(invite(1, n)))).unwrap();
    }
    vote(&store, 1, cap(2)).unwrap();
    assert_eq!(held(&store, 4), Some(membership(4, Role::Resident)));
    assert_eq!(
        refused(&store, 5, enroll(5, Some(invite(1, 5)))),
        code::CAPACITY
    );
}

#[test]
fn the_block_time_is_answered_as_founded_and_as_voted_from_the_next_epoch_on() {
    let store = grown();
    assert_eq!(pace_at(&store, 1), (Some(FOUNDED_MS), None));
    assert_eq!(told_pace(&store, 3), Some(abi::encode(&FOUNDED_MS)));
    vote_at(&store, 1, pace(250)).unwrap();
    let from = EPOCH_LENGTH;
    let next = Some(NextBlockTime { millis: 250, from });
    assert_eq!(pace_at(&store, 3), (Some(FOUNDED_MS), next));
    assert_eq!(told_pace(&store, 3), Some(abi::encode(&250u64)));
    assert_eq!(pace_at(&store, from), (Some(250), None));
    assert_eq!(told_pace(&store, 7), Some(abi::encode(&250u64)));
}

#[test]
fn a_cap_or_a_block_time_no_network_can_hold_or_already_holds_is_refused() {
    let store = grown();
    for (motion, refusal) in [
        (cap(0), code::INVALID_INPUT),
        (cap(MAX_MEMBERS + 1), code::INVALID_INPUT),
        (pace(0), code::INVALID_INPUT),
        (cap(u32::from(FULL)), code::WRONG_STATE),
        (pace(FOUNDED_MS), code::WRONG_STATE),
    ] {
        assert_eq!(refused(&store, 1, Op::Vote(motion)), refusal);
    }
    vote(&store, 1, cap(MAX_MEMBERS)).unwrap();
}

#[test]
fn a_founding_cap_no_vote_could_name_is_refused() {
    for cap in [0, MAX_MEMBERS + 1] {
        let refused = found(&[1], cap).err();
        assert_eq!(
            refused.map(|error| error.code),
            Some(code::INVALID_INPUT.into()),
            "{cap}"
        );
    }
}

#[test]
fn a_cap_and_a_block_time_wait_for_the_protocol_whose_nodes_read_them() {
    let store = MockHost::default();
    let before = founding(GROWN - 1);
    let params = abi::encode(&(genesis(&[1]), before, named(None)));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    let refused = |height| {
        for motion in [cap(40), pace(250)] {
            let refused = vote_at(&store, height, motion).unwrap_err();
            assert_eq!(refused.code, code::WRONG_STATE, "block {height}");
        }
    };
    refused(1);
    let upgrade = Upgrade {
        previous: Activation {
            version: GROWN - 1,
            from: 0,
        },
        next: Activation {
            version: GROWN,
            from: 9,
        },
    };
    its_node_executes(&store, upgrade.next.version);
    vote_at(&store, 5, Motion::Upgrade(upgrade)).unwrap();
    refused(7);
    assert_eq!(pace_at(&store, 8), (None, None));
    assert_eq!(told_pace(&store, 11), None);
    vote_at(&store, 9, cap(40)).unwrap();
    vote_at(&store, 9, pace(250)).unwrap();
    assert_eq!(cap_of(&store), 40);
    assert_eq!(pace_at(&store, 12), (Some(250), None));
}

fn memory(bytes: u64) -> Motion {
    Motion::Setting(Setting::PreparationMemory { bytes })
}

fn memory_at(store: &MockHost, height: u64) -> (u64, Option<NextPreparationMemory>) {
    let query = store.query(at(height, Origin::Root));
    match Valset::query(&query, Query::PreparationMemory).unwrap() {
        Reply::PreparationMemory { now, next } => (now, next),
        other => panic!("{other:?}"),
    }
}

fn told_memory(store: &MockHost, height: u64) -> Option<Vec<u8>> {
    told_the_kernel(store, height)
        .get(asked::PREPARATION_MEMORY)
        .cloned()
}

#[test]
fn a_preparation_holds_what_the_vote_last_said_from_the_next_epoch_on() {
    let store = MockHost::default();
    let founded = founding(Version::Prepared as u64);
    let params = abi::encode(&(genesis(&[1]), founded, named(None)));
    Valset::init(&store.exec(env(Origin::Root)), &params).unwrap();
    assert_eq!(memory_at(&store, 1), (asked::PREPARATION_BYTES, None));
    assert_eq!(told_memory(&store, 1), None);
    let unmoved = vote_at(&store, 1, memory(asked::PREPARATION_BYTES)).unwrap_err();
    assert_eq!(unmoved.code, code::WRONG_STATE);
    vote_at(&store, 1, memory(7)).unwrap();
    let from = EPOCH_LENGTH;
    let next = Some(NextPreparationMemory { bytes: 7, from });
    assert_eq!(memory_at(&store, 3), (asked::PREPARATION_BYTES, next));
    assert_eq!(told_memory(&store, 3), Some(abi::encode(&7u64)));
    assert_eq!(memory_at(&store, from), (7, None));
    assert_eq!(told_memory(&store, from), Some(abi::encode(&7u64)));

    let refused = vote_at(&grown(), 1, memory(7)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}
