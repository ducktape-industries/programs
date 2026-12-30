//! What each program says it calls, in the roles and contracts it links, against the programs a founding
//! seats: a contract that names another role, or leaves an op's answer out, is found here, and so is a
//! program that sends an op the one that runs may not take yet.
use std::collections::BTreeMap;

use borsh::BorshDeserialize;
use borsh::schema::{BorshSchemaContainer, Definition};
use program::schema::judge::{self, Unmet};
use program::schema::{Callee, diff};
use toml::{Table, Value};

use crate::tools::every;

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

/// The roles a founding leaves empty, each with the program here that a vote may give it to.
const GIVEN_BY_A_VOTE: [(&str, &str); 2] = [("access", "access"), ("acp", "acp")];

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
    let given = GIVEN_BY_A_VOTE.map(|(role, program)| (Callee::Role(role.to_owned()), program));
    seats.chain(given).collect()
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
                    "{program} calls {callee:?}, which no program here can stand behind"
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
        waits_for_one_that_takes(program, "scheduler", "Book");
    }
}

#[test]
fn forge_ci_waits_for_a_program_that_runs_its_checks() {
    let needs = founding::requires("forge-ci").unwrap();
    assert!(needs.roles.contains(&"runner".to_owned()), "{needs:?}");
}
