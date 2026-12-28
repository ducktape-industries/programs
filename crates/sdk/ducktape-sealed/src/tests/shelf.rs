//! What a computer keeps opens for its own key, on its own network and account alone.
use std::path::Path;
use std::sync::mpsc;

use super::*;

const SEED: [u8; 32] = [7; 32];
const HERE: (&str, u64) = ("pond#aa", ADA);

fn open(home: &Path, (chain, account): (&str, u64), seed: &[u8; 32]) -> Shelf {
    let alone = || panic!("no other command runs");
    Shelf::open(home.join("ada.sealed"), chain.into(), account, seed, alone).unwrap()
}

#[test]
fn a_record_opens_again_for_the_same_key_network_and_account_alone() {
    let home = tempfile::tempdir().unwrap();
    let shelf = open(home.path(), HERE, &SEED);
    shelf.keep("room", b"first").unwrap();
    shelf.keep("room", b"second").unwrap();
    drop(shelf);
    let kept = open(home.path(), HERE, &SEED).kept("room").unwrap();
    assert_eq!(kept.unwrap(), b"second");
    let others = [
        (("lake#bb", ADA), SEED),
        (("pond#aa", BO), SEED),
        (HERE, [8; 32]),
    ];
    for (place, seed) in others {
        let kept = open(home.path(), place, &seed).kept("room").unwrap();
        assert_eq!(kept, None);
    }
}

#[test]
fn no_file_says_what_it_keeps_and_one_that_was_changed_does_not_open() {
    let home = tempfile::tempdir().unwrap();
    let shelf = open(home.path(), HERE, &SEED);
    shelf.keep("dm-1-2", b"the state of a room").unwrap();
    let files = std::fs::read_dir(home.path().join("ada.sealed")).unwrap();
    let files: Vec<_> = files.map(|file| file.unwrap().path()).collect();
    let record = files.iter().find(|file| !file.ends_with("lock")).unwrap();
    let name = record.file_name().unwrap().to_str().unwrap();
    assert!(!name.contains("dm"));
    let mut sealed = std::fs::read(record).unwrap();
    assert!(!sealed.windows(4).any(|bytes| bytes == b"room"));
    *sealed.last_mut().unwrap() ^= 1;
    std::fs::write(record, sealed).unwrap();
    assert!(shelf.kept("dm-1-2").is_err());
}

#[test]
fn a_second_command_waits_until_the_first_ends() {
    let home = tempfile::tempdir().unwrap();
    let first = open(home.path(), HERE, &SEED);
    let (told, waits) = mpsc::channel();
    let folder = home.path().join("ada.sealed");
    let second = std::thread::spawn(move || {
        let tells = move || told.send(()).unwrap();
        let shelf = Shelf::open(folder, HERE.0.into(), HERE.1, &SEED, tells).unwrap();
        shelf.kept("room").unwrap()
    });
    waits.recv().unwrap();
    first.keep("room", b"written by the first").unwrap();
    drop(first);
    assert_eq!(second.join().unwrap().unwrap(), b"written by the first");
}

#[test]
fn a_command_that_ended_holds_nothing_though_its_file_is_still_looked_at() {
    let home = tempfile::tempdir().unwrap();
    let first = open(home.path(), HERE, &SEED);
    let looked_at = first.held.try_clone().unwrap();
    drop(first);
    open(home.path(), HERE, &SEED);
    drop(looked_at);
}
