//! What the shipped catalog offers and what the shipped founding founds agree.
use std::collections::BTreeMap;

fn programs() -> Vec<toml::Value> {
    let catalog: toml::Table = founding::offered().unwrap().parse().unwrap();
    catalog["programs"].as_array().unwrap().clone()
}

#[test]
fn the_shipped_catalog_offers_every_program_and_view_the_founding_founds() {
    let programs = programs();
    let harness = programs
        .iter()
        .find(|p| p["id"].as_str() == Some("ducktape-industries/harness"))
        .unwrap();
    assert_eq!(harness["code"].as_str(), Some("harness.wasm"));
    let forge = programs
        .iter()
        .find(|p| p["id"].as_str() == Some("ducktape-industries/forge"))
        .unwrap();
    assert_eq!(forge["params"].as_str(), Some("forge.params"));
}

#[test]
fn the_shipped_founding_founds_forge_in_the_role_a_programs_vote_finds_it_by() {
    let programs = programs();
    let forge = programs
        .iter()
        .find(|program| program["id"].as_str() == Some(forge::PROGRAM))
        .expect("the shipped catalog offers forge");
    assert_eq!(forge["roles"][0].as_str(), Some(abi::role::FORGE));
}

#[test]
fn the_shipped_founding_founds_the_workspace_tree_in_its_role_for_each_reader_that_needs_it() {
    let programs = programs();
    let offer = |id: &str| {
        programs
            .iter()
            .find(|program| program["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("the shipped catalog offers no {id}"))
    };
    let tree = offer(hierarchy::PROGRAM);
    assert_eq!(tree["roles"][0].as_str(), Some(hierarchy::ROLE));
    for reader in [
        chat::PROGRAM,
        pages::PROGRAM,
        task::PROGRAM,
        sidebar::PROGRAM,
    ] {
        let needs = offer(reader)["needs"].as_array().unwrap();
        let needs_the_tree = needs
            .iter()
            .any(|need| need.as_str() == Some(hierarchy::PROGRAM));
        assert!(
            needs_the_tree,
            "{reader} reads the workspace tree but does not need it"
        );
    }
}

#[test]
fn an_update_of_forge_brings_the_program_that_runs_its_checks_in_its_role() {
    let programs = programs();
    let offer = |id: &str| {
        let offered = programs
            .iter()
            .find(|program| program["id"].as_str() == Some(id));
        offered.unwrap_or_else(|| panic!("the shipped catalog offers no {id}"))
    };
    let needs = offer(forge::PROGRAM)["needs"].as_array().unwrap();
    assert!(
        needs
            .iter()
            .any(|need| need.as_str() == Some(forge_ci::PROGRAM))
    );
    assert_eq!(
        offer(forge_ci::PROGRAM)["roles"][0].as_str(),
        Some(forge_ci::ROLE)
    );
    assert_eq!(
        offer(forge_ci::PROGRAM)["params"].as_str(),
        Some("forge-ci.params")
    );
}

#[test]
fn the_shipped_catalog_offers_a_protocol_role_only_to_a_program_that_implements_it() {
    let every = (founding::PROGRAMS.iter().map(|(program, _)| *program))
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied());
    let implemented: BTreeMap<&str, Vec<String>> = every
        .map(|program| {
            let spoken = founding::spoken(program).unwrap();
            let roles = spoken.into_iter().map(|(role, _)| role).collect();
            (founding::name(program).unwrap(), roles)
        })
        .collect();
    let mut offered = Vec::new();
    for program in programs() {
        let id = program["id"].as_str().unwrap();
        let roles = program.get("roles").and_then(toml::Value::as_array);
        for role in roles.into_iter().flatten() {
            let role = role.as_str().unwrap();
            if program::crosspond::is_protocol_role(role) {
                assert!(
                    implemented[id].iter().any(|held| held == role),
                    "{id} implements no {role}"
                );
                offered.push(role.to_owned());
            }
        }
    }
    assert!(!offered.is_empty());
}
