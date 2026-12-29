// Where the sections of each running program's code lie is kept, so a reader who asks what the
// programs carry walks no code. What a code says that changes are judged by is kept while it runs or
// waits to.

use std::collections::BTreeSet;

use super::protocols::{BELLS, asking};
use super::*;
use crate::laid::{ALL_DECLARED, ALL_LAID, DECLARES, LAID};
use crate::{CodeSection, Section, SectionLayout};

const VIEW: &str = "ducktape.view";
const TOOLS: &str = "ducktape.tools";

fn answered(store: &MockHost, height: u64, query: Query) -> (Reply, u64) {
    let read = || store.borrow().work.blob_reads;
    let before = read();
    let reply = Programs::query(&store.query(env(height, Origin::Root)), query).unwrap();
    (reply, read() - before)
}

fn sections(store: &MockHost, height: u64) -> (Vec<(String, Vec<String>)>, u64) {
    let page = PageRequest::every();
    let (reply, read) = answered(store, height, Query::Sections { page });
    let Reply::Sections(page) = reply else {
        panic!("Sections answers Sections")
    };
    let named = |sections: Vec<CodeSection>| sections.into_iter().map(|lies| lies.name).collect();
    let laid = page.items.into_iter().filter_map(|one| match one.layout {
        SectionLayout::Module(sections) => Some((one.program, named(sections))),
        _ => None,
    });
    (laid.collect(), read)
}

fn carried(store: &MockHost, height: u64, program: &str, section: &str) -> (Section, u64) {
    let asked = Query::CarriedBy {
        program: program.into(),
        sections: vec![section.into()],
    };
    let (reply, read) = answered(store, height, asked);
    let Reply::CarriedBy(Some(sections)) = reply else {
        panic!("{program} runs")
    };
    (sections.into_iter().next().unwrap(), read)
}

fn lands(store: &MockHost, height: u64, change: Change) {
    schedule(store, height, change).unwrap();
    fold_to(store, height);
}

fn lies(program: &str, sections: &[&str]) -> (String, Vec<String>) {
    let sections = sections.iter().map(|name| name.to_string());
    (program.to_owned(), sections.collect())
}

#[test]
fn what_a_programs_code_carries_is_answered_with_no_walk_of_it_from_the_block_it_lands_in() {
    let (store, blobs) = founded_with_blobs();
    let first = readable(&store, &blobs, &module(VIEW, b"the view"));
    let newer = readable(&store, &blobs, &module(TOOLS, b"its tools"));

    lands(&store, 5, Change::Set(entry("o/new", first)));
    let laid = vec![lies("o/new", &[VIEW])];
    assert_eq!(sections(&store, 5), (laid, 0));
    let view = Section::Read(b"the view".to_vec());
    assert_eq!(carried(&store, 5, "o/new", VIEW), (view, 1));
    assert_eq!(carried(&store, 5, "o/new", TOOLS), (Section::Absent, 0));

    schedule(&store, 7, Change::Set(entry("o/new", newer))).unwrap();
    let (due, _) = sections(&store, 7);
    assert_eq!(
        due,
        [lies("o/new", &[TOOLS])],
        "a change due is not taken in yet"
    );
    fold_to(&store, 7);
    assert_eq!(sections(&store, 7), (vec![lies("o/new", &[TOOLS])], 0));
    let tools = Section::Read(b"its tools".to_vec());
    assert_eq!(carried(&store, 7, "o/new", TOOLS), (tools, 1));

    let renamed = Change::Rename {
        from: "o/new".into(),
        to: "o/newer".into(),
    };
    lands(&store, 8, renamed);
    assert_eq!(sections(&store, 8), (vec![lies("o/newer", &[TOOLS])], 0));
    lands(&store, 9, Change::Remove("o/newer".into()));
    assert_eq!(sections(&store, 9).0, []);
    let ctx = store.query(env(9, Origin::Root));
    assert_eq!(LAID.all(&ctx).unwrap().len(), 0);
}

#[test]
fn a_build_that_kept_nothing_has_what_it_left_running_kept_by_the_next() {
    let (store, blobs) = founded_with_blobs();
    let code = readable(&store, &blobs, &module(VIEW, b"the view"));
    lands(&store, 5, Change::Set(entry("o/new", code)));
    let forget = || {
        let ctx = store.exec(env(5, Origin::Root));
        LAID.remove(&ctx, &"o/new".to_owned());
        ALL_LAID.remove(&ctx);
    };
    let laid = vec![lies("o/new", &[VIEW])];

    forget();
    let (walked, read) = sections(&store, 5);
    assert_eq!(walked, laid);
    assert!(read > 0);
    let upgraded = ::program::Upgrade::new(store.exec(env(5, Origin::Root)), code);
    Programs::upgraded(upgraded).unwrap();
    assert_eq!(sections(&store, 5), (laid.clone(), 0));

    forget();
    fold_to(&store, 6);
    assert_eq!(sections(&store, 6), (laid, 0));
}

fn codes_kept(store: &MockHost) -> BTreeSet<Vec<u8>> {
    let ctx = store.query(env(1, Origin::Root));
    let rows = DECLARES.all(&ctx).unwrap().into_iter();
    rows.map(|((code, _), _)| code).collect()
}

#[test]
fn what_a_code_says_is_kept_while_it_runs_or_waits_to() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] =
        [[1; 32], [2; 32]].map(|version| asking(&store, &blobs, BELLS, &[version]));
    let kept = |codes: &[BlobId]| codes.iter().map(abi::encode).collect::<BTreeSet<_>>();
    schedule(&store, 5, Change::Set(entry("o/new", first))).unwrap();
    schedule(&store, 6, Change::Set(entry("o/new", second))).unwrap();
    schedule(&store, 7, Change::Set(entry("o/new", first))).unwrap();
    assert_eq!(codes_kept(&store), kept(&[first, second]));
    fold_to(&store, 5);
    fold_to(&store, 6);
    assert_eq!(
        codes_kept(&store),
        kept(&[first, second]),
        "the first runs no more and waits to run again"
    );
    cancel(&store, 7, "o/new").unwrap();
    assert_eq!(codes_kept(&store), kept(&[second]));
    let renamed = Change::Rename {
        from: "o/new".into(),
        to: "o/newer".into(),
    };
    lands(&store, 8, renamed);
    assert_eq!(codes_kept(&store), kept(&[second]));
    lands(&store, 9, Change::Remove("o/newer".into()));
    assert_eq!(codes_kept(&store), kept(&[]));
}

#[test]
fn what_ran_and_waited_under_a_build_that_kept_nothing_is_kept_by_the_next() {
    let (store, blobs) = founded_with_blobs();
    let [runs, waits] = [[1; 32], [2; 32]].map(|version| asking(&store, &blobs, BELLS, &[version]));
    lands(&store, 5, Change::Set(entry("o/new", runs)));
    schedule(&store, 9, Change::Set(entry("o/new", waits))).unwrap();
    let all = || {
        let ctx = store.query(env(5, Origin::Root));
        DECLARES.all(&ctx).unwrap()
    };
    let kept = all();
    let forget = || {
        let ctx = store.exec(env(5, Origin::Root));
        for (row, _) in all() {
            DECLARES.remove(&ctx, &row);
        }
        ctx
    };

    forget();
    let upgraded = ::program::Upgrade::new(store.exec(env(5, Origin::Root)), runs);
    Programs::upgraded(upgraded).unwrap();
    assert_eq!(all(), kept);

    ALL_DECLARED.remove(&forget());
    fold_to(&store, 6);
    assert_eq!(all(), kept);
}
