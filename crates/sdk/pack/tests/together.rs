//! What runs on a network is held against itself: a new code is refused for whoever it leaves with no answer they read,
//! and for whom it asks in vain itself, never for what was so before it.
use std::fs;
use std::process::Command;

use borsh::BorshSchema;
use pack::together::{Running, Says, Why, unmet, unmet_since};
use program::asks;
use program::crosspond::{self, Spoken, Version};
use program::implements::Asks;
use program::requires::{self, Stated};
use program::schema::{CALLS_SECTION, Callee, Calls, SECTION as SCHEMA_SECTION};
use wasm_encoder::{CustomSection, Module};

const CLOCK: &str = "bells/clock";
const BELL: &str = "bells/bell";
const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];

#[allow(dead_code)]
mod was {
    #[derive(borsh::BorshSchema)]
    pub enum Asked {
        Time(u32),
    }
}

#[allow(dead_code)]
mod grew {
    #[derive(borsh::BorshSchema)]
    pub enum Asked {
        Time(u32),
        Zone(String),
    }
}

#[allow(dead_code)]
mod retyped {
    #[derive(borsh::BorshSchema)]
    pub enum Asked {
        Time(u64),
    }
}

fn interface<Asked: BorshSchema>() -> Vec<u8> {
    let interface = abi::section::schema::interface::<Asked, (), ()>("clock", &[], &[]);
    borsh::to_vec(&interface).unwrap()
}

fn code(sections: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut module = Module::new();
    for (name, bytes) in sections {
        module.section(&CustomSection {
            name: (*name).into(),
            data: bytes.into(),
        });
    }
    module.finish()
}

fn answers<Asked: BorshSchema>() -> Vec<u8> {
    code(&[
        (SCHEMA_SECTION, interface::<Asked>()),
        (CALLS_SECTION, abi::encode(&Calls::new())),
    ])
}

fn calls<Asked: BorshSchema>(callee: Callee, needs: &Stated) -> Vec<u8> {
    let calls: Calls = vec![(callee, interface::<Asked>())];
    code(&[
        (SCHEMA_SECTION, interface::<()>()),
        (CALLS_SECTION, abi::encode(&calls)),
        (requires::SECTION, requires::write(needs)),
    ])
}

fn speaks(versions: &[Version]) -> Vec<u8> {
    let spoken: Spoken = vec![("clocks".to_owned(), versions.to_vec())];
    code(&[
        (SCHEMA_SECTION, interface::<was::Asked>()),
        (CALLS_SECTION, abi::encode(&Calls::new())),
        (crosspond::SECTION, abi::encode(&spoken)),
    ])
}

fn asks_by(versions: &[Version]) -> Vec<u8> {
    let asks = Asks {
        of: "clocks".to_owned(),
        versions: versions.to_vec(),
    };
    let needs = Stated {
        asks: vec![asks],
        ..Stated::default()
    };
    calls::<was::Asked>(at_the_role(), &needs)
}

fn view_that_asks<Asked: BorshSchema>(callee: Callee) -> Vec<u8> {
    let asked: Calls = vec![(callee, interface::<Asked>())];
    code(&[(asks::SECTION, abi::encode(&asked))])
}

fn says(code: &[u8]) -> Says {
    Says::read("this", code).unwrap()
}

fn running(name: &str, code: &[u8]) -> Running {
    Running {
        name: name.to_owned(),
        before: Vec::new(),
        fills: Vec::new(),
        says: says(code),
    }
}

fn clock(code: &[u8]) -> Running {
    Running {
        before: vec!["clock".to_owned()],
        fills: vec!["clocks".to_owned()],
        ..running(CLOCK, code)
    }
}

fn named(name: &str) -> Callee {
    Callee::Program(name.to_owned())
}

fn at_the_role() -> Callee {
    Callee::Role("clocks".to_owned())
}

fn everyone() -> Vec<Running> {
    let none = Stated::default();
    vec![
        clock(&answers::<was::Asked>()),
        running(BELL, &calls::<was::Asked>(named(CLOCK), &none)),
        running("bells/old", &calls::<was::Asked>(named("clock"), &none)),
        running("bells/tower", &calls::<was::Asked>(at_the_role(), &none)),
        running("bells/dial", &view_that_asks::<was::Asked>(named(CLOCK))),
    ]
}

#[test]
fn a_code_that_grew_is_let_in_and_one_that_changed_is_refused_for_each_that_asks_it() {
    assert_eq!(unmet(&everyone()), []);
    let grew = says(&answers::<grew::Asked>());
    assert_eq!(unmet_since(everyone(), CLOCK, grew).unwrap(), []);
    let retyped = says(&answers::<retyped::Asked>());
    let found = unmet_since(everyone(), CLOCK, retyped).unwrap();
    let askers: Vec<&str> = found.iter().map(|one| one.asker.as_str()).collect();
    assert_eq!(askers, [BELL, "bells/old", "bells/tower", "bells/dial"]);
    let by_name = |why: &Why| matches!(why, Why::Differs { asked, .. } if asked == CLOCK);
    assert!(found.iter().all(|one| by_name(&one.why)), "{found:#?}");
}

#[test]
fn a_code_waits_for_the_newer_one_it_was_built_for() {
    let needs = Stated::default();
    let newer = says(&calls::<grew::Asked>(at_the_role(), &needs));
    let found = unmet_since(everyone(), BELL, newer).unwrap();
    let [found] = found.as_slice() else {
        panic!("{found:#?}");
    };
    let words = "bells/bell asks bells/clock: bells/clock has to be updated first.";
    assert!(found.to_string().starts_with(words), "{found}");
}

#[test]
fn a_trait_left_with_no_version_of_its_askers_changes_only_together_with_them() {
    let both = || vec![clock(&speaks(&[FIRST])), running(BELL, &asks_by(&[FIRST]))];
    assert_eq!(unmet(&both()), []);
    for (name, new) in [(CLOCK, speaks(&[SECOND])), (BELL, asks_by(&[SECOND]))] {
        let found = unmet_since(both(), name, says(&new)).unwrap();
        let [found] = found.as_slice() else {
            panic!("{found:#?}");
        };
        let words = "bells/bell cannot land beside bells/clock: it asks clocks by a trait";
        assert!(found.to_string().starts_with(words), "{found}");
    }
    let grew = says(&speaks(&[FIRST, SECOND]));
    assert_eq!(unmet_since(both(), CLOCK, grew).unwrap(), []);
    let changed = [
        clock(&speaks(&[SECOND])),
        running(BELL, &asks_by(&[SECOND])),
    ];
    assert_eq!(unmet(&changed), []);
}

#[test]
fn what_was_unmet_before_is_not_held_against_a_new_code() {
    let unmet_already = || {
        let mut running = everyone();
        running[0].says = says(&answers::<retyped::Asked>());
        running
    };
    assert_eq!(unmet(&unmet_already()).len(), 4);
    let again = says(&answers::<retyped::Asked>());
    assert_eq!(unmet_since(unmet_already(), CLOCK, again).unwrap(), []);
}

#[test]
fn a_role_nobody_fills_stops_the_code_that_cannot_run_without_it_and_no_other() {
    let needs_it = Stated {
        roles: vec!["clocks".to_owned()],
        ..Stated::default()
    };
    for (needs, stops) in [(Stated::default(), 0), (needs_it, 1)] {
        let alone = [running(BELL, &calls::<was::Asked>(at_the_role(), &needs))];
        let found = unmet(&alone);
        assert_eq!(found.len(), stops, "{found:#?}");
        assert!(found.iter().all(|one| matches!(one.why, Why::Absent(_))));
    }
}

#[test]
fn a_program_that_does_not_say_whom_it_calls_is_named() {
    let silent = code(&[(SCHEMA_SECTION, interface::<was::Asked>())]);
    let found = unmet(&[running(CLOCK, &silent)]);
    assert!(
        matches!(&found[..], [one] if matches!(one.why, Why::Unsaid(_))),
        "{found:#?}"
    );
}

#[test]
fn the_command_reads_the_codes_a_list_names_and_fails_where_a_new_one_breaks_another() {
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    fs::write(at("clock"), answers::<was::Asked>()).unwrap();
    let calls = calls::<was::Asked>(at_the_role(), &Stated::default());
    fs::write(at("bell"), calls).unwrap();
    fs::write(at("newer"), answers::<grew::Asked>()).unwrap();
    fs::write(at("other"), answers::<retyped::Asked>()).unwrap();
    let lists = |name: &str, code: &str, more: &str| {
        let code = at(code);
        format!("[[runs]]\nname = \"{name}\"\ncode = {code:?}\n{more}\n")
    };
    let clock = lists(CLOCK, "clock", "fills = [\"clocks\"]\nbefore = [\"clock\"]");
    fs::write(at("running"), clock + &lists(BELL, "bell", "")).unwrap();
    let runs = |new: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_runs-together"));
        command.arg(at("running"));
        if let [name, code] = new {
            command.arg(name).arg(at(code));
        }
        let done = command.output().unwrap();
        let said = String::from_utf8(done.stdout).unwrap();
        (done.status.code(), said)
    };
    assert_eq!(runs(&[]), (Some(0), "0 asked in vain\n".to_owned()));
    assert_eq!(runs(&[CLOCK, "newer"]).0, Some(0));
    let (ended, said) = runs(&[CLOCK, "other"]);
    assert_eq!(ended, Some(1), "{said}");
    assert!(
        said.starts_with("! bells/bell asks bells/clock: "),
        "{said}"
    );
    assert_eq!(runs(&["bells/nobody", "newer"]).0, Some(2));
}
