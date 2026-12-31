//! A first offer and a signature on a wait each need an answer from the kernel.
use abi::kernel::programs::{Ask, Read, Reply as Told};
use abi::version::Version;
use validators_role::mock::Network;

use super::landed::{
    all_landed, kernel_reads, landed, next_landing, no, runs, tell, unlanded, waiting, wanted,
};
use super::preparations::sign_at;
use super::since::upgrading;
use super::*;
use crate::Step;

fn waits(names: &[String]) -> Ask {
    Ask::Landed {
        refused: vec![],
        roles: vec![],
        waits: names.to_vec(),
    }
}

fn a_vote(due: u64, count: u8, alone: usize) -> (MockHost, Vec<String>, Vec<BlobId>) {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let names: Vec<_> = (0..count)
        .map(|i| format!("assembly/component-{i:03}"))
        .collect();
    let codes: Vec<_> = (0..count)
        .map(|i| readable(&store, &blobs, &module("example", &[i])))
        .collect();
    let changes = names.iter().enumerate().map(|(i, id)| {
        let others = names.iter().filter(|other| *other != id);
        let after = if i < alone {
            vec![]
        } else {
            others.cloned().collect()
        };
        Step {
            change: Change::Set(entry(id, codes[i])),
            expected: None,
            after,
        }
    });
    let op = Op::ScheduleTogether {
        blocks: due - 1,
        changes: changes.collect(),
    };
    Programs::execute(&store.exec(authority(1)), op).unwrap();
    assert!(
        abi::decode::<Vec<String>>(&store.take_output())
            .unwrap()
            .is_empty()
    );
    (store, names, codes)
}

fn all_run(store: &MockHost, height: u64, names: &[String], codes: &[BlobId]) {
    let query = store.query(env(height, Origin::Root));
    let asked = Query::Scheduled {
        page: PageRequest::every(),
    };
    let Reply::Scheduled(left) = Programs::query(&query, asked).unwrap() else {
        panic!()
    };
    assert!(left.items.is_empty());
    assert!(unlanded(store, height).is_empty());
    for (id, code) in names.iter().zip(codes) {
        assert_eq!(runs(store, height, id), Some(*code));
    }
    assert_eq!(next_landing(store, height + 1), None);
}

#[test]
fn a_hundred_changes_that_each_need_all_the_others_land_on_the_last_signature() {
    let (store, names, codes) = a_vote(10, 100, 0);
    assert_eq!(
        kernel_reads(&store, 10, Read::AsOne(10)),
        Told::AsOne(vec![names.clone()])
    );
    tell(&store, 10, waits(&names));
    let mut height = 10;
    for code in &codes[..codes.len() - 1] {
        sign_at(&store, height, VALIDATOR, *code).unwrap();
        height += 1;
        assert_eq!(next_landing(&store, height), Some(height));
        tell(&store, height, waits(&names));
        assert_eq!(next_landing(&store, height + 1), None);
    }
    sign_at(&store, height, VALIDATOR, *codes.last().unwrap()).unwrap();
    assert_eq!(next_landing(&store, height + 1), Some(height + 1));
    assert_eq!(next_landing(&store, height + 2), Some(height + 2));
    tell(&store, height + 2, all_landed());
    all_run(&store, height + 2, &names, &codes);
}

#[test]
fn four_prepared_separately_are_still_due_until_heard_then_the_other_fifty_four_can_land() {
    let (store, names, codes) = a_vote(483, 58, 4);
    for i in 0..4 {
        tell(&store, 483 + i as u64, waits(&names[..=i]));
    }
    assert_eq!(next_landing(&store, 487), None);
    for (block, code) in [704, 706, 708, 711].into_iter().zip(&codes) {
        sign_at(&store, block - 1, VALIDATOR, *code).unwrap();
        assert_eq!(next_landing(&store, block), Some(block));
    }
    for code in &codes[4..] {
        sign_at(&store, 712, VALIDATOR, *code).unwrap();
    }
    Programs::execute(&store.exec(authority(712)), Op::Fold).unwrap();
    assert_eq!(runs(&store, 712, &names[0]), None);
    assert_eq!(next_landing(&store, 713), Some(713));
    tell(&store, 713, all_landed());
    assert_eq!(next_landing(&store, 714), Some(714));
    assert_eq!(
        kernel_reads(&store, 714, Read::AsOne(714)),
        Told::AsOne(vec![names[4..].to_vec()])
    );
    tell(&store, 714, all_landed());
    all_run(&store, 714, &names, &codes);
}

#[test]
fn only_a_new_signature_on_a_wait_asks_for_an_outcome() {
    let (store, code) = founded();
    Network::of([5, 6, 7, 8].map(|key| vec![key; 32])).sits_in(&store);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    sign_at(&store, 5, VALIDATOR, code).unwrap();
    assert_eq!(next_landing(&store, 6), Some(10));
    tell(&store, 10, waiting("boot"));
    sign_at(&store, 10, VALIDATOR, code).unwrap();
    assert_eq!(next_landing(&store, 11), None);
    sign_at(&store, 11, 6, code).unwrap();
    assert_eq!(next_landing(&store, 12), Some(12));
    tell(&store, 12, waiting("boot"));
    sign_at(&store, 12, 6, code).unwrap();
    assert_eq!(next_landing(&store, 13), None);
    sign_at(&store, 13, 7, code).unwrap();
    assert_eq!(next_landing(&store, 14), Some(14));
    Programs::execute(&store.exec(authority(14)), Op::Fold).unwrap();
    assert_eq!(next_landing(&store, 15), Some(15));
    tell(&store, 15, all_landed());
    assert_eq!(runs(&store, 15, "boot"), Some(code));
    assert_eq!(next_landing(&store, 16), None);
}

#[test]
fn an_unanswered_protocol_question_does_not_make_a_missed_change_land() {
    let (store, code) = founded();
    upgrading(&store, Version::AsOne as u64);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    store
        .borrow_mut()
        .siblings
        .remove(&MockHost::role(abi::role::VALIDATORS));
    let fold = || Programs::execute(&store.exec(authority(11)), Op::Fold);
    assert!(store.attempt(fold).is_err());
    upgrading(&store, Version::AsOne as u64);
    assert_eq!(next_landing(&store, 12), Some(12));
    assert_ne!(runs(&store, 12, "boot"), Some(code));
    tell(&store, 12, all_landed());
    assert_eq!(runs(&store, 12, "boot"), Some(code));
}

#[test]
fn a_fold_takes_only_the_changes_from_before_the_kernel_began_to_tell() {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let [old, new] = [1, 2].map(|i| readable(&store, &blobs, &module("example", &[i])));
    schedule(&store, 8, Change::Set(entry("boot", old))).unwrap();
    schedule(&store, 9, Change::Set(entry("boot", new))).unwrap();
    schedule(&store, 10, Change::RemoveHook("boot".into())).unwrap();
    assert_eq!(next_landing(&store, 11), Some(11));
    assert_eq!(runs(&store, 11, "boot"), Some(old));
    assert_eq!(wanted(&store, 11, "boot"), Some(new));
    Programs::execute(&store.exec(authority(11)), Op::Fold).unwrap();
    assert_eq!(runs(&store, 11, "boot"), Some(old));
    assert_eq!(next_landing(&store, 12), Some(12));
    tell(&store, 12, all_landed());
    tell(&store, 12, all_landed());
    tell(&store, 11, all_landed());
    assert_eq!(runs(&store, 12, "boot"), Some(new));
    assert_eq!(hooks(&store, 12), ["boot"]);
    assert_eq!(landed(&store, 12).len(), 2);
    assert_eq!(next_landing(&store, 13), Some(13));
    tell(
        &store,
        13,
        Ask::Landed {
            refused: vec![("boot".into(), no("refused"))],
            roles: vec![],
            waits: vec![],
        },
    );
    assert_eq!(hooks(&store, 13), ["boot"]);
    assert_eq!(unlanded(&store, 13).len(), 1);
    assert_eq!(next_landing(&store, 14), None);
}
