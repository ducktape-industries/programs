//! What each program says it calls, in the contract crates it links, against the programs a founding
//! seats: a contract that names another role, or leaves an op's answer out, is found here.
use std::collections::BTreeMap;

use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;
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

#[test]
fn every_program_calls_the_others_as_a_founding_seats_them() {
    let roles = roles();
    let seats: Vec<(Callee, &str)> = every()
        .map(|program| {
            let name = founding::name(program).unwrap();
            let callee = match roles.get(name) {
                Some(role) => Callee::Role(role.clone()),
                None => Callee::Program(name.to_owned()),
            };
            (callee, program)
        })
        .collect();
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
