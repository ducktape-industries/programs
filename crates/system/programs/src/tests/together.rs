// Several changes in one op, as one vote brings a whole network up to date: what it costs of the codes
// it changes, and what it refuses whole.

use ::program::crosspond::{SECTION, Spoken};
use ::program::{Error, section};
use abi::version::Version;

use super::landed::{all_landed, runs, tell};
use super::since::upgrading;
use super::*;
use crate::{Pending, Step};

const PROGRAMS_OF_A_NETWORK: usize = 60;
const NOW: u64 = 6;
const LANDS: u64 = NOW + 9;

fn name(program: usize) -> String {
    format!("acme/program-{program}")
}

fn role(program: usize) -> String {
    format!("role-{program}")
}

fn build(store: &MockHost, blobs: &MockHost, program: usize, build: u8) -> BlobId {
    let speaks: Spoken = vec![(role(program), vec![[1; 32]])];
    let mut code = module(SECTION, &abi::encode(&speaks));
    for other in ["ducktape.schema", "ducktape.tools", "ducktape.guide"] {
        code.extend_from_slice(&module(other, &[build])[MODULE.len()..]);
    }
    readable(store, blobs, &code)
}

fn set_together(store: &MockHost, now: u64, changes: Vec<Step>) -> Result<Vec<String>, Error> {
    let blocks = LANDS - now;
    let set = Op::ScheduleTogether { blocks, changes };
    Programs::execute(&store.exec(authority(now)), set)?;
    Ok(abi::decode(&store.borrow().output).unwrap())
}

fn waiting(store: &MockHost, height: u64) -> Vec<Pending> {
    let page = PageRequest::every();
    let asked = Query::Scheduled { page };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Scheduled(page) => page.items,
        other => panic!("{other:?}"),
    }
}

/// How often code is read as one walk of a new code does, as one op changes every program, and as those
/// changes land, a block each.
fn code_reads(programs: usize) -> [u64; 3] {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let reads = || store.borrow().work.blob_reads;
    for program in 0..programs {
        let code = build(&store, &blobs, program, 1);
        let fills = publish(&name(program), code, &[&role(program)]);
        schedule(&store, NOW - 1, fills).unwrap();
    }
    fold_to(&store, NOW - 1);
    let newer: Vec<BlobId> = (0..programs)
        .map(|program| build(&store, &blobs, program, 2))
        .collect();
    let changes = newer.iter().enumerate().map(|(program, code)| Step {
        change: Change::Set(entry(&name(program), *code)),
        expected: runs(&store, NOW, &name(program)),
        after: Vec::new(),
    });
    let changes: Vec<Step> = changes.collect();
    let before = reads();
    section::list(&store.query(env(NOW, Origin::Root)), newer[0]).unwrap();
    let walked = reads();
    let left_out = set_together(&store, NOW, changes).unwrap();
    let scheduled = reads();
    assert_eq!(left_out, Vec::<String>::new());
    assert_eq!(waiting(&store, NOW).len(), programs);
    let before_landing = reads();
    let last = LANDS + programs as u64 - 1;
    for height in LANDS..=last {
        tell(&store, height, all_landed());
        assert_eq!(waiting(&store, height).len() as u64, last - height);
    }
    let landed = reads() - before_landing;
    assert_eq!(runs(&store, last, &name(0)), Some(newer[0]));
    [walked - before, scheduled - walked, landed]
}

#[test]
fn one_op_that_changes_every_program_walks_each_new_code_once_and_so_does_its_landing() {
    let [walk, scheduled, landed] = code_reads(1);
    assert_eq!(scheduled, walk);
    assert_eq!(landed, walk);
    let programs = PROGRAMS_OF_A_NETWORK as u64;
    let [_, all_scheduled, all_landed] = code_reads(PROGRAMS_OF_A_NETWORK);
    assert_eq!(all_scheduled, programs * scheduled);
    assert_eq!(all_landed, programs * landed);
}

#[test]
fn changes_that_cannot_stand_beside_each_other_are_refused_whole_before_any_is_made() {
    let sets = |id: &str, code| Step {
        change: Change::Set(entry(id, code)),
        expected: None,
        after: Vec::new(),
    };
    let boot_becomes = |id: &str| Step {
        change: Change::Rename {
            from: "boot".into(),
            to: id.into(),
        },
        expected: Some(BlobId::Sha256([1; 32])),
        after: Vec::new(),
    };
    let (_, code) = founded();
    let pairs = [
        [sets("a-b/c", code), sets("a/b-c", code)],
        [sets("acme/new", code), boot_becomes("acme/new")],
        [boot_becomes("acme/new"), sets("acme/new", code)],
    ];
    for pair in pairs {
        for alone in &pair {
            let (store, _) = founded();
            let left_out = set_together(&store, 1, vec![alone.clone()]).unwrap();
            assert_eq!(left_out, Vec::<String>::new());
        }
        let (store, _) = founded();
        store.refused(|| set_together(&store, 1, pair.to_vec()));
    }
}
