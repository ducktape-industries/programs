use std::collections::BTreeSet;

use borsh_json::discover::{Side, unfold};
use borsh_json::tools::{check, read, section};
use borsh_json::{Interface, decode, encode, spelled, variants};
use serde_json::Value;

fn every() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
}

#[test]
fn every_program_describes_each_op_and_query_with_examples_of_its_own() {
    for program in every() {
        let tools =
            founding::tools(program).unwrap_or_else(|| panic!("{program} has no interface"));
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let written = section(&interface, &tools).unwrap_or_else(|why| panic!("{program}: {why}"));
        let problems = check(&interface, &read(&written).unwrap());
        assert!(problems.is_empty(), "{program}: {problems:#?}");
    }
}

#[test]
fn a_program_is_packed_with_the_tools_section_schemas_writes() {
    let release = tempfile::tempdir().unwrap();
    founding::write_schemas(release.path(), &["chat"]).unwrap();
    let written = std::fs::read(release.path().join("chat.tools")).unwrap();
    assert!(read(&written).is_ok());
    let module = b"\0asm\x01\0\0\0".to_vec();
    let packed = founding::embed_tools(&module, &written).unwrap();
    assert_eq!(
        founding::section(&packed, founding::TOOLS_SECTION).unwrap(),
        Some(written)
    );
    assert!(founding::embed_tools(&module, b"[]").is_err());
}

#[test]
fn every_example_network_schema_shows_encodes_and_reads_back_as_itself() {
    let mut broken = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let tools = founding::tools(program).unwrap();
        let told = read(&section(&interface, &tools).unwrap()).unwrap();
        for (side, declaration, root) in [
            (Side::Op, interface.op.as_str(), "op"),
            (Side::Query, interface.query.as_str(), "query"),
        ] {
            for name in variants(&interface.schema, declaration) {
                let Ok(unfolded) = unfold(program, &interface, &told, side, &spelled(&name)) else {
                    broken.push(format!("{program} {root} {name}: does not unfold"));
                    continue;
                };
                let Some(example) = unfolded.get("example") else {
                    if unfolded.get("deprecated").is_none() {
                        broken.push(format!("{program} {root} {name}: no example"));
                    }
                    continue;
                };
                let round = encode(&interface.schema, declaration, root, example)
                    .map_err(|fault| fault.to_string())
                    .and_then(|bytes| {
                        decode(&interface.schema, declaration, root, &bytes)
                            .map_err(|fault| fault.to_string())
                    });
                match round {
                    Ok(again) if again == *example => {}
                    Ok(again) => broken.push(format!(
                        "{program} {root} {name}: {example} reads back as {again}"
                    )),
                    Err(why) => broken.push(format!("{program} {root} {name}: {example}: {why}")),
                }
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn no_enum_of_any_program_has_two_variants_spelled_the_same() {
    let mut clashes = Vec::new();
    for program in every() {
        let schema = founding::schema(program).unwrap();
        for (declaration, definition) in schema.definitions() {
            let borsh::schema::Definition::Enum { variants, .. } = definition else {
                continue;
            };
            let mut seen = std::collections::BTreeSet::new();
            for (_, name, _) in variants {
                if !seen.insert(borsh_json::spelled(name)) {
                    clashes.push(format!("{program} {declaration}: {name}"));
                }
            }
        }
    }
    assert!(clashes.is_empty(), "{clashes:#?}");
}

const EXAMPLE_NETWORK: &str = "example-0a1b2c3d/";

fn linked(text: &str) -> impl Iterator<Item = &str> {
    text.split("duck://").skip(1)
}

#[test]
fn no_link_a_program_publishes_names_a_network_that_exists() {
    let mut named = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let written = section(&interface, &founding::tools(program).unwrap()).unwrap();
        let told = String::from_utf8(written).unwrap();
        let elsewhere = linked(&told).filter(|link| !link.starts_with(EXAMPLE_NETWORK));
        named.extend(
            elsewhere
                .filter(|link| link.starts_with(|first: char| first.is_ascii_alphanumeric()))
                .map(|link| format!("{program}: {}", link.chars().take(60).collect::<String>())),
        );
    }
    assert!(named.is_empty(), "{named:#?}");
}

const NAMES_ANOTHER_THING: [&str; 8] = [
    "kind", "name", "place", "port", "provider", "role", "roles", "wire",
];

fn misnamed(
    example: &Value,
    field: &str,
    own: &str,
    run: &BTreeSet<String>,
    found: &mut Vec<String>,
) {
    match example {
        Value::String(text) => {
            let path = text
                .strip_prefix("duck://")
                .and_then(|link| link.split_once('/'))
                .map_or(text.as_str(), |(_, path)| path);
            let first = path.split('/').next().unwrap_or_default();
            let short = !run.contains(first)
                && run
                    .iter()
                    .any(|id| id.contains('/') && founding::catalog::crate_of(id) == first);
            let names_a_program = !text.is_empty() && !NAMES_ANOTHER_THING.contains(&field);
            let unrun = field == "program" && text != own && !run.contains(text);
            if names_a_program && (short || unrun) {
                found.push(format!("{field}: {text}"));
            }
        }
        Value::Array(items) => {
            let mut owner = false;
            for item in items {
                if !owner {
                    misnamed(item, field, own, run, found);
                }
                owner = item
                    .as_str()
                    .is_some_and(|text| text.starts_with('@') && !text.contains('/'));
            }
        }
        Value::Object(fields) => fields
            .iter()
            .for_each(|(field, value)| misnamed(value, field, own, run, found)),
        _ => {}
    }
}

#[test]
fn every_example_names_another_program_as_a_founding_runs_it() {
    let run: BTreeSet<String> = founding::catalog::offers(founding::CATALOG)
        .unwrap()
        .into_iter()
        .map(|offer| offer.id)
        .collect();
    let mut wrong = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let told = section(&interface, &founding::tools(program).unwrap()).unwrap();
        let told: Value = serde_json::from_slice(&told).unwrap();
        let own = format!("ducktape-industries/{program}");
        for side in ["ops", "queries"] {
            for (name, variant) in told[side].as_object().into_iter().flatten() {
                let mut found = Vec::new();
                misnamed(&variant["example"], "", &own, &run, &mut found);
                if !found.is_empty() {
                    wrong.push(format!("{program} {side} {name}: {found:?}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "an example is sent as it stands, so it names a program by its whole id: {wrong:#?}"
    );
}
