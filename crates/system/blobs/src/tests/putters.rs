// Release reads only the sender's own bundles through their index by putter, and Index brings the
// bundles recorded before that index into it, a bounded page a frame.
use super::*;
use crate::rules::{CLAIMS, HELD, PUTTERS, putter_key};
use ::program::{Range, Work};

pub(super) fn as_account(account: u64, height: u64) -> Env {
    Env {
        sender: Some(::program::Principal::Account(account)),
        ..at(height)
    }
}

pub(super) fn put_as(host: &MockHost, account: u64, blobs: Vec<Entry>) -> u64 {
    host.attempt(|| Blobs::execute(&host.exec(as_account(account, 5)), Op::Put { blobs }))
        .unwrap();
    abi::decode(&host.take_output()).unwrap()
}

pub(super) fn recorded_before_the_index(host: &MockHost) {
    let noted: Vec<Vec<u8>> = [
        PUTTERS,
        CLAIMS,
        HELD,
        b"claims-indexed",
        crate::holders::HOLDERS,
        b"holders-noted",
        b"moves/",
    ]
    .into_iter()
    .flat_map(|table| host.query(at(6)).scan(Range::prefix(table)))
    .map(|row| row.key)
    .collect();
    host.attempt(|| {
        for row in &noted {
            host.exec(at(6)).delete(row.clone());
        }
        Ok::<(), Error>(())
    })
    .unwrap();
}

fn index(host: &MockHost, limit: u64) -> bool {
    host.attempt(|| Blobs::execute(&host.exec(at(20)), Op::Index { limit }))
        .unwrap();
    abi::decode(&host.take_output()).unwrap()
}

#[test]
fn release_reads_only_the_senders_bundles_however_many_others_put() {
    let host = host(&[1]);
    let others = 2 * RELEASE_PAGE;
    for n in 0..others {
        put_as(&host, 2, vec![entry("screenshot", &n.to_be_bytes())]);
    }
    let own = put_as(&host, 1, vec![entry("screenshot", b"OWN")]);
    let walked = release_page(&host, at(10), 0, u64::MAX, "screenshot");
    assert_eq!(
        walked,
        Released {
            released: 1,
            next: None,
        },
        "the other account's bundles cost the page nothing"
    );
    assert_eq!(bundle(&host, own), None);
    assert!(bundle(&host, 0).is_some(), "another account's bundle stays");
}

#[test]
fn release_pages_the_senders_bundles_and_names_its_own_next_bundle() {
    let host = host(&[1]);
    let mine: Vec<u64> = (0..RELEASE_PAGE + 1)
        .map(|n| {
            put_as(&host, 2, vec![entry("chunk", &(2 * n).to_be_bytes())]);
            put_as(&host, 1, vec![entry("other", &n.to_be_bytes())])
        })
        .collect();
    let first = release_page(&host, at(10), 0, u64::MAX, "screenshot");
    assert_eq!(
        first,
        Released {
            released: 0,
            next: Some(mine[RELEASE_PAGE as usize]),
        },
        "next is the sender's bundle past the page, not a number another account holds"
    );
}

#[test]
fn index_brings_older_bundles_into_release_a_page_at_a_time() {
    let host = host(&[1]);
    let older: Vec<u64> = (0..5u64)
        .map(|n| {
            put_as(&host, 2, vec![entry("chunk", &n.to_be_bytes())]);
            put_as(&host, 1, vec![entry("screenshot", &n.to_be_bytes())])
        })
        .collect();
    recorded_before_the_index(&host);
    assert_eq!(
        release(&host, at(10), 0, u64::MAX, "screenshot"),
        0,
        "a bundle the walk has not reached is not seen"
    );
    assert!(!index(&host, 4));
    assert_eq!(release(&host, at(11), 0, u64::MAX, "screenshot"), 2);
    assert!(!index(&host, 6));
    assert!(index(&host, 6), "the walk reaches the last bundle");
    assert!(
        index(&host, 6),
        "running it again after the end changes nothing"
    );
    assert_eq!(release(&host, at(12), 0, u64::MAX, "screenshot"), 3);
    for n in older {
        assert_eq!(bundle(&host, n), None);
    }
    assert!(bundle(&host, 0).is_some(), "another account's bundle stays");
}

#[test]
fn a_bundle_left_naming_nothing_leaves_its_putters_index() {
    let host = host(&[1]);
    let n = put_as(&host, 1, vec![entry("screenshot", b"ONE")]);
    assert_eq!(release(&host, at(10), n, n + 1, "screenshot"), 1);
    assert_eq!(bundle(&host, n), None);
    let unindexed = host
        .attempt(|| Ok::<bool, Error>(host.exec(at(11)).get(putter_key(1, n)).is_none()))
        .unwrap();
    assert!(unindexed);
}

#[test]
fn an_upgrade_indexes_the_bundles_recorded_before_the_index() {
    let host = host(&[1]);
    let first = put_as(&host, 1, vec![entry("output", b"FIRST")]);
    let second = put_as(&host, 2, vec![entry("output", b"SECOND")]);
    recorded_before_the_index(&host);
    let index = blobs_own_run(&host);
    assert!(index.is_ok(), "{index:?}");
    let ctx = host.exec(at(30));
    assert!(ctx.get(putter_key(1, first)).is_some());
    assert!(ctx.get(putter_key(2, second)).is_some());
}

#[test]
fn every_walk_blobs_makes_is_listed() {
    moves::listed(PROGRAM, crate::upgrade::MOVES);
}

fn blobs_own_run(host: &MockHost) -> Result<(), Error> {
    let own = at(20).from_program(PROGRAM, None);
    host.attempt(|| Blobs::execute(&host.exec(own), Op::Index { limit: 1 }))
}

const CROWD: u64 = 200;

pub(super) fn held_beside_a_crowd() -> (MockHost, Entry, u64) {
    let host = host(&[1]);
    let wasm = b"\0asm".to_vec();
    host.exec(at(4))
        .blob_put(HashKind::Sha256, "program", wasm.clone())
        .unwrap();
    let shared = entry("program", &wasm);
    for n in 0..CROWD {
        let never_held = entry("pack", &n.to_be_bytes());
        put_as(&host, 2, vec![shared.clone(), never_held]);
    }
    let own = put_as(&host, 1, vec![shared.clone()]);
    receipt(&host, 1, own).unwrap();
    (host, shared, own)
}

#[test]
fn a_blob_others_name_in_bundles_never_held_is_answered_by_one_row() {
    let (host, shared, own) = held_beside_a_crowd();
    host.borrow_mut().work = Work::default();
    assert_eq!(held(&host, shared.id).map(|held| held.bundle), Some(own));
    assert_eq!(host.borrow().work.scans, 0);
    let nobodys = entry("pack", &0u64.to_be_bytes());
    host.borrow_mut().work = Work::default();
    assert_eq!(held(&host, nobodys.id), None);
    assert_eq!(host.borrow().work.scanned, 0);
}

#[test]
fn taken_reads_only_the_senders_claims_however_many_others_name_the_blob() {
    let (host, shared, own) = held_beside_a_crowd();
    host.borrow_mut().work = Work::default();
    assert_eq!(taken(&host, at(10), vec![shared.id]), 1);
    assert!(host.borrow().work.scanned <= 2);
    assert_eq!(bundle(&host, own), None);
    assert_eq!(held(&host, shared.id), None, "no other bundle is held");
}

#[test]
fn a_blob_is_held_as_before_until_the_older_bundles_are_indexed() {
    let (host, shared, own) = held_beside_a_crowd();
    recorded_before_the_index(&host);
    assert_eq!(held(&host, shared.id).map(|held| held.bundle), Some(own));
    while !index(&host, 64) {}
    host.borrow_mut().work = Work::default();
    assert_eq!(held(&host, shared.id).map(|held| held.bundle), Some(own));
    assert_eq!(host.borrow().work.scanned, 1);
}

#[test]
fn a_blob_two_bundles_hold_stays_held_as_one_lets_it_go() {
    let host = host(&[1]);
    let pack = entry("pack", b"PACK");
    let first = put_as(&host, 1, vec![pack.clone()]);
    let second = put_as(&host, 2, vec![pack.clone()]);
    receipt(&host, 1, first).unwrap();
    receipt(&host, 1, second).unwrap();
    assert_eq!(held(&host, pack.id).map(|held| held.bundle), Some(first));
    assert_eq!(release(&host, at(10), 0, u64::MAX, "pack"), 1);
    assert_eq!(held(&host, pack.id).map(|held| held.bundle), Some(second));
}

#[test]
fn a_builds_chunks_take_no_scans_before_or_after_the_upload() {
    let host = host(&[1]);
    let chunks: Vec<_> = (0u64..819)
        .map(|n| entry("chunk", &n.to_be_bytes()))
        .collect();
    host.borrow_mut().work = Work::default();
    for chunk in &chunks {
        assert_eq!(held(&host, chunk.id), None);
    }
    assert_eq!(host.borrow().work.scans, 0);
    let n = put(&host, chunks.clone()).unwrap();
    receipt(&host, 1, n).unwrap();
    host.borrow_mut().work = Work::default();
    for chunk in &chunks {
        assert_eq!(held(&host, chunk.id).unwrap().bundle, n);
    }
    assert_eq!(host.borrow().work.scans, 0);
}

#[test]
fn the_first_bundle_is_oldest_even_if_it_is_receipted_last() {
    let host = host(&[1]);
    let shared = entry("pack", b"shared");
    let first = put(&host, vec![shared.clone(), shared.clone()]).unwrap();
    let second = put(&host, vec![shared.clone()]).unwrap();
    receipt(&host, 1, second).unwrap();
    receipt(&host, 1, first).unwrap();
    let last = put(&host, vec![shared.clone()]).unwrap();
    assert_eq!(held(&host, shared.id).unwrap().bundle, first);
    for n in [second, first] {
        assert_eq!(release(&host, at(10), n, n + 1, "pack"), 1);
    }
    assert_eq!(held(&host, shared.id).unwrap().bundle, last);
    assert_eq!(release(&host, at(10), last, last + 1, "pack"), 1);
    assert_eq!(held(&host, shared.id), None);
}

#[test]
fn uploads_and_releases_during_the_walk_are_in_the_answer_before_and_after_it() {
    let host = host(&[1]);
    let chunks: Vec<_> = (0u64..150)
        .map(|n| entry("chunk", &n.to_be_bytes()))
        .collect();
    let old = put(&host, chunks.clone()).unwrap();
    receipt(&host, 1, old).unwrap();
    let ctx = host.exec(at(8));
    moves::begin_again(&ctx, crate::upgrade::MOVES, "oldest holding by blob");
    blobs_own_run(&host).unwrap();
    assert!(!crate::holders::WHOLE.whole(&ctx).unwrap());
    let new = put(&host, chunks[..75].to_vec()).unwrap();
    for chunk in &chunks {
        assert_eq!(held(&host, chunk.id).unwrap().bundle, old);
    }
    assert_eq!(release(&host, at(10), old, old + 1, "chunk"), 150);
    blobs_own_run(&host).unwrap();
    assert!(crate::holders::WHOLE.whole(&ctx).unwrap());
    host.borrow_mut().work = Work::default();
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(
            held(&host, chunk.id).map(|h| h.bundle),
            (i < 75).then_some(new)
        );
    }
    assert_eq!(host.borrow().work.scans, 0);
}
