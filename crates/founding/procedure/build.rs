//! Writes what the founding offers, read from the pack: `FOUNDED` from founding.toml and
//! catalog.toml, and `RECOMMENDED` and `PUBLIC_LINKS` from the anchors file FOUNDING_ANCHORS names. Beside them
//! `PICTURES`, each picture of the tutorials by its name, as pictures/<language>/<name>.webp draws it in each.

use std::fmt::Write as _;
use std::path::Path;

const CATALOG: &str = "../catalog.toml";
const FOUNDING: &str = "../founding.toml";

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
    let views = rows(&founding, "blobs").into_iter();
    let views = views.map(|row| word(row, "name"));
    let offered = rows(&catalog, "programs");
    let offered = |id: &&str| offered.iter().any(|row| word(row, "id") == *id);
    let founded: Vec<&str> = programs.chain(views).filter(offered).collect();
    writeln!(out, "pub const FOUNDED: &[&str] = &{founded:?};").expect("a string takes a write");
}

fn bytes(hex: &str) -> Vec<u8> {
    let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).expect("ids and keys are hex");
    (0..hex.len()).step_by(2).map(byte).collect()
}

fn anchors() -> toml::Table {
    println!("cargo::rerun-if-env-changed=FOUNDING_ANCHORS");
    match std::env::var("FOUNDING_ANCHORS") {
        Ok(file) if !file.is_empty() => table(&file),
        _ => toml::Table::new(),
    }
}

fn recommended(out: &mut String, anchors: &toml::Table) {
    let candidates = rows(anchors, "offered");
    let mut marked = candidates
        .into_iter()
        .filter(|row| row.contains_key("bootstrap"));
    let recommended = match marked.next() {
        Some(offer) => {
            let ports = offer.get("ports").and_then(toml::Value::as_array);
            assert!(
                ports.is_none_or(Vec::is_empty),
                "the network a pack recommends is offered with no `ports`: the tutorials say that connecting alone opens nothing, and each of their switches takes the role it needs"
            );
            let code = offer.get("code").and_then(toml::Value::as_str);
            format!(
                "Some(Recommended {{ network: {:?}, name: {:?}, origin: {:?}, code: {code:?} }})",
                bytes(word(offer, "network")),
                word(offer, "name"),
                word(offer, "bootstrap"),
            )
        }
        None => "None".to_owned(),
    };
    assert!(
        marked.next().is_none(),
        "a pack recommends one network to every founder"
    );
    writeln!(
        out,
        "pub const RECOMMENDED: Option<Recommended> = {recommended};"
    )
    .expect("a string takes a write");
}

fn public_links(out: &mut String, anchors: &toml::Table) {
    let links = match anchors.get("public_links") {
        Some(links) => {
            let named = |key: &str| {
                let named = links.get(key).and_then(toml::Value::as_str);
                named.unwrap_or_else(|| panic!("[public_links] names its {key} as text"))
            };
            let page = named("page");
            let through = bytes(named("through"));
            format!("Some(PublicLinks {{ page: {page:?}, through: {through:?} }})")
        }
        None => "None".to_owned(),
    };
    writeln!(
        out,
        "pub const PUBLIC_LINKS: Option<PublicLinks> = {links};"
    )
    .expect("a string takes a write");
}

/// The names of the files in `dir`, less `ending`.
fn files(dir: &str, ending: &str) -> Vec<String> {
    println!("cargo::rerun-if-changed={dir}");
    let held = std::fs::read_dir(dir).unwrap_or_else(|error| panic!("{dir}: {error}"));
    let named = held.map(|entry| entry.expect("a folder lists its files").file_name());
    let named = named.filter_map(|name| Some(name.to_str()?.strip_suffix(ending)?.to_owned()));
    let mut named: Vec<String> = named.collect();
    named.sort_unstable();
    named
}

fn pictures(out: &mut String) {
    let languages = files("pack", ".json");
    let drawn = |language: &str| files(&format!("pictures/{language}"), ".webp");
    let names = drawn(&languages[0]);
    for language in &languages {
        assert_eq!(drawn(language), names, "pictures/{language} draws each");
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let rows = names.iter().map(|name| {
        let held = languages.iter().map(|language| {
            let path = format!("{root}/pictures/{language}/{name}.webp");
            format!("({language:?}, include_bytes!({path:?}))")
        });
        format!("({name:?}, &[{}])", held.collect::<Vec<_>>().join(", "))
    });
    let rows = rows.collect::<Vec<_>>().join(", ");
    writeln!(out, "pub const PICTURES: &[Picture] = &[{rows}];").expect("a string takes a write");
}

fn main() {
    let mut out = String::new();
    pictures(&mut out);
    founded(&mut out);
    let anchors = anchors();
    recommended(&mut out, &anchors);
    public_links(&mut out, &anchors);
    let dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&dir).join("pack.rs"), out).expect("OUT_DIR takes pack.rs");
    sentences::build();
}
