use super::*;
use crate::Later;
use crate::protocol::{
    Activation, Adoption, Binary, Core, Founding, History, Import, Platform, Start, Upgrade,
    after_opening,
};
use crate::{CoreUpdate, Setting, rules};

mod turns;

fn initial() -> Founding {
    Founding {
        genesis: [1; 32],
        epoch_length: 4,
        version: 2,
    }
}

fn import() -> Import {
    Import {
        network: NETWORK.to_vec(),
        founding: initial(),
        history: History {
            reads: Some(1),
            ..History::default()
        },
        requested: 4,
    }
}

fn vote_at(store: &MockHost, height: u64, motion: Motion) -> Result<(), Error> {
    votes_at(store, 1, height, motion)
}

fn votes_at(store: &MockHost, voter: u8, height: u64, motion: Motion) -> Result<(), Error> {
    let mut at = env(Origin::Signed(key(voter)));
    at.height = height;
    store.attempt(|| Valset::execute(&store.exec(at), Op::Vote(motion)))
}

#[test]
fn the_first_enactment_has_one_key_even_with_competing_votes() {
    let store = founded();
    let proposal = import();
    let mut competing = proposal.clone();
    competing.requested += 1;
    let other = Op::Vote(Motion::ImportProtocol(Box::new(competing)));
    let chosen = Op::Vote(Motion::ImportProtocol(Box::new(proposal.clone())));
    run(&store, 1, other.clone()).unwrap();
    run(&store, 1, chosen.clone()).unwrap();
    let page = PageRequest::first(2);
    let ordinary = Query::Motions { page: page.clone() };
    let Reply::Motions { page: old, .. } = ask(&store, ordinary) else {
        panic!()
    };
    assert!(old.items.is_empty());
    let Reply::Motions { page: all, .. } = ask(&store, Query::Ballots { page }) else {
        panic!()
    };
    assert_eq!(all.items.len(), 2);
    assert_eq!(
        ask(&store, Query::ProtocolStart),
        Reply::ProtocolStart(None)
    );
    run(&store, 2, chosen).unwrap();
    assert!(run(&store, 2, other).is_err());
    assert!(waiting(&store, 3, None).items.is_empty());
    let start = Start::Imported {
        at: 3,
        proposal: Box::new(proposal),
    };
    assert_eq!(
        start.first(),
        Some(Activation {
            version: 2,
            from: 5
        })
    );
    assert_eq!(
        ask(&store, Query::ProtocolStart),
        Reply::ProtocolStart(Some(start))
    );
}

#[test]
fn a_future_vote_cannot_rewrite_history_or_occupy_the_opening() {
    let store = found(&[1], 8).unwrap();
    let previous = Activation {
        version: 2,
        from: 5,
    };
    let next = Activation {
        version: 3,
        from: 9,
    };
    let upgrade = Upgrade { previous, next };
    assert!(vote_at(&store, 3, Motion::UpgradeVouched(upgrade)).is_err());
    vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).unwrap();
    assert!(vote_at(&store, 4, Motion::UpgradeVouched(upgrade)).is_err());
    let opening = Activation { from: 8, ..next };
    assert!(
        vote_at(
            &store,
            5,
            Motion::UpgradeVouched(Upgrade {
                previous,
                next: opening
            })
        )
        .is_err()
    );
    vote_at(&store, 5, Motion::UpgradeVouched(upgrade)).unwrap();
    assert!(vote_at(&store, 5, Motion::UpgradeVouched(upgrade)).is_err());
    let later = Upgrade {
        previous: next,
        next: Activation {
            version: 4,
            from: 13,
        },
    };
    vote_at(&store, 9, Motion::UpgradeVouched(later)).unwrap();
    let page = PageRequest {
        after: None,
        limit: Some(1),
    };
    let Reply::Upgrades(first) = ask(&store, Query::Upgrades { page }) else {
        panic!()
    };
    assert_eq!(first.items, [Adoption { at: 5, upgrade }]);
    let page = PageRequest {
        after: Some(first.next.unwrap()),
        limit: Some(1),
    };
    let Reply::Upgrades(second) = ask(&store, Query::Upgrades { page }) else {
        panic!()
    };
    assert_eq!(
        second.items,
        [Adoption {
            at: 9,
            upgrade: later
        }]
    );
}

#[test]
fn versioned_founding_never_accepts_an_import() {
    let store = MockHost::default();
    let genesis = Genesis {
        validators: vec![member(1)],
        member_cap: 8,
        queries: QueryPolicy::Signed,
    };
    Valset::init(
        &store.exec(env(Origin::Root)),
        &abi::encode(&(genesis, initial())),
    )
    .unwrap();
    assert_eq!(
        ask(&store, Query::ProtocolStart),
        Reply::ProtocolStart(Some(Start::Created(initial())))
    );
    assert!(vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).is_err());
}

#[test]
fn a_wrong_ledger_future_history_or_invalid_epoch_does_not_consume_the_start() {
    let store = found(&[1], 8).unwrap();
    let mut wrong = import();
    wrong.network.clear();
    let mut future = import();
    future.history.layout = Some(4);
    let mut invalid = import();
    invalid.founding.epoch_length = 0;
    for proposal in [wrong, future, invalid] {
        assert!(vote_at(&store, 3, Motion::ImportProtocol(Box::new(proposal))).is_err());
    }
    vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).unwrap();
}

fn waiting(
    store: &MockHost,
    height: u64,
    after: Option<Vec<u8>>,
) -> crate::PageResponse<Open<Waiting>> {
    let mut at = env(Origin::Root);
    at.height = height;
    let page = PageRequest {
        after,
        limit: Some(1),
    };
    let query = Query::Waiting { page };
    let Reply::Waiting { page, .. } = Valset::query(&store.query(at), query).unwrap() else {
        panic!()
    };
    page
}

#[test]
fn closed_upgrades_leave_the_cursor_on_the_next_examined_vote() {
    let store = founded();
    let start = Op::Vote(Motion::ImportProtocol(Box::new(import())));
    run(&store, 1, start.clone()).unwrap();
    run(&store, 2, start).unwrap();
    let change = |version, from| {
        Motion::UpgradeVouched(Upgrade {
            previous: Activation {
                version: 2,
                from: 5,
            },
            next: Activation { version, from },
        })
    };
    let later = change(4, 13);
    vote_at(&store, 5, change(3, 9)).unwrap();
    votes_at(&store, 2, 5, later.clone()).unwrap();
    let first = waiting(&store, 8, None);
    assert!(first.items.is_empty());
    let second = waiting(&store, 8, Some(first.next.unwrap()));
    let row = second.items[0].read().unwrap();
    assert_eq!(row.motion, Open::of(&later));
    let mut at = env(Origin::Signed(key(2)));
    at.height = 6;
    store
        .attempt(|| Valset::execute(&store.exec(at), Op::Vote(change(3, 9))))
        .unwrap();
    assert!(waiting(&store, 6, None).items.is_empty());
}

#[test]
fn a_kept_answer_tells_its_own_kinds_in_a_motions_bytes_and_no_kind_added_since() {
    let every = [
        Motion::Promote { key: key(1) },
        Motion::Demote { key: key(1) },
        Motion::Remove { key: key(1) },
        Motion::Door { open: true },
        schedule(5),
        Motion::Queries {
            policy: QueryPolicy::Open,
        },
        Motion::ImportProtocol(Box::new(import())),
        Motion::Upgrade(Upgrade {
            previous: Activation {
                version: 2,
                from: 5,
            },
            next: Activation {
                version: 3,
                from: 9,
            },
        }),
        Motion::Core(core(2)),
        Motion::Web {
            archive: binary(1).blob,
        },
    ];
    let told = |pending: Option<Pending>| pending.map(|pending| abi::encode(&pending.motion));
    for (tag, motion) in every.iter().enumerate() {
        let record = abi::encode(motion);
        assert_eq!(usize::from(record[0]), tag);
        let first = (tag < 6).then(|| record.clone());
        assert_eq!(told(rules::motions(&record, Vec::new())), first);
        assert_eq!(told(rules::ballots(&record, Vec::new())), Some(record));
    }
    let later = abi::encode(&Motion::Setting(Setting::Limits(None)));
    assert_eq!(usize::from(later[0]), every.len());
    assert_eq!(told(rules::ballots(&later, Vec::new())), None);
}

#[test]
fn waiting_tells_every_motion_in_its_own_bytes_and_the_typed_pages_keep_to_their_kinds() {
    let store = founded();
    let import = Motion::ImportProtocol(Box::new(import()));
    let door = Motion::Door { open: true };
    run(&store, 1, Op::Vote(import.clone())).unwrap();
    run(&store, 1, Op::Vote(door.clone())).unwrap();
    let page = PageRequest::first(8);
    let query = Query::Waiting { page: page.clone() };
    let Reply::Waiting { needed, page: all } = ask(&store, query) else {
        panic!()
    };
    let rows = all.items.iter().map(|row| row.read().unwrap());
    let mut told: Vec<_> = rows
        .map(|row| (row.motion.read().unwrap(), row.voters))
        .collect();
    told.sort_by_key(|(motion, _)| abi::encode(motion));
    assert_eq!(needed, 2);
    assert_eq!(told, [(door, vec![key(1)]), (import, vec![key(1)])]);
    let counted = |query| match ask(&store, query) {
        Reply::Motions { page, .. } => page.items.len(),
        other => panic!("{other:?}"),
    };
    assert_eq!(counted(Query::Motions { page: page.clone() }), 1);
    assert_eq!(counted(Query::Ballots { page }), 2);
}

fn binary(n: u8) -> Binary {
    Binary {
        blob: abi::BlobId::Sha256([n; 32]),
        len: 3,
    }
}

fn core(version: u64) -> Core {
    Core {
        version,
        platforms: vec![Platform {
            name: "linux-x86_64".into(),
            node: binary(1),
            halo: binary(2),
        }],
    }
}

#[test]
fn the_vote_adopts_held_binaries_for_the_latest_protocol_version_only() {
    let store = found(&[1], 8).unwrap();
    assert!(vote_at(&store, 3, Motion::Core(core(2))).is_err());
    vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).unwrap();
    assert!(vote_at(&store, 4, Motion::Core(core(2))).is_err());
    holds(&store, &[1, 2]);
    assert!(vote_at(&store, 4, Motion::Core(core(3))).is_err());
    vote_at(&store, 4, Motion::Core(core(2))).unwrap();
    let adopted = ask(&store, Query::Core { version: 2 });
    assert_eq!(adopted, Reply::Core(Some(core(2))));
    assert_eq!(ask(&store, Query::Core { version: 3 }), Reply::Core(None));
}

#[test]
fn the_binaries_the_vote_chose_are_announced_by_whichever_vote_chose_them() {
    let store = found(&[1], 8).unwrap();
    vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).unwrap();
    holds(&store, &[1, 2, 4]);
    votes_heard(&store, 1, 4, Motion::Core(core(2))).unwrap();
    let chosen = |core| ("valset/core".to_owned(), Adopted::Core(core));
    assert_eq!(announced(&store), [chosen(core(2))]);
    votes_heard(&store, 1, 6, update(&store, 4)).unwrap();
    let mut updated = core(2);
    updated.platforms[0].node = binary(4);
    assert_eq!(announced(&store), [chosen(updated)]);
}

#[test]
fn the_version_in_force_at_a_block_follows_every_enacted_upgrade() {
    let at = |store: &MockHost, height| match ask(store, Query::ProtocolAt { height }) {
        Reply::ProtocolAt(active) => {
            let settings = whole::runs_by(&whole::now(store), Some(height));
            assert_eq!(settings.protocol, active);
            active.map(|active| (active.version, active.from))
        }
        other => panic!("{other:?}"),
    };
    let store = found(&[1], 8).unwrap();
    assert_eq!(at(&store, 9), None);
    vote_at(&store, 3, Motion::ImportProtocol(Box::new(import()))).unwrap();
    assert_eq!([at(&store, 4), at(&store, 5)], [None, Some((2, 5))]);
    let mut previous = Activation {
        version: 2,
        from: 5,
    };
    for (voted, version, from) in [(5, 3, 9), (9, 5, 13)] {
        let next = Activation { version, from };
        vote_at(
            &store,
            voted,
            Motion::UpgradeVouched(Upgrade { previous, next }),
        )
        .unwrap();
        previous = next;
    }
    let versions = [4, 5, 8, 9, 12, 13, 99].map(|height| at(&store, height).map(|at| at.0));
    let expected = [None, Some(2), Some(2), Some(3), Some(3), Some(5), Some(5)];
    assert_eq!(versions, expected);
}

fn holds(store: &MockHost, blobs: &[u8]) {
    for n in blobs {
        let blob = abi::Blob {
            kind: "core".into(),
            body: vec![*n; 3],
        };
        store.borrow_mut().blobs.insert(binary(*n).blob, blob);
    }
}

fn update(store: &MockHost, n: u8) -> Motion {
    let Reply::Decisions(previous) = ask(store, Query::Decisions) else {
        panic!()
    };
    let mut platforms = core(2).platforms;
    platforms[0].node = binary(n);
    Motion::CoreUpdate(Open::of(&CoreUpdate {
        previous,
        platforms,
        source: Later(None),
    }))
}

fn begins(store: &MockHost, voters: &[u8], height: u64, version: u64) -> Upgrade {
    let Reply::ProtocolAt(Some(previous)) = ask(store, Query::ProtocolAt { height }) else {
        panic!()
    };
    let from = after_opening(height, 4).unwrap();
    let next = Activation { version, from };
    let upgrade = Upgrade { previous, next };
    for voter in voters {
        votes_at(store, *voter, height, Motion::UpgradeVouched(upgrade)).unwrap();
    }
    upgrade
}

fn says(store: &MockHost, member: u8, height: u64, core: u8, protocol: u64) {
    use abi::carrier::{Act, valset};
    let mut at = env(Origin::Signed(key(member)));
    at.height = height;
    let runs = crate::Runs {
        commit: None,
        core: Some(binary(core).blob),
        protocol,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(false),
        caught_up: Later(None),
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
    };
    let act = Act::Valset(valset::Act::Runs(crate::Open::of(&runs)));
    store
        .attempt(|| Valset::carrier(&store.exec(at), act))
        .unwrap();
}

fn adopted(store: &MockHost, version: u64) -> Option<abi::BlobId> {
    let Reply::Core(core) = ask(store, Query::Core { version }) else {
        panic!()
    };
    core.map(|core| core.platforms[0].node.blob)
}

fn upgrades(store: &MockHost) -> Vec<Adoption> {
    let page = PageRequest::default();
    let Reply::Upgrades(page) = ask(store, Query::Upgrades { page }) else {
        panic!()
    };
    page.items
}

fn updated_by_three() -> MockHost {
    let store = found(&[1, 2, 3], 8).unwrap();
    holds(&store, &[1, 2, 4]);
    let start = Motion::ImportProtocol(Box::new(import()));
    for voter in [1, 2, 3] {
        votes_at(&store, voter, 3, start.clone()).unwrap();
    }
    assert!(
        vote_at(&store, 4, update(&store, 1)).is_err(),
        "the first is not active"
    );
    for voter in [1, 2, 3] {
        assert_eq!(adopted(&store, 2), None, "voter {voter} is still to vote");
        votes_at(&store, voter, 6, update(&store, 1)).unwrap();
    }
    assert_eq!(adopted(&store, 2), Some(binary(1).blob));
    store
}

#[test]
fn one_vote_moves_the_core_and_a_second_begins_its_version_with_that_core() {
    let store = updated_by_three();
    for member in [1, 2, 3] {
        says(&store, member, 7, 1, 5);
    }
    assert!(upgrades(&store).is_empty(), "nobody voted to begin it");
    let upgrade = begins(&store, &[1, 2, 3], 10, 5);
    assert_eq!(upgrades(&store), [Adoption { at: 10, upgrade }]);
    assert_eq!(adopted(&store, 5), Some(binary(1).blob));
    assert!(
        vote_at(&store, 11, update(&store, 4)).is_err(),
        "5 is not active"
    );
}

fn updated_by_four_past(open: impl Fn(&MockHost) -> Motion) -> (MockHost, Motion) {
    let store = found(&[1, 2, 3, 4], 8).unwrap();
    holds(&store, &[1, 2, 4]);
    let start = Motion::ImportProtocol(Box::new(import()));
    for voter in [1, 2, 3] {
        votes_at(&store, voter, 3, start.clone()).unwrap();
    }
    let open = open(&store);
    let passes = update(&store, 4);
    for voter in [1, 2] {
        votes_at(&store, voter, 6, open.clone()).unwrap();
        votes_at(&store, voter, 6, passes.clone()).unwrap();
    }
    assert!(!waiting(&store, 6, None).items.is_empty());
    votes_at(&store, 3, 6, passes).unwrap();
    assert!(waiting(&store, 6, None).items.is_empty());
    assert_eq!(adopted(&store, 2), Some(binary(4).blob));
    (store, open)
}

#[test]
fn a_core_vote_left_open_never_passes_after_a_later_decision() {
    let (store, old) = updated_by_four_past(|store| update(store, 1));
    assert!(votes_at(&store, 3, 6, old.clone()).is_err());
    for member in [1, 2, 3, 4] {
        says(&store, member, 7, 4, 5);
    }
    let begun = begins(&store, &[1, 2, 3], 7, 5).next;
    assert_eq!(ask(&store, Query::Decisions), Reply::Decisions(2));
    assert!(votes_at(&store, 3, begun.from, old).is_err());
    assert_eq!(adopted(&store, 5), Some(binary(4).blob));
    votes_at(&store, 3, begun.from, update(&store, 1)).unwrap();
}

#[test]
fn binaries_voted_for_a_version_never_undo_the_core_update_that_passed_since() {
    let (store, old) = updated_by_four_past(|_| Motion::Core(core(2)));
    assert!(votes_at(&store, 3, 6, old).is_err());
    assert_eq!(adopted(&store, 2), Some(binary(4).blob));
}

#[test]
fn a_version_the_voted_core_does_not_execute_begins_with_no_core() {
    let store = updated_by_three();
    says(&store, 1, 7, 4, 5);
    says(&store, 2, 7, 1, 2);
    begins(&store, &[1, 2, 3], 8, 5);
    assert_eq!(adopted(&store, 5), None);
    assert_eq!(adopted(&store, 2), Some(binary(1).blob));
}

#[test]
fn a_core_update_with_a_field_added_since_passes_and_is_told_in_its_own_bytes() {
    let store = found(&[1, 2, 3], 8).unwrap();
    holds(&store, &[1, 2]);
    let start = Motion::ImportProtocol(Box::new(import()));
    for voter in [1, 2, 3] {
        votes_at(&store, voter, 3, start.clone()).unwrap();
    }
    let Motion::CoreUpdate(known) = update(&store, 1) else {
        panic!()
    };
    let added = abi::encode(&"a field no build here knows".to_owned());
    let grown = Motion::CoreUpdate(Open::carried([known.bytes(), &added].concat()));
    for voter in [1, 2] {
        votes_at(&store, voter, 6, grown.clone()).unwrap();
    }
    let told = waiting(&store, 6, None).items[0].read().unwrap().motion;
    assert_eq!(told.bytes(), abi::encode(&grown));
    votes_at(&store, 3, 6, grown).unwrap();
    assert_eq!(adopted(&store, 2), Some(binary(1).blob));
    let cut = Motion::CoreUpdate(Open::carried(vec![1]));
    assert!(votes_at(&store, 1, 7, cut).is_err());
}
