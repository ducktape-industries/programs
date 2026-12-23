//! Each table a program keeps is in its interface, so schema-diff sees a row type that drops a
//! variant, and is named by the program's own crates alone, so the program may move it. The programs
//! on `NOT_YET_DECLARING_TABLES` keep tables their interface doesn't name yet.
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

const READ_AS_STORED: [(&str, &str); 7] = [
    ("halo", "HEARS"),
    ("halo", "NODES"),
    ("halo", "PLACED_FOR"),
    ("halo", "TERMS"),
    ("identity", "DEVICES"),
    ("identity", "OF_KEY"),
    ("programs", "ROLES"),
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

fn named(files: &[PathBuf]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(file).unwrap();
        for declared in text.split("pub const ").skip(1) {
            let Some((declared, _)) = declared.split_once(';') else {
                continue;
            };
            let table = declared.contains("::new(\"");
            if let Some((name, _)) = declared.split_once(':').filter(|_| table) {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !letter.is_alphanumeric() && letter != '_')
}

fn taken<'a>(text: &'a str, of: &str) -> Vec<&'a str> {
    let path = format!("{of}::");
    let mut items = Vec::new();
    for (at, _) in text.match_indices(&path) {
        let within = text[..at].ends_with(|letter: char| letter.is_alphanumeric() || letter == '_');
        if within {
            continue;
        }
        let rest = &text[at + path.len()..];
        let rest = rest.strip_prefix("tables::").unwrap_or(rest);
        match rest.strip_prefix('{') {
            Some(group) => items.extend(words(group.split(';').next().unwrap_or_default())),
            None => items.extend(words(rest).next()),
        }
    }
    items
}

#[test]
fn a_programs_tables_are_named_by_its_own_crates_alone() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut readers = Vec::new();
    for group in fs::read_dir(&crates).unwrap() {
        let group = group.unwrap().path();
        if !group.ends_with("vendor") {
            sources(&group, &mut readers);
        }
    }
    let texts: Vec<(PathBuf, String)> = (readers.into_iter())
        .map(|file| (file.clone(), fs::read_to_string(file).unwrap()))
        .collect();
    let mut found = BTreeSet::new();
    for program in programs() {
        let node_half = crates.join(format!("halo-extension-{program}"));
        let homes: Vec<PathBuf> = ([folder(program), node_half].into_iter())
            .filter(|home| home.is_dir())
            .collect();
        let mut own = Vec::new();
        for home in &homes {
            sources(home, &mut own);
        }
        let mut tables = named(&own);
        tables.insert("tables".to_owned());
        tables.retain(|table| !READ_AS_STORED.contains(&(program, table)));
        let name = program.replace('-', "_");
        for of in [format!("{name}_contract"), name] {
            let elsewhere =
                |(file, _): &&(PathBuf, String)| !homes.iter().any(|home| file.starts_with(home));
            for (file, text) in texts.iter().filter(elsewhere) {
                let takes = taken(text, &of)
                    .into_iter()
                    .filter(|item| tables.contains(*item));
                let at = file.strip_prefix(&crates).unwrap().display();
                found.extend(takes.map(|item| format!("{at}: {of}::{item}")));
            }
        }
    }
    assert!(
        found.is_empty(),
        "ask the program instead of naming where it keeps its rows (docs/roles.md, \"Rows read as they are stored\"): {found:#?}"
    );
}
