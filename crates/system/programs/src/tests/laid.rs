// Where the sections of each running program's code lie is kept, so a reader who asks what the
// programs carry walks no code. What a code says that changes are judged by is kept while it runs or
// waits to, and its interface while it runs.

use std::collections::BTreeSet;

use super::protocols::{BELLS, asking};
use super::*;
use crate::laid::{ALL_DECLARED, ALL_LAID, DECLARES, LAID};
use crate::{CodeSection, Section, SectionLayout};

const VIEW: &str = "ducktape.view";
const TOOLS: &str = "ducktape.tools";
const INTERFACE: &str = ::program::schema::SECTION;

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
    assert_eq!(carried(&store, 7, "o/new", TOOLS), (tools, 0));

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
    super::preparations::seat_validators(&store, &[VALIDATOR]);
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
        let mut rows = DECLARES.all(&ctx).unwrap();
        rows.retain(|((_, section), _)| {
            matches!(
                section.as_str(),
                ::program::requires::SECTION | ::program::crosspond::SECTION
            )
        });
        rows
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
    super::preparations::seat_validators(&store, &[VALIDATOR]);
    let upgraded = ::program::Upgrade::new(store.exec(env(5, Origin::Root)), runs);
    Programs::upgraded(upgraded).unwrap();
    assert_eq!(all(), kept);

    ALL_DECLARED.remove(&forget());
    fold_to(&store, 6);
    assert_eq!(all(), kept);
}

fn interface(store: &MockHost, height: u64, program: &str) -> (Section, u64) {
    carried(store, height, program, INTERFACE)
}

#[test]
fn a_programs_interface_is_answered_with_no_read_of_its_code_from_the_block_it_lands_in() {
    let (store, blobs) = founded_with_blobs();
    let code = |says: &[u8]| readable(&store, &blobs, &module(INTERFACE, says));
    let (first, second) = (code(b"first"), code(b"second"));
    let silent = readable(&store, &blobs, &module(VIEW, b"the view"));
    let says = |payload: &[u8]| (Section::Read(payload.to_vec()), 0);

    lands(&store, 5, Change::Set(entry("o/new", first)));
    assert_eq!(interface(&store, 5, "o/new"), says(b"first"));
    lands(&store, 6, Change::Set(entry("o/new", second)));
    assert_eq!(interface(&store, 6, "o/new"), says(b"second"));
    let renamed = Change::Rename {
        from: "o/new".into(),
        to: "o/newer".into(),
    };
    lands(&store, 7, renamed);
    assert_eq!(interface(&store, 7, "o/newer"), says(b"second"));
    lands(&store, 8, Change::Set(entry("o/newer", silent)));
    assert_eq!(interface(&store, 8, "o/newer"), (Section::Absent, 0));
}

#[test]
fn the_files_and_operation_endings_an_agent_reads_are_kept_at_landing_too() {
    let (store, blobs) = founded_with_blobs();
    for (height, name) in (5..).zip([::program::tools::FILES_SECTION, ::program::ends::SECTION]) {
        let code = readable(&store, &blobs, &module(name, b"payload"));
        lands(&store, height, Change::Set(entry("o/new", code)));
        assert_eq!(
            carried(&store, height, "o/new", name),
            (Section::Read(b"payload".to_vec()), 0)
        );
    }
}

#[test]
fn a_network_is_founded_with_what_its_codes_say_kept() {
    let store = MockHost::default();
    let code = kept(&store, &module(INTERFACE, b"the first"));
    let programs = vec![entry("boot", code)];
    let founding = genesis(programs, Vec::new(), Vec::new());
    crate::rules::init(&store.exec(env(0, Origin::Root)), founding).unwrap();
    let says = Section::Read(b"the first".to_vec());
    assert_eq!(interface(&store, 1, "boot"), (says, 0));
    assert_eq!(sections(&store, 1), (vec![lies("boot", &[INTERFACE])], 0));
    assert!(store.take_emissions().is_empty(), "nothing is left to keep");
}

/// How many runs of `Fold` the scheduler was asked for since this was last asked.
fn asked_for(store: &MockHost) -> usize {
    let mut sent = store.take_emissions();
    sent.retain(|message| message.target == MockHost::role(abi::role::SCHEDULER));
    let in_turn = scheduler_role::Op::Book {
        when: scheduler_role::When::InTurn,
        target: crate::PROGRAM.into(),
        payload: abi::encode(&Op::Fold),
        told: None,
    };
    for message in &sent {
        assert!(message.reply, "the scheduler's refusal undoes nothing");
        assert_eq!(message.payload, abi::encode(&in_turn));
    }
    sent.len()
}

#[test]
fn an_update_keeps_the_interface_of_one_program_a_run_and_asks_for_each_next_run() {
    let (store, blobs) = founded_with_blobs();
    let names = ["o/one", "o/three", "o/two"];
    for (height, name) in (5..).zip(names) {
        let code = readable(&store, &blobs, &module(INTERFACE, name.as_bytes()));
        lands(&store, height, Change::Set(entry(name, code)));
    }
    let ctx = store.exec(env(7, Origin::Root));
    for (row, _) in DECLARES.all(&ctx).unwrap() {
        DECLARES.remove(&ctx, &row);
    }
    store.take_emissions();
    let from = BlobId::Sha256([1; 32]);
    super::preparations::seat_validators(&store, &[VALIDATOR]);
    Programs::upgraded(::program::Upgrade::new(ctx, from)).unwrap();
    assert_eq!(asked_for(&store), 1);

    let read_out = |height| {
        let read_out = names.into_iter().filter(|name| {
            let (says, read) = interface(&store, height, name);
            assert_eq!(says, Section::Read(name.as_bytes().to_vec()));
            read > 0
        });
        read_out.collect::<Vec<_>>()
    };
    landed::tell(&store, 8, landed::all_landed());
    assert_eq!(read_out(8), names, "a landing keeps none of theirs");
    assert_eq!(asked_for(&store), 0);

    let mut left = names.len();
    for height in 9.. {
        booked_run(&store, height);
        let still_read_out = read_out(height).len();
        assert!(left - still_read_out <= 1, "a run keeps one program's");
        left = still_read_out;
        if asked_for(&store) == 0 {
            break;
        }
    }
    assert_eq!(left, 0, "it asks for the next run until all are kept");
}

fn booked_run(store: &MockHost, height: u64) {
    let booked = env(height, Origin::Program(crate::PROGRAM.into()));
    Programs::execute(&store.exec(booked), Op::Fold).unwrap();
}
