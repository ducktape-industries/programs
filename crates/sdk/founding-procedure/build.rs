//! Writes what the founding offers and seeds, read from the pack: `FOUNDED` from founding.toml and
//! catalog.toml, `INTRODUCTION` from the anchors file FOUNDING_ANCHORS names, and `ONBOARDING` from onboarding.toml with its prompts and tools.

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

fn founded(out: &mut String) {
    let catalog = table(CATALOG);
    let founding = table(FOUNDING);
    let programs = rows(&founding, "programs").into_iter();
    let programs = programs.map(|row| word(row, "id"));
    let views = rows(&founding, "views").into_iter();
    let views = views.map(|row| word(row, "name"));
    let offered = rows(&catalog, "programs");
    let offered = |id: &&str| offered.iter().any(|row| word(row, "id") == *id);
    let founded: Vec<&str> = programs.chain(views).filter(offered).collect();
    writeln!(out, "pub const FOUNDED: &[&str] = &{founded:?};").expect("a string takes a write");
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

fn introduction(out: &mut String) {
    println!("cargo::rerun-if-env-changed=FOUNDING_ANCHORS");
    let anchors = match std::env::var("FOUNDING_ANCHORS") {
        Ok(file) if !file.is_empty() => table(&file),
        _ => toml::Table::new(),
    };
    let candidates = rows(&anchors, "offered");
    let mut marked = candidates
        .into_iter()
        .filter(|row| row.contains_key("bootstrap"));
    let contact = marked.next().map(|offer| {
        let id = word(offer, "network");
        let keys: Vec<u8> = (0..id.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&id[i..i + 2], 16).expect("a network id is hex"))
            .collect();
        (keys, word(offer, "bootstrap"))
    });
    assert!(
        marked.next().is_none(),
        "the pack has one founding introduction"
    );
    writeln!(
        out,
        "pub const INTRODUCTION: Option<([u8; 32], &str)> = {contact:?};"
    )
    .expect("a string takes a write");
}

fn main() {
    let mut out = String::new();
    founded(&mut out);
    introduction(&mut out);
    onboarding(&mut out);
    let dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&dir).join("pack.rs"), out).expect("OUT_DIR takes pack.rs");
}
