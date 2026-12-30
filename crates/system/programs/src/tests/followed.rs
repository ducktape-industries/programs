// Code on computers follows which code runs and who fills which role, so an answer names the rows it was
// read from and a landing writes one of them.
use abi::version::Version;
use conformance::{followed, heard_to_change};

use super::since::{UPGRADED, upgrading};
use super::*;

const HEIGHT: u64 = 6;

/// A network that holds the code of each program it runs.
fn held_and_founded() -> (MockHost, BlobId) {
    let store = MockHost::default();
    let blobs = blobs_role(&store);
    let code = readable(&store, &blobs, b"wasm");
    let mut founded = genesis(vec![entry("boot", code)], Vec::new(), Vec::new());
    for entry in &mut founded.programs {
        entry.code = code;
    }
    crate::rules::init(&store.exec(env(0, Origin::Root)), founded).unwrap();
    fold_to(&store, 1);
    (store, code)
}

#[test]
fn whoever_follows_what_runs_hears_a_landing() {
    const NEW: &str = "acme/bells";
    for query in [Query::Filled, Query::Roster, Query::Program(NEW.into())] {
        let (store, code) = held_and_founded();
        let asked = env(HEIGHT, Origin::Root);
        heard_to_change::<Programs>(&store, &asked, &query, || {
            schedule(&store, HEIGHT, publish(NEW, code, &["bells"])).unwrap();
            fold_to(&store, HEIGHT);
        });
    }
}

/// Which of several changes has its turn hangs on the protocol the validators run.
#[test]
fn it_is_followed_while_several_changes_are_due() {
    let (store, code) = held_and_founded();
    upgrading(&store, Version::Told as u64);
    for new in ["acme/bells", "acme/chimes"] {
        schedule(&store, UPGRADED, Change::Set(entry(new, code))).unwrap();
    }
    let (_, rows) = followed::<Programs>(&store, &env(UPGRADED, Origin::Root), &Query::Roster);
    let validators = MockHost::role(abi::role::VALIDATORS);
    assert!(rows.iter().any(|rows| rows.program == validators));
}
