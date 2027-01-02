//! Writes founding's program lists (`lists.rs`, which lib.rs includes), its schema and guide tables
//! (`interfaces.rs`, which schema.rs includes) and how each program sits on a mock chain (`seats.rs`,
//! which tests/first_block.rs includes) from the crates' own folders: src/derive.rs.

#[path = "../sdk/pack/src/catalog.rs"]
mod catalog;
#[path = "src/derive.rs"]
mod derive;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(why) = run() {
        panic!("{why}");
    }
}

fn run() -> Result<(), String> {
    let here =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("cargo set no CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo set no OUT_DIR")?);
    let crates = here.join("..");
    let found = derive::read(&crates)?;
    let founding = text(&here.join("founding.toml"))?;
    let catalog = text(&here.join("catalog.toml"))?;
    let offers = catalog::offers(&catalog)?;
    let outside: Vec<&str> = offers
        .iter()
        .filter(|offer| offer.packed.is_some())
        .map(catalog::Offer::program)
        .collect();
    let crate_of = |id: &str| {
        let offered = offers.iter().find(|offer| offer.id == id);
        let runs = offered.map_or(catalog::crate_of(id), catalog::Offer::program);
        runs.to_owned()
    };
    let mut founded = derive::founded(&founding, crate_of)?;
    founded.retain(|name| !outside.contains(&name.as_str()));
    for (at, seat, optional, each) in [
        ("", "founding", false, "each program and role"),
        (
            "program-parts",
            "program-parts",
            true,
            "each program with `optional = true`",
        ),
    ] {
        let manifest = here.join(at).join("Cargo.toml");
        let unlinked = derive::unlinked(&found, &text(&manifest)?, optional)
            .map_err(|why| format!("{}: {why}", manifest.display()))?;
        if !unlinked.is_empty() {
            return Err(format!(
                "{seat} reads a schema from its crate, so {} links {each}; it lacks {}",
                manifest.display(),
                unlinked.join(", ")
            ));
        }
    }
    let workspace = crates.join("..");
    let examples = workspace.join("examples");
    let coupled = derive::coupled(&[&crates, &examples], &[&workspace, &examples])?;
    if !coupled.is_empty() {
        return Err(format!(
            "a program is asked by its role's crate, by a trait or by its contract crate, its folder's contract/, which any program that honours it can stand behind; its code is linked by its own crates, by {} and by tests' [dev-dependencies]: {}",
            derive::SEATS.join(", "),
            coupled.join(", ")
        ));
    }
    let lists = derive::lists(&found, &founded)?;
    catalog::written(&catalog, &founding, true, |_| true, &[])?;
    catalog::founded_in_roles("founding.toml", &founding, &[])?;
    let unanswered = catalog::unanswered(&catalog, found.programs.iter().map(String::as_str))?;
    if !unanswered.is_empty() {
        return Err(format!(
            "catalog.toml offers each program built here, or leaves it out ([[left_out]]) and says why: {}",
            unanswered.join("; ")
        ));
    }
    let unbuilt = offers.iter().find(|offer| {
        let built_here = offer.view.is_none() && offer.packed.is_none();
        built_here && !found.programs.contains(offer.program())
    });
    if let Some(offer) = unbuilt {
        return Err(format!(
            "catalog.toml offers {}, whose code (`runs`, else its name) is no program crate under crates/system or crates/app",
            offer.id
        ));
    }
    let programs: Vec<String> = found.programs.iter().cloned().collect();
    let lists = derive::rust(&lists) + &derive::homes(&found, &crates)?;
    fs::write(out.join("lists.rs"), lists).map_err(|why| format!("lists.rs: {why}"))?;
    let shared = text(&workspace.join("Cargo.toml"))?;
    let reads = derive::reads(&found, &shared, &workspace)?;
    let views = derive::founded_views(&founding)?;
    if let Some(why) = derive::reads_the_absent(&found, &reads, &founded, &views) {
        return Err(why);
    }
    let interfaces = derive::interfaces(&programs)
        + &derive::roles_interfaces(&found.roles)
        + &derive::guides(&found.guides);
    fs::write(out.join("interfaces.rs"), interfaces)
        .map_err(|why| format!("interfaces.rs: {why}"))?;
    fs::write(out.join("seats.rs"), derive::seats(&found)?)
        .map_err(|why| format!("seats.rs: {why}"))?;
    for folder in [&crates, &examples] {
        println!("cargo::rerun-if-changed={}", folder.display());
    }
    println!(
        "cargo::rerun-if-changed={}",
        workspace.join("Cargo.toml").display()
    );
    for file in [
        "founding.toml",
        "catalog.toml",
        "Cargo.toml",
        "src/derive.rs",
        "../sdk/pack/src/catalog.rs",
    ] {
        println!("cargo::rerun-if-changed={file}");
    }
    Ok(())
}

fn text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))
}
