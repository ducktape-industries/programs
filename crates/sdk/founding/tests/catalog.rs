//! What the shipped catalog offers and what the shipped founding founds agree.
use std::collections::{BTreeMap, BTreeSet};

use program::requires::WorksFor;

use crate::tools::every;

fn programs() -> Vec<toml::Value> {
    let catalog: toml::Table = founding::offered().unwrap().parse().unwrap();
    catalog["programs"].as_array().unwrap().clone()
}

fn only_where_they_run() -> BTreeSet<String> {
    let offers = pack::catalog::offers(founding::CATALOG)
        .unwrap()
        .into_iter();
    let kept = offers.filter(|offer| offer.only_where_it_runs);
    kept.map(|offer| offer.id).collect()
}

const MOVED_OUT_THOUGH_NETWORKS_RUN_IT: &str = "ducktape-industries/rank";

/// Offered on Software, but no new network starts with these until each has been reviewed.
const HELD_UNTIL_REVIEWED: [&str; 4] = [
    "ducktape-industries/email",
    "ducktape-industries/speech",
    "ducktape-industries/canvas",
    "ducktape-industries/sketch",
];

#[test]
fn a_new_network_starts_with_every_offer_but_those_held_until_reviewed() {
    let mut catalog = programs();
    let only_where_it_runs = only_where_they_run();
    catalog.retain(|entry| !only_where_it_runs.contains(entry["id"].as_str().unwrap()));
    let offered = catalog.len();
    catalog.retain(|entry| !HELD_UNTIL_REVIEWED.contains(&entry["id"].as_str().unwrap()));
    assert_eq!(catalog.len() + HELD_UNTIL_REVIEWED.len(), offered);
    let founding: toml::Table = founding::FOUNDING.parse().unwrap();
    for (list, key, view) in [("programs", "id", false), ("blobs", "name", true)] {
        let expected: Vec<_> = catalog
            .iter()
            .filter(|entry| entry.get("view").is_some() == view)
            .map(|entry| (&entry["id"], &entry["code"]))
            .collect();
        let installed: Vec<_> = founding[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| (&entry[key], &entry["code"]))
            .collect();
        assert_eq!(installed, expected, "{list}");
    }
}

#[test]
fn a_new_network_leaves_permissions_to_ownership_and_spotlight_to_the_app() {
    assert_eq!(only_where_they_run(), ["access".to_owned()].into());
    for entry in programs() {
        let id = entry["id"].as_str().unwrap();
        assert_ne!(id, "ducktape-industries/spotlight");
        let roles = entry.get("roles").and_then(toml::Value::as_array);
        for role in roles.into_iter().flatten() {
            assert_ne!(role.as_str(), Some(abi::role::ACCESS), "{id}");
        }
    }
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
}

#[test]
fn every_program_that_runs_on_computers_says_what_it_does_there_and_goes_by_its_own_name() {
    let titles: BTreeMap<String, String> = programs()
        .iter()
        .map(|program| {
            let words = |key: &str| program[key].as_str().unwrap().to_owned();
            (words("id"), words("title"))
        })
        .collect();
    let mut without_a_switch = 0;
    for program in every() {
        let stated = founding::requires(program).unwrap();
        if stated.halo.is_none() {
            assert_eq!(stated.on_a_computer, None, "{program} runs on none");
            continue;
        }
        let does = stated.on_a_computer.unwrap_or_else(|| {
            panic!("{program} runs on computers and says nothing of it: Program::ON_A_COMPUTER")
        });
        let says = does.says.to_lowercase();
        let mut words = says.split(|letter: char| !letter.is_alphabetic());
        let to_its_owner = words.find(|word| ["you", "your", "yours"].contains(word));
        assert_eq!(to_its_owner, None, "{program}: anybody reads what it says");
        let offered_as = titles.get(founding::name(program).unwrap());
        if let Some(title) = offered_as.filter(|_| does.works_for != WorksFor::Named) {
            without_a_switch += 1;
            assert_eq!(&does.title, title, "{program}");
        }
    }
    assert!(without_a_switch > 0);
}

#[test]
fn the_shipped_catalog_offers_a_protocol_role_only_to_a_program_that_implements_it() {
    let implemented: BTreeMap<&str, Vec<String>> = every()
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

#[test]
fn the_shipped_catalog_offers_what_an_update_lands_before_a_programs_new_code_or_leaves_it_out() {
    let programs = programs();
    let offered = |id: &str| {
        programs
            .iter()
            .find(|offer| offer["id"].as_str() == Some(id))
    };
    let left_out = pack::catalog::left_out(founding::CATALOG).unwrap();
    let is_left_out = |id: &str| left_out.iter().any(|left| left.id == id);
    let mut split_off = 0;
    for program in every() {
        let stated = founding::requires(program).unwrap();
        for id in &stated.split_off {
            let offer = offered(id);
            let offer = offer.unwrap_or_else(|| panic!("{program} split off {id}: not offered"));
            split_off += 1;
            assert!(
                offer.get("params").is_none(),
                "{id} is added with no params"
            );
            let Some(offer) = offered(founding::name(program).unwrap()) else {
                continue;
            };
            let needs = offer["needs"].as_array().unwrap();
            assert!(
                needs.iter().any(|need| need.as_str() == Some(id)),
                "{program} split off {id}: a page older than SPLIT_OFF adds it only as a need"
            );
        }
        for id in &stated.lands_after {
            assert!(
                offered(id).is_some() || is_left_out(id) || id == MOVED_OUT_THOUGH_NETWORKS_RUN_IT,
                "{program} lands after {id}: neither offered, left out nor moved out"
            );
        }
    }
    assert!(split_off > 0);
}

#[test]
fn identity_asks_only_after_the_computer_and_agent_views_can_send_on_a_press() {
    let identity = founding::requires("identity").unwrap();
    let before = identity.new_since(&program::requires::Stated::default());
    for view_in in ["halo", "programs"] {
        assert!(before.newer_code_of.iter().any(|id| id == view_in));
        let provider = founding::requires(view_in).unwrap();
        assert!(!provider.lands_after.iter().any(|id| id == "identity"));
    }
    assert!(identity.new_since(&identity).newer_code_of.is_empty());
}
