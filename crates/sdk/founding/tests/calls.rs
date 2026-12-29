//! What each program says it calls, in the contract crates it links, against the programs a founding
//! seats: a contract that names another role, or leaves an op's answer out, is found here, and so is a
//! program that sends an op the one that runs may not take yet.
use std::collections::BTreeMap;

use borsh::BorshDeserialize;
use borsh::schema::{BorshSchemaContainer, Definition};
use program::schema::judge::{self, Unmet};
use program::schema::{Callee, diff};
use toml::{Table, Value};

fn every() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
}

// The roles each program is reached by: those it fills that are not another network's to speak.
fn roles() -> BTreeMap<String, Vec<String>> {
    let written: Table = founding::offered().unwrap().parse().unwrap();
    let programs = written["programs"].as_array().unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let filled = programs.iter().filter_map(|program| {
        let roles = program.get("roles")?.as_array()?;
        let ours = roles.iter().map(text);
        let ours = ours.filter(|role| !program::crosspond::is_protocol_role(role));
        Some((text(&program["id"]), ours.collect()))
    });
    filled.collect()
}

fn seats() -> Vec<(Callee, &'static str)> {
    let roles = roles();
    let seats = every().flat_map(|program| {
        let name = founding::name(program).unwrap();
        let by_role = roles.get(name).cloned().unwrap_or_default();
        let by_name = Callee::Program(name.to_owned());
        by_role
            .into_iter()
            .map(Callee::Role)
            .chain([by_name])
            .map(move |callee| (callee, program))
    });
    seats.collect()
}

fn ops(interface: &BorshSchemaContainer) -> Vec<String> {
    let op = program::schema::roots(interface).unwrap().op;
    let Some(Definition::Enum { variants, .. }) = interface.get_definition(op) else {
        return Vec::new();
    };
    variants.iter().map(|(_, name, _)| name.clone()).collect()
}

// A callee known by nothing but a trait: whichever program fills the role is asked.
fn is_by_trait(contract: &[u8]) -> bool {
    ops(&BorshSchemaContainer::try_from_slice(contract).unwrap()) == ["ByTrait"]
}

#[test]
fn every_program_calls_the_others_as_a_founding_seats_them() {
    let seats = seats();
    let mut wrong = Vec::new();
    for program in every() {
        let calls = founding::calls(program);
        let calls = calls.unwrap_or_else(|| panic!("{program} does not say what it calls"));
        for (callee, contract) in calls {
            let Some((_, seated)) = seats.iter().find(|(seat, _)| *seat == callee) else {
                wrong.push(format!(
                    "{program} calls {callee:?}, which a founding seats nowhere"
                ));
                continue;
            };
            let contract = BorshSchemaContainer::try_from_slice(&contract).unwrap();
            let runs = founding::schema(seated).unwrap();
            let answers = founding::answers(seated).unwrap();
            for (request, difference) in diff::met(&contract, &runs, &answers).unwrap() {
                wrong.push(format!(
                    "{seated}'s contract, which {program} calls by {request}: {difference}"
                ));
            }
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn before_it_had(teller: &str, op: &str) -> Vec<u8> {
    let runs = founding::schema(teller).unwrap();
    let mut without = 0;
    let definitions = runs.definitions().map(|(name, definition)| {
        let mut definition = definition.clone();
        if let Definition::Enum { variants, .. } = &mut definition {
            let taken = variants.iter().find(|(_, variant, _)| variant == op);
            if let Some(tag) = taken.map(|(tag, ..)| *tag) {
                variants.retain(|(earlier, ..)| *earlier < tag);
                without += 1;
            }
        }
        (name.clone(), definition)
    });
    let definitions = definitions.collect();
    let earlier = BorshSchemaContainer::new(runs.declaration().clone(), definitions);
    assert_eq!(without, 1, "{teller} takes {op}");
    borsh::to_vec(&earlier).unwrap()
}

fn waits_for_one_that_takes(caller: &str, callee: &str, op: &str) {
    let seats = seats();
    let (seat, _) = seats.iter().find(|(_, seated)| *seated == callee).unwrap();
    let calls = founding::calls(caller).unwrap();
    let contract = calls.into_iter().find(|(called, _)| called == seat);
    let (_, contract) = contract.unwrap_or_else(|| panic!("{caller} calls {callee}"));
    let earlier = Ok(Some(before_it_had(callee, op)));
    let earlier = judge::Runs::of(callee, earlier, Ok(None));
    let contract = judge::BuiltAgainst::read(&contract);
    let unmet = judge::meets(callee, &contract, Some(&earlier));
    let waits = matches!(&unmet, Some(Unmet::Older(why)) if why.contains(op));
    assert!(waits, "{caller} over a {callee} without {op}: {unmet:?}");
}

/// The programs whose contracts the kernel's own roles are asked by.
const SYSTEM: [&str; 10] = [
    "access",
    "awaits",
    "blobs",
    "crosspond",
    "halo",
    "identity",
    "ownership",
    "programs",
    "scheduler",
    "valset",
];

/// The programs that may know another by name, each with what the two share that no trait holds.
/// Everything else a program asks of another goes by a trait (docs/roles.md, "Traits"), so that
/// either can be replaced: a pair is added here only where one without the other is no use.
const PAIRS: [(&str, &str, &str); 18] = [
    (
        "compute",
        "forge-ci",
        "how a check that an earlier compute ran is told of, until none is left",
    ),
    (
        "chat",
        "conversations",
        "sealed rooms, and rooms shared with linked networks",
    ),
    (
        "email",
        "conversations",
        "a mailbox's sealed room, through which its key reaches its readers' devices",
    ),
    (
        "pages",
        "conversations",
        "comments written before conversations kept them, handed over once",
    ),
    ("forge", "forge-ci", "what a change's checks run and say"),
    ("forge-ci", "forge", "what a change's checks run and say"),
    (
        "forge-sync",
        "forge",
        "a mirror is a forge repository, moved ref by ref",
    ),
    (
        "huddle",
        "chat",
        "its live shape names a call's place by a chat room's id",
    ),
    (
        "promises",
        "task",
        "the work a broken promise opens and holds open until it is kept again",
    ),
    (
        "push",
        "attribution",
        "its sender follows the notices' rows as they land",
    ),
    (
        "triggers",
        "metrics",
        "the figures its conditions stand on, and that one was read",
    ),
    (
        "harness",
        "conversations",
        "agents' tools, and the names places were kept under",
    ),
    (
        "harness",
        "chat",
        "agents' tools, and settings that name rooms by chat's ids",
    ),
    ("harness", "files", "agents' tools"),
    ("harness", "forge", "agents' tools"),
    ("harness", "activity", "agents' tools"),
    ("harness", "approvals", "ops an agent writes itself"),
    (
        "harness",
        "workspace",
        "a shell command reads and sends as the agent",
    ),
];

#[test]
fn a_program_knows_another_by_name_only_where_the_two_need_each_other() {
    let seats = seats();
    let mut named = std::collections::BTreeSet::new();
    for program in every().filter(|program| !program.ends_with("-view")) {
        let calls = founding::calls(program).unwrap_or_default();
        let by_contract = calls.into_iter();
        let by_contract = by_contract.filter(|(_, contract)| !is_by_trait(contract));
        for (callee, _) in by_contract {
            let seat = seats.iter().find(|(seat, _)| *seat == callee);
            let called = seat.map_or_else(|| format!("{callee:?}"), |(_, name)| (*name).to_owned());
            if called != program && !SYSTEM.contains(&called.as_str()) {
                named.insert((program.to_owned(), called));
            }
        }
    }
    let pairs = PAIRS.map(|(program, called, _)| (program.to_owned(), called.to_owned()));
    let pairs = std::collections::BTreeSet::from(pairs);
    let unsaid: Vec<_> = named.difference(&pairs).collect();
    let over: Vec<_> = pairs.difference(&named).collect();
    assert!(
        unsaid.is_empty() && over.is_empty(),
        "by name with no pair: {unsaid:#?}\nno longer by name: {over:#?}"
    );
}

/// Release and the Software page read these words of a program's code before they let it land, the
/// ones that ran before traits did among them: an asker waits there for the program it asks.
#[test]
fn a_program_that_asks_by_a_trait_waits_for_one_that_implements_it() {
    let seats = seats();
    let mut waited = 0;
    for program in every() {
        let calls = founding::calls(program).unwrap_or_default();
        for (callee, contract) in calls.iter().filter(|(_, contract)| is_by_trait(contract)) {
            let contract = judge::BuiltAgainst::read(contract);
            let (_, seated) = seats.iter().find(|(seat, _)| seat == callee).unwrap();
            let schema = founding::schema(seated).unwrap();
            let runs = |interface| judge::Runs::of(seated, Ok(Some(interface)), Ok(None));
            let earlier = runs(before_it_had(seated, "ByTrait"));
            let unmet = judge::meets(seated, &contract, Some(&earlier));
            assert!(
                matches!(unmet, Some(Unmet::Older(_))),
                "{program} over a {seated} without {callee:?}"
            );
            let now = runs(borsh::to_vec(&schema).unwrap());
            assert_eq!(
                judge::meets(seated, &contract, Some(&now)),
                None,
                "{program}"
            );
            waited += 1;
        }
    }
    assert!(waited > 0, "programs ask by traits");
}

#[test]
fn a_program_that_walks_its_older_rows_waits_for_a_scheduler_that_gives_it_a_turn() {
    let walks = |program: &&str| {
        let walks = program::schema::walks(&founding::schema(program).unwrap());
        !walks.unwrap_or_default().is_empty()
    };
    for program in every().filter(walks).filter(|walks| *walks != "scheduler") {
        waits_for_one_that_takes(program, "scheduler", "ScheduleInTurn");
    }
}

/// An earlier forge-ci has its checks run by an op that compute only refuses now, and hears nothing
/// of the runs it began, so neither may come in alone.
#[test]
fn compute_and_the_program_that_has_its_checks_run_there_come_in_together() {
    waits_for_one_that_takes("compute", "forge-ci", "Told");
    let needs = founding::requires("forge-ci").unwrap();
    assert!(needs.roles.contains(&"runner".to_owned()), "{needs:?}");
}
