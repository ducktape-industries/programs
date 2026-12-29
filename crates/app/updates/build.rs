//! Writes `OFFERED`: each app the catalog of a founding offers, by its id, its title and the line that says
//! what it is for. One with no owner in its id is founded or never added, so it is left out.

use std::path::Path;

const CATALOG: &str = "../../sdk/founding/catalog.toml";

fn word<'a>(row: &'a toml::Value, key: &str) -> &'a str {
    let word = row.get(key).and_then(toml::Value::as_str);
    word.unwrap_or_else(|| panic!("{CATALOG}: an app has no {key}"))
}

fn main() {
    println!("cargo::rerun-if-changed={CATALOG}");
    let catalog = std::fs::read_to_string(CATALOG);
    let catalog = catalog.unwrap_or_else(|error| panic!("{CATALOG}: {error}"));
    let catalog: toml::Table = catalog
        .parse()
        .unwrap_or_else(|error| panic!("{CATALOG} reads as toml: {error}"));
    let apps = catalog["programs"]
        .as_array()
        .expect("the catalog lists apps");
    let apps = apps.iter().filter(|app| word(app, "id").contains('/'));
    let apps = apps.map(|app| (word(app, "id"), word(app, "title"), word(app, "summary")));
    let apps: Vec<(&str, &str, &str)> = apps.collect();
    let offered = format!("const OFFERED: &[(&str, &str, &str)] = &{apps:?};\n");
    let out = std::env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    std::fs::write(Path::new(&out).join("offered.rs"), offered).expect("OUT_DIR takes offered.rs");
}
