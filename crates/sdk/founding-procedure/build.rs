//! Writes what the founding offers and seeds, read from the pack: `FOUNDED` from founding.toml and
//! catalog.toml, and `ONBOARDING` from onboarding.toml with its prompts and tools.

use std::fmt::Write as _;
use std::path::Path;

const PACK: &str = "../founding";
const CATALOG: &str = "../founding/catalog.toml";
const FOUNDING: &str = "../founding/founding.toml";
const ONBOARDING: &str = "../founding/onboarding.toml";

fn rows<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
    table
        .get(key)
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .collect()
}

fn word<'a>(table: &'a toml::Table, key: &str) -> &'a str {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
}

fn words<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a str> {
    let listed = table.get(key).and_then(toml::Value::as_array);
    listed
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect()
}

fn read(path: &str) -> String {
    println!("cargo::rerun-if-changed={path}");
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("the pack's {path}: {error}"))
}

fn table(path: &str) -> toml::Table {
    read(path)
        .parse()
        .unwrap_or_else(|error| panic!("{path} reads as toml: {error}"))
}

fn offered(out: &mut String) {
    let catalog = table(CATALOG);
    let founding = table(FOUNDING);
    let programs = rows(&founding, "programs").into_iter();
    let programs = programs.map(|row| (word(row, "id"), words(row, "roles")));
    let views = rows(&founding, "views").into_iter();
    let views = views.map(|row| (word(row, "name"), Vec::new()));
    out.push_str("pub const FOUNDED: &[Offered] = &[\n");
    for (id, roles) in programs.chain(views) {
        let offered = rows(&catalog, "programs");
        let Some(row) = offered.into_iter().find(|row| word(row, "id") == id) else {
            continue;
        };
        writeln!(
            out,
            "    Offered {{ id: {id:?}, title: {:?}, summary: {:?}, roles: &{roles:?}, needs: &{:?} }},",
            word(row, "title"),
            word(row, "summary"),
            words(row, "needs"),
        )
        .expect("a string takes a write");
    }
    out.push_str("];\n");
}

fn onboarding(out: &mut String) {
    let manifest = table(ONBOARDING);
    let max_tokens = manifest
        .get("max_tokens")
        .and_then(toml::Value::as_integer)
        .expect("onboarding.toml names max_tokens");
    let workspace = manifest.get("workspace").and_then(toml::Value::as_table);
    let tools = workspace
        .map(|workspace| word(workspace, "tools"))
        .unwrap_or_default();
    writeln!(
        out,
        "pub const ONBOARDING: Onboarding = Onboarding {{ room: {:?}, rooms: &{:?}, max_tokens: {max_tokens}, members: &[",
        word(&manifest, "room"),
        words(&manifest, "rooms"),
    )
    .expect("a string takes a write");
    for member in rows(&manifest, "members") {
        let single = member
            .get("single_conversation")
            .and_then(toml::Value::as_bool);
        let prompt = read(&format!("{PACK}/{}", word(member, "prompt")));
        writeln!(
            out,
            "    Seeded {{ name: {:?}, prompt: {prompt:?}, listen: &{:?}, single_conversation: {} }},",
            word(member, "name"),
            words(member, "listen"),
            single.unwrap_or_default(),
        )
        .expect("a string takes a write");
    }
    out.push_str("], tools: &[\n");
    let folder = format!("{PACK}/{tools}");
    println!("cargo::rerun-if-changed={folder}");
    let mut named: Vec<(String, String)> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("the pack's {folder}: {error}"))
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let tool = path
                .file_name()?
                .to_str()?
                .strip_suffix(".toml")?
                .to_owned();
            Some((tool, read(path.to_str()?)))
        })
        .collect();
    named.sort();
    for (tool, text) in named {
        writeln!(out, "    ({tool:?}, {text:?}),").expect("a string takes a write");
    }
    out.push_str("] };\n");
}

fn main() {
    let mut out = String::new();
    offered(&mut out);
    onboarding(&mut out);
    let dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&dir).join("pack.rs"), out).expect("OUT_DIR takes pack.rs");
}
