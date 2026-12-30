//! Each table a program keeps is in its interface, so schema-diff sees a row type that drops a
//! variant, and is named by the program's own crates alone, so the program may move it.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use program::schema::{returned, roots};

const READ_AS_STORED: [(&str, &str); 16] = [
    ("halo", "ACCEPTS"),
    ("halo", "APPROVED"),
    ("halo", "COORDINATORS"),
    ("halo", "GRANTS"),
    ("halo", "HEARS"),
    ("halo", "NODES"),
    ("halo", "OWNER_GRANTS"),
    ("halo", "PLACED_FOR"),
    ("halo", "TERMS"),
    ("halo", "UNRUNNABLE"),
    ("identity", "ACCOUNTS"),
    ("identity", "ANSWERS"),
    ("identity", "DEVICES"),
    ("identity", "OF_KEY"),
    ("programs", "PROGRAMS"),
    ("programs", "ROLES"),
];

// A library these link for what it asks halo, whose queue they do not keep: a row of it one of them
// wrote fails its own MockChain tests.
const KEEPS_NO_ROW_OF: [(&str, &str); 5] = [
    ("forge-sync", "halo-queue"),
    ("metrics", "halo-queue"),
    ("secrets", "halo-queue"),
    ("storage-bucket", "halo-queue"),
    ("storage-folder", "halo-queue"),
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

// The crates under crates/lib that the crate in `folder` links, and those they link: a table one of
// them keeps is a table of the program.
fn libraries(folder: &Path, found: &mut BTreeSet<PathBuf>) {
    let lib = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../lib")
        .canonicalize()
        .unwrap();
    let manifest = fs::read_to_string(folder.join("Cargo.toml")).unwrap();
    let manifest: toml::Table = manifest.parse().unwrap();
    let Some(linked) = manifest.get("dependencies").and_then(|all| all.as_table()) else {
        return;
    };
    for path in linked.values().filter_map(|one| one.get("path")?.as_str()) {
        let linked = folder.join(path).canonicalize().unwrap();
        if linked.starts_with(&lib) && found.insert(linked.clone()) {
            libraries(&linked, found);
        }
    }
}

fn kept(program: &str) -> BTreeSet<String> {
    let mut linked = BTreeSet::new();
    libraries(&folder(program), &mut linked);
    let mut files = Vec::new();
    sources(&folder(program).join("src"), &mut files);
    sources(&contract(program).join("src"), &mut files);
    linked.retain(|library| {
        !KEEPS_NO_ROW_OF
            .iter()
            .any(|(named, unkept)| *named == program && library.ends_with(unkept))
    });
    for library in linked {
        sources(&library.join("src"), &mut files);
    }
    let mut tables = BTreeSet::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap();
        for opening in [
            "Map::new(\"",
            "Set::new(\"",
            "Item::new(\"",
            "Renamed::new(\"",
        ] {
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
        "name each table in the program's TABLES (store's Map::table, Item::table), a library's by the list it exports (program::schema::joined): {undeclared:?}"
    );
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
        let before = &text[..at];
        let before = before.strip_suffix("::").unwrap_or(before);
        let within = before.ends_with(|letter: char| letter.is_alphanumeric() || letter == '_');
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
fn a_module_that_shares_a_crates_name_is_no_such_crate() {
    let text = "crate::pages::ROWS, my_pages::ROWS, ::pages::SHOWN; use pages::KEPT;";
    assert_eq!(taken(text, "pages"), ["SHOWN", "KEPT"]);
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
