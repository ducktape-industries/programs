//! Writes what the founding offers, read from the pack: `FOUNDED` from founding.toml and
//! catalog.toml, and `RECOMMENDED` and `PUBLIC_LINKS` from the anchors file FOUNDING_ANCHORS names.

use std::fmt::Write as _;
use std::path::Path;

const CATALOG: &str = "../founding/catalog.toml";
const FOUNDING: &str = "../founding/founding.toml";
const UPDATES: &str = "crosspond/release";
const MESSAGING: &str = "crosspond/messaging";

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
            let ports: Vec<&str> = (ports.into_iter().flatten())
                .filter_map(toml::Value::as_str)
                .collect();
            assert!(
                ports.contains(&UPDATES),
                "the network a pack recommends is offered with {UPDATES}, by which its updates come"
            );
            assert!(
                !ports.contains(&MESSAGING),
                "the network a pack recommends is offered without {MESSAGING}: it lets everyone there write here and ask agents at the founder's cost, so the founder turns it on by itself"
            );
            format!(
                "Some(Recommended {{ network: {:?}, name: {:?}, origin: {:?} }})",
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

fn main() {
    let mut out = String::new();
    founded(&mut out);
    let anchors = anchors();
    recommended(&mut out, &anchors);
    public_links(&mut out, &anchors);
    let dir = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&dir).join("pack.rs"), out).expect("OUT_DIR takes pack.rs");
    sentences::build();
}
