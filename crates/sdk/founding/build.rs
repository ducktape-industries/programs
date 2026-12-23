//! Writes founding's program lists (`lists.rs`, which lib.rs includes), its schema and calls tables
//! (`interfaces.rs`, which schema.rs includes) and how each program sits on a mock chain (`seats.rs`,
//! which tests/first_block.rs includes) from the crates' own folders: src/derive.rs.

#[path = "src/catalog.rs"]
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
    let crates = here.join("../..");
    let found = derive::read(&crates)?;
    let founded = derive::founded(&text(&here.join("founding.toml"))?)?;
    let unlinked = derive::unlinked(&found, &text(&here.join("Cargo.toml"))?)?;
    if !unlinked.is_empty() {
        return Err(format!(
            "founding reads every program's schema from its crate, so crates/sdk/founding/Cargo.toml links each; it lacks {}",
            unlinked.join(", ")
        ));
    }
    let workspace = crates.join("..");
    let examples = workspace.join("examples");
    let coupled = derive::coupled(&[&crates, &examples], &[&workspace, &examples])?;
    if !coupled.is_empty() {
        return Err(format!(
            "a program is spoken to by its contract crate, its folder's contract/, which any program that honours it can stand behind; its code is linked by its own crates, by {} and by tests' [dev-dependencies]: {}",
            derive::SEATS.join(" and "),
            coupled.join(", ")
        ));
    }
    let lists = derive::lists(&found, &founded)?;
    let catalog = text(&here.join("catalog.toml"))?;
    let unstated = catalog::Needs::new();
    catalog::written(
        &catalog,
        &text(&here.join("founding.toml"))?,
        true,
        &unstated,
    )?;
    let offers = catalog::offers(&catalog)?;
    let unbuilt = offers.iter().find(|offer| {
        let built_here = offer.view.is_none() && offer.packed.is_none();
        built_here && !found.programs.contains(catalog::crate_of(&offer.id))
    });
    if let Some(offer) = unbuilt {
        return Err(format!(
            "catalog.toml offers {}, which is no program crate under crates/system, crates/app or an extension's chain",
            offer.id
        ));
    }
    let programs: Vec<String> = found.programs.iter().cloned().collect();
    let lists = derive::rust(&lists) + &derive::contracts(&found, &crates)?;
    fs::write(out.join("lists.rs"), lists).map_err(|why| format!("lists.rs: {why}"))?;
    let calls = derive::calls(&found, &text(&workspace.join("Cargo.toml"))?, &workspace)?;
    let reads = derive::reads(&found, &text(&workspace.join("Cargo.toml"))?, &workspace)?;
    let views = derive::founded_views(&text(&here.join("founding.toml"))?)?;
    if let Some(why) = derive::reads_the_absent(&found, &reads, &founded, &views) {
        return Err(why);
    }
    let interfaces =
        derive::interfaces(&programs) + &derive::guides(&found.guides) + &derive::called(&calls);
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
        "src/catalog.rs",
    ] {
        println!("cargo::rerun-if-changed={file}");
    }
    Ok(())
}

fn text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))
}
