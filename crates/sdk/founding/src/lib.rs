//! This repository's programs and the founding they make: packs each program with the view that rides
//! it, and writes the config `pack`'s `found` founds from: founding.toml, catalog.toml, its programs'
//! params and the procedure a node runs (founding.wasm), which has the starting team baked in.

pub mod anchors;

#[cfg(test)]
mod derive;
mod schema;

use std::fs;
use std::path::Path;

use halo_contract::{Class, Founded, Genesis};
use pack::catalog::{crate_of, offers};
use pack::{Built, Source};
use program::requires::Stated;

pub use schema::{answers, calls, guide, name, requires, schema, spoken, tools, write_schemas};

pub type Result<T> = pack::Result<T>;

// The repository this packer is built in, which every program it stamps names.
pub const REPO: &str = "programs";
pub const FOUNDING: &str = include_str!("../founding.toml");
pub const PROCEDURE: &str = "founding_procedure";
pub const CATALOG: &str = include_str!("../catalog.toml");

include!(concat!(env!("OUT_DIR"), "/lists.rs"));

pub fn forge_bounds() -> forge::Bounds {
    forge::Bounds {
        max_objects: 1_000_000,
        max_delta_depth: 64,
        max_object_size: 256 << 20,
        push_walk: 10_000,
        fetch_walk: 1_000_000,
        merge_cost: 1024,
        page_size: 128,
        log_walk: 10_000,
        tree_walk: 1024,
        diff_bytes: 32 << 20,
        blob_bytes: 256 << 10,
        record_bytes: 64 << 10,
    }
}

pub fn ci_runner() -> forge_ci::Params {
    forge_ci::Params {
        runner: Some(forge_ci::runner::Runner {
            program: compute::PROGRAM.to_owned(),
            deliver: compute::TAKES_CHECKS.to_vec(),
        }),
    }
}

pub fn files_roots() -> Vec<files::paths::Root> {
    use files::paths::{Owner, Root};
    vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
        Root {
            name: chat::FILES_ROOT.into(),
            depth: 2,
            owner: Some(Owner::Program(chat::PROGRAM.into())),
        },
        Root {
            name: pages::FILES_ROOT.into(),
            depth: 1,
            owner: Some(Owner::Program(pages::PROGRAM.into())),
        },
    ]
}

// The lanes the node itself answers on; every other is opened by the program it belongs to, and
// each program's grants are its code's to state (`pack::granted`).
pub fn halo_lanes() -> Genesis {
    let lane = |name: &str, cap, pinned| Founded {
        name: name.to_owned(),
        cap,
        pinned,
    };
    Genesis {
        lanes: vec![
            lane("ducktape/blobs", Class::Critical, true),
            lane("ducktape/live", Class::Client, false),
            lane("ducktape/halo", Class::Member, false),
        ],
        grants: Vec::new(),
        optional: Vec::new(),
    }
}

pub fn stated() -> Result<Vec<(String, Stated)>> {
    let states = |id: String| Some((id.clone(), requires(crate_of(&id))?));
    let programs = offers(CATALOG)?
        .into_iter()
        .filter(|offer| offer.view.is_none());
    Ok(programs.filter_map(|offer| states(offer.id)).collect())
}

pub fn offered() -> Result<String> {
    let said = pack::said(&stated()?);
    Ok(pack::catalog::written(
        CATALOG,
        FOUNDING,
        true,
        |_| true,
        &said,
    )?)
}

pub fn founded() -> Result<String> {
    let said = pack::said(&stated()?);
    Ok(pack::catalog::founded_in_roles(
        "founding.toml",
        FOUNDING,
        &said,
    )?)
}

pub fn programs_founding() -> programs::Founding {
    programs::Founding {
        namespaces: vec!["ducktape-industries".into(), "ducktape-labs".into()],
    }
}

// The programs that read a direct room for the member they name, as chat's and conversations' params
// list them: harness, for the agent it runs.
pub fn reader_proxies() -> Vec<abi::ProgramId> {
    vec![harness::PROGRAM.to_owned()]
}

// What a founding of this repository's names beside its programs' code: `anchors` is the file of the
// networks its publisher recommends, and without one it recommends none.
pub fn config(release: &Path, anchors: Option<&Path>, out: &Path) -> Result<()> {
    fs::create_dir_all(out)?;
    let procedure = read(release, PROCEDURE)?;
    pack::validate(&procedure)?;
    fs::write(out.join(abi::founding::FILE), procedure)?;
    fs::write(
        out.join("programs.params"),
        abi::encode(&programs_founding()),
    )?;
    fs::write(out.join("forge.params"), abi::encode(&forge_bounds()))?;
    fs::write(out.join("forge-ci.params"), abi::encode(&ci_runner()))?;
    fs::write(out.join("halo.params"), abi::encode(&halo_lanes()))?;
    fs::write(out.join("files.params"), abi::encode(&files_roots()))?;
    let proxies = abi::encode(&reader_proxies());
    fs::write(out.join("conversations.params"), &proxies)?;
    fs::write(out.join("chat.params"), &proxies)?;
    let anchored = anchors.map(fs::read_to_string).transpose()?;
    let crosspond = anchors::founding(FOUNDING, anchored.as_deref().unwrap_or_default())?;
    fs::write(out.join("crosspond.params"), abi::encode(&crosspond))?;
    fs::write(out.join("founding.toml"), FOUNDING)?;
    fs::write(out.join("catalog.toml"), CATALOG)?;
    Ok(())
}

// Every program and view of this repository its catalog offers, packed into `out`.
pub fn pack_offered(release: &Path, out: &Path, source: &Source) -> Result<()> {
    let offered = offers(CATALOG)?;
    let here = offered.iter().filter(|offer| offer.packed.is_none());
    let programs = here
        .filter(|offer| offer.view.is_none())
        .map(|offer| crate_of(&offer.id));
    let every: Vec<&str> = programs.chain(VIEWS.iter().copied()).collect();
    pack_each(release, out, &every, None, source)
}

pub fn pack_each(
    release: &Path,
    out: &Path,
    named: &[&str],
    view: Option<&str>,
    source: &Source,
) -> Result<()> {
    fs::create_dir_all(out)?;
    for name in named {
        let packed = pack(release, name, view, source)?;
        fs::write(out.join(format!("{name}.wasm")), packed)?;
    }
    Ok(())
}

// The view a founding packs into `program`, or `named` in its place where that rides it too, by the
// module name `make wasm-modules` builds it as; or `program` itself where it is a view a founding
// lists alone. Refused for one no founding holds and for a view that does not ride `program`.
pub fn modules(program: &str, named: Option<&str>) -> Result<Option<&'static str>> {
    if let (Some(view), None) = (view_listed_alone(program), named) {
        return Ok(Some(view));
    }
    let founded = PROGRAMS.iter().any(|(name, _)| *name == program);
    let packed = founded || UNVIEWED.contains(&program) || UNFOUNDED.contains(&program);
    if !packed {
        return Err(format!("{program} is not a program or view a founding packs").into());
    }
    let Some(named) = named else {
        let rides = RIDES.iter().find(|(name, _)| *name == program);
        return Ok(rides.map(|(_, view)| *view));
    };
    let module = named.replace('-', "_");
    let rider = RIDERS
        .iter()
        .find(|(name, view)| *name == program && *view == module);
    let Some((_, view)) = rider else {
        return Err(format!("{named} is not a view that rides {program}").into());
    };
    Ok(Some(view))
}

// One program's or view's code as a founding holds it: what `make wasm-modules` built for it under
// `release`, a program with its warning module and the view that rides it (`view` where one is
// named), stamped with `source`.
pub fn pack(release: &Path, name: &str, view: Option<&str>, source: &Source) -> Result<Vec<u8>> {
    if let (Some(alone), None) = (view_listed_alone(name), view) {
        return pack::embed_source(&read(release, alone)?, source);
    }
    let view = modules(name, view)?.map(|view| release.join(format!("{view}.wasm")));
    let warns = WARNED.contains(&name);
    Built::read(release, name, view.as_deref(), warns)?.pack(Some(source))
}

fn view_listed_alone(name: &str) -> Option<&'static str> {
    let module = name.replace('-', "_");
    VIEWS.iter().copied().find(|view| *view == module)
}

fn read(release: &Path, name: &str) -> Result<Vec<u8>> {
    let path = release.join(format!("{name}.wasm"));
    Ok(fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?)
}
