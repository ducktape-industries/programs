//! Each table a program keeps is in its interface, so schema-diff sees a row type that drops a
//! variant. The programs on `NOT_YET_DECLARING_TABLES` keep tables their interface doesn't name yet.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use program::schema::{returned, roots};

const NOT_YET_DECLARING_TABLES: [&str; 18] = [
    "access",
    "actions",
    "actions-pods",
    "activity",
    "attribution",
    "awaits",
    "crosspond",
    "egress",
    "files",
    "forge",
    "halo",
    "identity",
    "ownership",
    "programs",
    "scheduler",
    "speech",
    "valset",
    "wake",
];

fn programs() -> Vec<&'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
        .collect()
}

fn folder(program: &str) -> PathBuf {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let chain = crates
        .join(format!("halo-extension-{program}"))
        .join("chain");
    ["app", "system"]
        .iter()
        .map(|group| crates.join(group).join(program))
        .chain([chain])
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| {
            panic!("{program} has no crate folder under crates/app, crates/system or an extension's chain")
        })
}

fn contract(program: &str) -> PathBuf {
    let (_, folder) = founding::CONTRACTS
        .iter()
        .find(|(name, _)| *name == program)
        .unwrap_or_else(|| panic!("{program} has no contract crate"));
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(folder)
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let holds_tests = name == "tests" || name == "tests.rs";
        if holds_tests {
            continue;
        }
        if path.is_dir() {
            sources(&path, found);
        } else if name.ends_with(".rs") {
            found.push(path);
        }
    }
}

fn kept(program: &str) -> BTreeSet<String> {
    let mut files = Vec::new();
    sources(&folder(program).join("src"), &mut files);
    sources(&contract(program).join("src"), &mut files);
    let mut tables = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for opening in ["Map::new(\"", "Item::new(\""] {
            for (at, _) in text.match_indices(opening) {
                let named = &text[at + opening.len()..];
                if let Some(end) = named.find('"') {
                    tables.insert(named[..end].to_owned());
                }
            }
        }
    }
    tables
}

fn declared(program: &str) -> BTreeSet<String> {
    let schema = founding::schema(program).unwrap();
    let Some(tables) = roots(&schema).and_then(|named| named.tables) else {
        return BTreeSet::new();
    };
    returned(&schema, tables)
        .unwrap_or_default()
        .into_iter()
        .map(|(name, _)| name.to_owned())
        .collect()
}

#[test]
fn every_table_a_program_keeps_is_declared_in_its_interface() {
    let mut undeclared = Vec::new();
    for program in programs() {
        let not_yet = NOT_YET_DECLARING_TABLES.contains(&program);
        if not_yet {
            continue;
        }
        let missing: Vec<String> = kept(program)
            .difference(&declared(program))
            .cloned()
            .collect();
        if !missing.is_empty() {
            undeclared.push(format!("{program}: {}", missing.join(", ")));
        }
    }
    assert!(
        undeclared.is_empty(),
        "name each table in the program's TABLES (store's Map::table, Item::table): {undeclared:?}"
    );
}

#[test]
fn a_program_on_the_not_yet_list_keeps_tables_and_declares_none() {
    let every = programs();
    for program in NOT_YET_DECLARING_TABLES {
        assert!(
            every.contains(&program),
            "{program} is no program: take it off NOT_YET_DECLARING_TABLES"
        );
        assert!(
            !kept(program).is_empty(),
            "{program} keeps no table: take it off NOT_YET_DECLARING_TABLES"
        );
        assert!(
            declared(program).is_empty(),
            "{program} declares its tables: take it off NOT_YET_DECLARING_TABLES"
        );
    }
}
