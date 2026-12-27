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

// The role each program is reached by: the first it fills that is not another network's to speak.
fn roles() -> BTreeMap<String, String> {
    let written: Table = founding::offered().unwrap().parse().unwrap();
    let programs = written["programs"].as_array().unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let filled = programs.iter().filter_map(|program| {
        let roles = program.get("roles")?.as_array()?;
        let mut ours = roles.iter().map(text);
        let role = ours.find(|role| !program::crosspond::is_protocol_role(role))?;
        Some((text(&program["id"]), role))
    });
    filled.collect()
}

fn seats() -> Vec<(Callee, &'static str)> {
    let roles = roles();
    let seats = every().map(|program| {
        let name = founding::name(program).unwrap();
        let callee = match roles.get(name) {
            Some(role) => Callee::Role(role.clone()),
            None => Callee::Program(name.to_owned()),
        };
        (callee, program)
    });
    seats.collect()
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
    let earlier = judge::Runs {
        interface: Ok(Some(before_it_had(callee, op))),
        answers: Ok(None),
    };
    let unmet = judge::meets(callee, &contract, Some(earlier));
    let waits = matches!(&unmet, Some(Unmet::Older(why)) if why.contains(op));
    assert!(waits, "{caller} over a {callee} without {op}: {unmet:?}");
}

#[test]
fn a_program_that_drops_an_old_watch_waits_for_one_that_tells_at_the_subscriptions_role() {
    waits_for_one_that_takes("harness", "conversations", "DropWatches");
    waits_for_one_that_takes("task", "conversations", "DropWatches");
    waits_for_one_that_takes("task", "forge", "DropWatch");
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
