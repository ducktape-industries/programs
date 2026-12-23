//! What a network running an older programs is updated to first: this pack's programs and all it
//! needs or calls, however far, which that older programs judges (crates/app/updates-view/README.md).
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use founding::catalog::{crate_of, offers};
use program::schema::{Callee, Calls};

fn roles() -> BTreeMap<String, Vec<String>> {
    let founding: toml::Table = toml::from_str(founding::FOUNDING).unwrap();
    let founded = founding["programs"].as_array().unwrap().iter();
    let founded = founded.map(|program| {
        let roles = program.get("roles").and_then(toml::Value::as_array);
        let roles = roles.into_iter().flatten().filter_map(toml::Value::as_str);
        let id = program["id"].as_str().unwrap().to_owned();
        (id, roles.map(str::to_owned).collect())
    });
    let offered = offers(founding::CATALOG).unwrap().into_iter();
    offered
        .map(|offer| (offer.id, offer.roles))
        .chain(founded)
        .collect()
}

#[test]
fn programs_and_all_it_calls_fill_only_roles_an_older_programs_takes() {
    let roles = roles();
    let offered = offers(founding::CATALOG).unwrap();
    let written = tempfile::tempdir().unwrap();
    let mut first = BTreeSet::new();
    let mut next = vec![programs::PROGRAM.to_owned()];
    while let Some(id) = next.pop() {
        let is_offered = offered.iter().any(|offer| offer.id == id);
        if !is_offered {
            continue;
        }
        if !first.insert(id.clone()) {
            continue;
        }
        let name = crate_of(&id);
        founding::write_schemas(written.path(), &[name]).unwrap();
        let calls = fs::read(written.path().join(format!("{name}.calls"))).unwrap();
        let calls: Calls = abi::decode(&calls).unwrap();
        next.extend(founding::requires(name).unwrap().programs);
        next.extend(calls.into_iter().filter_map(|(callee, _)| match callee {
            Callee::Program(id) => Some(id),
            Callee::Role(role) => {
                let mut filled = roles.iter();
                let filler = filled.find(|(_, roles)| roles.contains(&role));
                filler.map(|(id, _)| id.clone())
            }
        }));
    }
    assert!(first.contains(identity::PROGRAM), "{first:?}");
    for id in &first {
        let in_a_namespace: Vec<&String> =
            roles[id].iter().filter(|role| role.contains('/')).collect();
        assert!(
            in_a_namespace.is_empty(),
            "{id} fills {in_a_namespace:?}, and programs built before role names had a namespace refuses that: fill it from an app programs doesn't call, or no older network updates from this pack"
        );
    }
}
