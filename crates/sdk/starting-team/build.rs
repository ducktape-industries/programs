//! Writes the team the pack seeds, read from it: `ONBOARDING` from onboarding.toml with its prompts,
//! faces and tools.

use std::fmt::Write as _;
use std::path::Path;

const PACK: &str = "../founding";
const ONBOARDING: &str = "../founding/onboarding.toml";
const LOOKS: [(&str, &str); 6] = [
    ("Asleep", "asleep"),
    ("Working", "working"),
    ("WorkingOn", "working-on"),
    ("Asking", "asking"),
    ("Glad", "glad"),
    ("Stuck", "stuck"),
];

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

/// The face in `folder` as Rust: its avatar and its picture for each look, each copied to `OUT_DIR`.
fn face(folder: &str) -> String {
    let kept = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let picture = |named: &str| {
        let path = format!("{PACK}/{folder}/{named}.webp");
        println!("cargo::rerun-if-changed={path}");
        let copy = format!("/{}-{named}.webp", folder.replace('/', "-"));
        std::fs::copy(&path, format!("{kept}{copy}"))
            .unwrap_or_else(|error| panic!("the pack's {path}: {error}"));
        format!("include_bytes!(concat!(env!(\"OUT_DIR\"), {copy:?}))")
    };
    let looks = LOOKS.map(|(look, named)| format!("(identity::Look::{look}, {})", picture(named)));
    format!(
        "Face {{ avatar: {}, looks: &[{}] }}",
        picture("avatar"),
        looks.join(", ")
    )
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
        "pub const ONBOARDING: Onboarding = Onboarding {{ folder: {:?}, room: {:?}, rooms: &{:?}, max_tokens: {max_tokens}, members: &[",
        word(&manifest, "folder"),
        word(&manifest, "room"),
        words(&manifest, "rooms"),
    )
    .expect("a string takes a write");
    for member in rows(&manifest, "members") {
        let said = |key: &str| {
            let said = member.get(key).and_then(toml::Value::as_bool);
            said.unwrap_or_default()
        };
        let prompt = read(&format!("{PACK}/{}", word(member, "prompt")));
        writeln!(
            out,
            "    Seeded {{ name: {:?}, about: {:?}, prompt: {prompt:?}, face: {}, listen: &{:?}, single_conversation: {}, woken: {} }},",
            word(member, "name"),
            word(member, "about"),
            face(word(member, "face")),
            words(member, "listen"),
            said("single_conversation"),
            said("woken"),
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
    onboarding(&mut out);
    let dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&dir).join("pack.rs"), out).expect("OUT_DIR takes pack.rs");
    sentences::build();
}
