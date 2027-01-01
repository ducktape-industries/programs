// Several changes in one op, as one vote brings a whole network up to date: what it costs of the codes
// it changes, and what it refuses whole.

use ::program::crosspond::{SECTION, Spoken};
use ::program::implements::Asks;
use ::program::requires::{self, Stated};
use ::program::{Error, section};
use abi::version::Version;

use super::landed::{all_landed, runs, tell, unlanded};
use super::over::by;
use super::protocols::{BELLS, asking, speaking_in};
use super::since::upgrading;
use super::*;
use crate::{NOTICE, Pending, Step};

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
    let asks = Stated {
        asks: vec![Asks {
            of: role((program + 1) % PROGRAMS_OF_A_NETWORK),
            versions: vec![[1; 32]],
        }],
        ..Stated::default()
    };
    code.extend_from_slice(&module(requires::SECTION, &requires::write(&asks))[MODULE.len()..]);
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
/// changes land, a block each. Every program asks the next one's role, so each that lands has those
/// that ask it judged again.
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
fn one_op_that_changes_every_program_reads_each_new_code_once_and_a_block_only_the_one_it_lands() {
    let [walk, scheduled, landed] = code_reads(1);
    let what_it_asks_and_what_it_speaks = 2;
    assert_eq!(scheduled, walk + what_it_asks_and_what_it_speaks);
    // Its build carries a schema and what it tells of its ops; it names no tool files and no endings.
    let its_schema_and_tools = 2;
    assert_eq!(landed, walk + its_schema_and_tools);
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

const ASKER: &str = "acme/asker";
const FILLER: &str = "acme/filler";
const OTHER: &str = "acme/other";
const NEEDS_THE_FILLER: &str = "it needs the change of acme/filler, which was left out";

/// Codes that ask the bells role by a trait, speak it, or neither.
struct Bells {
    asks: BlobId,
    speaks: BlobId,
    silent: BlobId,
}

fn bells(running: impl Fn(&Bells) -> Vec<Change>) -> (MockHost, MockHost, Bells) {
    let (store, blobs) = founded_with_blobs();
    upgrading(&store, Version::AsOne as u64);
    let bells = Bells {
        asks: asking(&store, &blobs, BELLS, &[[1; 32]]),
        speaks: speaking_in(&store, &blobs, BELLS, &[[1; 32]]),
        silent: readable(&store, &blobs, b"wasm"),
    };
    for change in running(&bells) {
        schedule(&store, NOW - 1, change).unwrap();
    }
    fold_to(&store, NOW - 1);
    (store, blobs, bells)
}

fn filled_by_the_silent(bells: &Bells) -> Vec<Change> {
    vec![publish(FILLER, bells.silent, &[BELLS])]
}

fn becomes(store: &MockHost, name: &str, code: BlobId) -> Step {
    Step {
        change: Change::Set(entry(name, code)),
        expected: runs(store, NOW, name),
        after: Vec::new(),
    }
}

fn names_waiting(store: &MockHost) -> Vec<String> {
    let waiting = waiting(store, NOW).into_iter();
    waiting.map(|one| one.change.program().to_owned()).collect()
}

fn why_left_out(store: &MockHost, name: &str) -> String {
    let left_out = unlanded(store, NOW).into_iter();
    let why = left_out.filter(|one| one.program == name);
    format!("{:?}", why.map(|one| one.why).collect::<Vec<_>>())
}

#[test]
fn one_op_brings_a_trait_and_the_programs_that_ask_by_it() {
    for filler_first in [true, false] {
        let (store, _, bells) = bells(filled_by_the_silent);
        let mut changes = vec![
            becomes(&store, FILLER, bells.speaks),
            becomes(&store, ASKER, bells.asks),
        ];
        if !filler_first {
            changes.reverse();
        }
        let left_out = set_together(&store, NOW, changes).unwrap();
        assert_eq!(left_out, Vec::<String>::new());
        tell(&store, LANDS, all_landed());
        assert_eq!(runs(&store, LANDS, FILLER), Some(bells.speaks));
        assert_eq!(runs(&store, LANDS, ASKER), None, "a block behind the trait");
        tell(&store, LANDS + 1, all_landed());
        assert_eq!(runs(&store, LANDS + 1, ASKER), Some(bells.asks));
    }
}

#[test]
fn who_asks_a_program_whose_change_is_left_out_is_left_out_with_it_and_the_rest_goes() {
    let (store, blobs, bells) = bells(filled_by_the_silent);
    let moved = Step {
        expected: Some(bells.asks),
        ..becomes(&store, FILLER, bells.speaks)
    };
    let unlike = "acme/unlike";
    let asks_unlike = asking(&store, &blobs, BELLS, &[[2; 32]]);
    let changes = vec![
        becomes(&store, ASKER, bells.asks),
        moved,
        becomes(&store, OTHER, bells.silent),
        becomes(&store, unlike, asks_unlike),
    ];
    let left_out = set_together(&store, NOW, changes).unwrap();
    assert_eq!(left_out, [ASKER, FILLER, unlike]);
    assert_eq!(names_waiting(&store), [OTHER]);
    let why = [ASKER, FILLER, unlike].map(|name| why_left_out(&store, name));
    assert!(why[0].contains(NEEDS_THE_FILLER), "{why:?}");
    assert!(why[1].contains("not the expected"), "{why:?}");
    assert!(
        why[2].contains("acme/filler implements it first"),
        "the filler's change would not have brought it: {why:?}"
    );
}

#[test]
fn one_that_asks_by_a_trait_nobody_brings_leaves_out_none_of_the_others() {
    let (store, blobs, bells) = bells(filled_by_the_silent);
    let asks_unlike = asking(&store, &blobs, BELLS, &[[2; 32]]);
    let changes = vec![
        becomes(&store, ASKER, bells.asks),
        becomes(&store, FILLER, bells.speaks),
        becomes(&store, OTHER, asks_unlike),
    ];
    let left_out = set_together(&store, NOW, changes).unwrap();
    assert_eq!(left_out, [OTHER]);
    assert_eq!(names_waiting(&store), [ASKER, FILLER]);
}

#[test]
fn what_is_left_out_for_a_program_outside_the_op_names_that_one_and_none_of_the_op() {
    let (store, blobs, bells) = bells(|bells| {
        vec![
            publish(FILLER, bells.speaks, &[BELLS]),
            Change::Set(entry(ASKER, bells.asks)),
            Change::Set(entry(OTHER, bells.asks)),
        ]
    });
    let asks_newer = asking(&store, &blobs, BELLS, &[[2; 32]]);
    let speaks_newer = speaking_in(&store, &blobs, BELLS, &[[2; 32]]);
    let mut changes = vec![
        becomes(&store, ASKER, asks_newer),
        becomes(&store, FILLER, speaks_newer),
    ];
    let left_out = set_together(&store, NOW, changes.clone()).unwrap();
    assert_eq!(left_out, [ASKER, FILLER]);
    let why = [ASKER, FILLER].map(|name| why_left_out(&store, name));
    assert!(why[0].contains(NEEDS_THE_FILLER), "{why:?}");
    assert!(
        why[1].contains("acme/other asks bells by a trait"),
        "{why:?}"
    );
    assert!(why[1].contains("acme/other is changed with it"), "{why:?}");
    changes.push(becomes(&store, OTHER, bells.silent));
    let left_out = set_together(&store, NOW, changes).unwrap();
    assert_eq!(left_out, Vec::<String>::new());
}

#[test]
fn a_trait_goes_in_one_op_with_the_last_that_asks_by_it_and_not_before() {
    let (store, _, bells) = bells(|bells| {
        vec![
            publish(FILLER, bells.speaks, &[BELLS]),
            Change::Set(entry(ASKER, bells.asks)),
        ]
    });
    let gives_up = becomes(&store, FILLER, bells.silent);
    let left_out = set_together(&store, NOW, vec![gives_up.clone()]).unwrap();
    assert_eq!(left_out, [FILLER]);
    let why = why_left_out(&store, FILLER);
    assert!(why.contains("acme/asker asks bells by a trait"), "{why}");
    let asks_no_more = becomes(&store, ASKER, bells.silent);
    let left_out = set_together(&store, NOW, vec![gives_up, asks_no_more]).unwrap();
    assert_eq!(left_out, Vec::<String>::new());
    tell(&store, LANDS, all_landed());
    let run = [ASKER, FILLER].map(|name| runs(&store, LANDS, name));
    assert_eq!(run, [Some(bells.silent), Some(bells.speaks)]);
    tell(&store, LANDS + 1, all_landed());
    assert_eq!(runs(&store, LANDS + 1, FILLER), Some(bells.silent));
}

fn schedules(store: &MockHost, now: u64, changes: Vec<Step>) -> Result<Vec<String>, Error> {
    let set = Op::Schedule { blocks: 1, changes };
    store.attempt(|| Programs::execute(&store.exec(authority(now)), set))?;
    Ok(abi::decode(&store.borrow().output).unwrap())
}

#[test]
fn a_change_somebody_made_meanwhile_is_done_asked_for_alone_or_among_others() {
    let (store, _, bells) = bells(filled_by_the_silent);
    let made = becomes(&store, FILLER, bells.speaks);
    set_together(&store, NOW, vec![made.clone()]).unwrap();
    tell(&store, LANDS, all_landed());
    let nobody = Vec::<String>::new();
    let now = LANDS + 1;
    assert_eq!(
        schedules(&store, now, vec![made.clone()]),
        Ok(nobody.clone())
    );
    assert_eq!(waiting(&store, now), []);
    let other = becomes(&store, OTHER, bells.silent);
    assert_eq!(schedules(&store, now, vec![made, other]), Ok(nobody));
    let still: Vec<String> = waiting(&store, now)
        .into_iter()
        .map(|one| one.change.program().to_owned())
        .collect();
    assert_eq!(still, [OTHER]);
    assert_eq!(unlanded(&store, now), []);
}

#[test]
fn one_change_alone_that_cannot_be_made_is_refused_and_not_left_out() {
    let (store, _, bells) = bells(|bells| {
        vec![
            publish(FILLER, bells.speaks, &[BELLS]),
            Change::Set(entry(ASKER, bells.asks)),
        ]
    });
    fold_to(&store, NOW);
    let gives_up = becomes(&store, FILLER, bells.silent);
    let refused = schedules(&store, NOW, vec![gives_up]).unwrap_err();
    let why = refused.message;
    assert!(why.contains("acme/asker asks bells by a trait"), "{why}");
    assert_eq!(unlanded(&store, NOW), []);
    let nothing = schedules(&store, NOW, Vec::new()).unwrap_err();
    assert_eq!(nothing.code, code::INVALID_INPUT);
}

#[test]
fn several_of_which_none_can_be_made_are_refused_with_nothing_kept_of_them() {
    let (store, _, bells) = bells(filled_by_the_silent);
    fold_to(&store, NOW);
    let mut moved = becomes(&store, FILLER, bells.speaks);
    moved.expected = Some(bells.asks);
    let mut needs_it = becomes(&store, OTHER, bells.silent);
    needs_it.after = vec![FILLER.to_owned()];
    let refused = schedules(&store, NOW, vec![moved, needs_it]).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(unlanded(&store, NOW), []);
}

#[test]
fn an_account_that_sends_anothers_program_beside_its_own_is_refused_and_lists_nothing() {
    let (store, _, bells) = bells(filled_by_the_silent);
    fold_to(&store, NOW);
    let its_own = Step {
        change: Change::Set(entry("ada/new", bells.silent)),
        expected: None,
        after: Vec::new(),
    };
    let anothers = becomes(&store, FILLER, bells.speaks);
    for expected in [anothers.expected, Some(bells.asks)] {
        let anothers = Step {
            expected,
            ..anothers.clone()
        };
        let set = Op::Schedule {
            blocks: NOTICE,
            changes: vec![its_own.clone(), anothers],
        };
        let refused = store.refused(|| Programs::execute(&store.exec(by(7, NOW)), set));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
        assert_eq!(unlanded(&store, NOW), []);
        assert_eq!(waiting(&store, NOW), []);
    }
}
