//! Which roles the programs here fill as offices, held to offices.toml, so that no role added later puts a
//! question before what people do every day.
use std::collections::{BTreeMap, BTreeSet};

const LISTED: &str = include_str!("../offices.toml");

#[test]
fn a_role_is_an_office_only_where_it_is_listed_with_why() {
    let listed: BTreeMap<String, String> = toml::from_str(LISTED).unwrap();
    let listed: BTreeSet<String> = listed.into_keys().collect();
    let founded = founding::PROGRAMS.iter().map(|(program, _)| program);
    let others = founding::UNVIEWED.iter().chain(founding::UNFOUNDED);
    let offices = founded.chain(others).flat_map(|program| {
        let spoken = founding::spoken(program).unwrap();
        let fills = founding::requires(program).unwrap().fills;
        fills.into_iter().filter(move |role| {
            let is_spoken = spoken.iter().any(|(spoken, _)| spoken == role);
            programs::is_office(role, || is_spoken)
        })
    });
    assert_eq!(
        offices.collect::<BTreeSet<String>>(),
        listed,
        "offices.toml lists other offices than the code states: the app asks a person before each op that \
         another program's page sends to an office, so a role that programs only ask each other at is asked \
         by a trait of its name and stays a seat (docs/roles.md, \"Offices and seats\")"
    );
}
