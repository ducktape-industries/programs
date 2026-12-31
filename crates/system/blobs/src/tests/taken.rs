//! `Taken` ends so many claims as it lands and as many in each run of blobs' own after that, so a list of
//! any length and a blob in any number of bundles end with nobody sending more, and what its putter put
//! since stays.
use super::putters::{as_account, held_beside_a_crowd, put_as, recorded_before_the_index};
use super::*;
use crate::taken::{CLAIMS_A_RUN, ENTRIES_A_RUN};
use ::program::{ProgramId, Roles, Work};
use scheduler_role::When;

const LONG: usize = 2 * CLAIMS_A_RUN + 3;

fn kept_by_files(host: &MockHost, count: usize) -> Vec<Entry> {
    let files = host.exec(MockHost::env(MockHost::role("files")));
    (0..count)
        .map(|n| {
            let body = format!("file {n}").into_bytes();
            files
                .blob_put(HashKind::Sha256, "chunk", body.clone())
                .unwrap();
            entry("chunk", &body)
        })
        .collect()
}

fn ids(blobs: &[Entry]) -> Vec<BlobId> {
    blobs.iter().map(|entry| entry.id).collect()
}

fn named(host: &MockHost, n: u64) -> usize {
    bundle(host, n).map_or(0, |put| put.blobs.len())
}

/// Runs what blobs booked for itself, as its turn comes, and says whether there was any.
fn has_run_again(host: &MockHost) -> bool {
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    let emitted = host.take_emissions();
    let Some(booked) = emitted.iter().rfind(|sent| sent.target == scheduler) else {
        return false;
    };
    let scheduler_role::Op::Book {
        when,
        target,
        payload,
        ..
    } = abi::decode(&booked.payload).unwrap()
    else {
        panic!("blobs books its own runs and takes none back");
    };
    assert_eq!((when, target), (When::InTurn, ProgramId::from(PROGRAM)));
    let op: Op = abi::decode(&payload).unwrap();
    let own = at(20).from_program(PROGRAM, None);
    host.attempt(|| Blobs::execute(&host.exec(own), op))
        .unwrap();
    true
}

fn taken_rows(host: &MockHost) -> usize {
    let host = host.borrow();
    let rows = host.state.keys();
    rows.filter(|key| key.starts_with(b"taken")).count()
}

#[test]
fn a_long_list_ends_a_part_as_it_lands_and_a_part_each_run_after() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, LONG);
    let n = put(&host, blobs.clone()).unwrap();
    receipt(&host, 1, n).unwrap();
    host.borrow_mut().work = Work::default();
    assert_eq!(
        taken(&host, at(10), ids(&blobs)),
        CLAIMS_A_RUN as u64,
        "it answers what it ended as it landed"
    );
    assert_eq!(host.borrow().work.scanned, CLAIMS_A_RUN as u64);
    assert_eq!(named(&host, n), LONG - CLAIMS_A_RUN);
    assert!(has_run_again(&host));
    assert_eq!(named(&host, n), LONG - 2 * CLAIMS_A_RUN);
    assert!(has_run_again(&host));
    assert_eq!(bundle(&host, n), None);
    assert!(!has_run_again(&host), "nothing is left to end");
    assert_eq!(taken_rows(&host), 0);
    let files = host.exec(MockHost::env(MockHost::role("files")));
    assert!(blobs.iter().all(|blob| files.blob_stat(blob.id).is_some()));
}

#[test]
fn a_later_run_leaves_what_its_putter_put_since() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, LONG);
    let first = put(&host, blobs.clone()).unwrap();
    taken(&host, at(10), ids(&blobs));
    let again = put(&host, blobs.clone()).unwrap();
    while has_run_again(&host) {}
    assert_eq!(bundle(&host, first), None);
    assert_eq!(named(&host, again), LONG, "another upload of the same");
}

#[test]
fn a_later_run_keeps_what_no_program_holds() {
    let host = host(&[1]);
    let uploaded: Vec<Entry> = (0..LONG)
        .map(|n| entry("chunk", format!("uploaded {n}").as_bytes()))
        .collect();
    let n = put(&host, uploaded.clone()).unwrap();
    assert_eq!(taken(&host, at(10), ids(&uploaded)), 0);
    while has_run_again(&host) {}
    assert_eq!(named(&host, n), LONG);
    assert_eq!(taken_rows(&host), 0);
}

#[test]
fn a_long_list_sent_while_another_is_under_way_ends_after_it() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, LONG);
    let one = put(&host, blobs.clone()).unwrap();
    let other = put_as(&host, 2, blobs.clone());
    taken(&host, at(10), ids(&blobs));
    taken(&host, as_account(2, 10), ids(&blobs));
    let mut runs = 0;
    while has_run_again(&host) {
        runs += 1;
    }
    assert_eq!(runs, 4, "two of each");
    assert_eq!((bundle(&host, one), bundle(&host, other)), (None, None));
}

#[test]
fn a_blob_in_more_bundles_than_a_run_ends_gets_on_and_lets_the_next_list_by() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, LONG);
    let one = blobs[0].clone();
    let many: Vec<u64> = (0..LONG)
        .map(|_| put(&host, vec![one.clone()]).unwrap())
        .collect();
    let of_another = put_as(&host, 2, blobs.clone());
    let left = || many.iter().filter(|n| bundle(&host, **n).is_some()).count();
    assert_eq!(taken(&host, at(10), vec![one.id]), 0, "it isn't through");
    assert_eq!(left(), LONG - CLAIMS_A_RUN);
    taken(&host, as_account(2, 10), ids(&blobs));
    assert!(has_run_again(&host));
    assert_eq!(left(), LONG - 2 * CLAIMS_A_RUN);
    assert!(has_run_again(&host));
    assert_eq!(left(), 0);
    while has_run_again(&host) {}
    assert_eq!(bundle(&host, of_another), None);
    assert_eq!(taken_rows(&host), 0);
}

#[test]
fn a_run_takes_up_no_bundle_more_once_it_writes_a_large_one_again() {
    let host = host(&[1]);
    let one = kept_by_files(&host, 1);
    let rest: Vec<Entry> = (0..ENTRIES_A_RUN)
        .map(|n| entry("pack", &n.to_be_bytes()))
        .collect();
    let large = [one.clone(), rest.clone()].concat();
    let first = put(&host, large.clone()).unwrap();
    let second = put(&host, large.clone()).unwrap();
    assert_eq!(taken(&host, at(10), ids(&one)), 0);
    assert_eq!(named(&host, first), rest.len());
    assert_eq!(named(&host, second), large.len());
    assert!(has_run_again(&host));
    assert_eq!(named(&host, second), rest.len());
    assert!(!has_run_again(&host));
}

#[test]
fn a_list_waits_for_the_older_bundles_to_be_indexed() {
    let (host, shared, own) = held_beside_a_crowd();
    recorded_before_the_index(&host);
    assert_eq!(taken(&host, at(10), vec![shared.id]), 0);
    assert!(bundle(&host, own).is_some());
    while has_run_again(&host) {}
    assert_eq!(bundle(&host, own), None);
    assert_eq!(taken_rows(&host), 0);
}

#[test]
fn a_blob_listed_many_times_is_one() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, 1);
    let n = put(&host, blobs.clone()).unwrap();
    let listed = vec![blobs[0].id; LONG];
    assert_eq!(taken(&host, at(10), listed), 1);
    assert_eq!(bundle(&host, n), None);
    assert!(!has_run_again(&host));
}

#[test]
fn a_network_that_runs_nothing_later_ends_a_long_list_as_it_lands() {
    let host = host(&[1]);
    let blobs = kept_by_files(&host, LONG);
    let n = put(&host, blobs.clone()).unwrap();
    let no_scheduler: Roles = (MockHost::roles().iter())
        .filter(|(role, _)| *role != abi::role::SCHEDULER)
        .map(|(role, by)| (role.to_owned(), by.clone()))
        .collect();
    let env = Env {
        roles: no_scheduler,
        ..at(10)
    };
    assert_eq!(taken(&host, env, ids(&blobs)), LONG as u64);
    assert_eq!(bundle(&host, n), None);
}

#[test]
fn a_long_list_goes_on_while_the_oldest_holdings_are_being_indexed() {
    let host = host(&[1]);
    let many = kept_by_files(&host, 180);
    let n = put(&host, many.clone()).unwrap();
    receipt(&host, 1, n).unwrap();
    let ctx = host.exec(at(8));
    moves::begin_again(&ctx, crate::upgrade::MOVES, "oldest holding by blob");
    taken(&host, at(10), ids(&many[..LONG]));
    assert!(has_run_again(&host));
    assert!(!crate::holders::WHOLE.whole(&ctx).unwrap());
    assert_eq!(named(&host, n), many.len() - 2 * CLAIMS_A_RUN);
    while has_run_again(&host) {}
    assert!(crate::holders::WHOLE.whole(&ctx).unwrap());
    for (i, blob) in many.iter().enumerate() {
        assert_eq!(held(&host, blob.id).is_some(), i >= LONG);
    }
}
