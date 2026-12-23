//! A founding, from files alone: its config (founding.toml, catalog.toml, each params file they name
//! and whatever else it carries) and the packed code of each program and view it offers: `built` holds
//! its own repository's, `packed` those its catalog says are packed elsewhere. Each names the commit it
//! was built from: a program founded without one could be replaced by code of any origin. What a
//! program needs beside it and what its node code is granted, its own code states (`Program::REQUIRES`).
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use borsh::BorshDeserialize;
use halo_contract::{Genesis, Grants};
use program::requires::{self, Stated};
use toml::{Table, Value};

use crate::catalog::{self, Needed, Needs, Offer};
use crate::{Result, SOURCE_SECTION, section, validate};

pub const FOUNDING: &str = "founding.toml";
pub const CATALOG: &str = "catalog.toml";

pub fn found(config: &Path, built: &Path, packed: &[PathBuf], out: &Path) -> Result<()> {
    let text = |name: &str| {
        let path = config.join(name);
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let (founding, catalog) = (text(FOUNDING)?, text(CATALOG)?);
    let code = |offer: &Offer| {
        let held = |folder: &Path| Some(folder.join(offer.code())).filter(|path| path.is_file());
        match offer.packed {
            None => held(built),
            Some(_) => packed.iter().find_map(|folder| held(folder)),
        }
    };
    let mut held = BTreeMap::new();
    let mut stated = Vec::new();
    for offer in catalog::offers(&catalog)? {
        let Some(path) = code(&offer) else {
            continue;
        };
        let at = |why: String| format!("{}: {why}", path.display());
        let bytes = fs::read(&path)?;
        checked(&offer, &bytes).map_err(|why| at(why.to_string()))?;
        if let Some(section) = section(&bytes, parts::REQUIRES.section)? {
            let states = requires::read(&section).map_err(|refusal| at(refusal.message))?;
            stated.push((offer.id.clone(), states));
        }
        held.insert(offer.id.clone(), (offer.code(), bytes));
    }
    let every = !packed.is_empty();
    let here = |offer: &Offer| held.contains_key(&offer.id);
    let written = catalog::written(&catalog, &founding, every, here, &needs(&stated))?;
    named(config, &written)?;
    named(config, &founding)?;
    copied(config, out)?;
    grant(&founding, config, out, &stated)?;
    for (file, bytes) in held.values() {
        fs::write(out.join(file), bytes)?;
    }
    fs::write(out.join(CATALOG), written)?;
    Ok(())
}

fn checked(offer: &Offer, code: &[u8]) -> Result<()> {
    validate(code)?;
    if offer.view.is_none() && section(code, parts::SCHEMA.section)?.is_none() {
        return Err("the code is not packed: it carries no interface".into());
    }
    if section(code, SOURCE_SECTION)?.is_none() {
        return Err("it names no commit it was built from: pack it with REPO naming its repository, from a checkout git sees no change in".into());
    }
    Ok(())
}

pub fn needs(stated: &[(String, Stated)]) -> Needs {
    let needs = |(id, stated): &(String, Stated)| {
        let needed = Needed {
            programs: stated.programs.clone(),
            roles: stated.roles.clone(),
        };
        (id.clone(), needed)
    };
    stated.iter().map(needs).collect()
}

// halo's params with every program's grants, as its code states them: a program added later needs no
// vote for them. The config's name lanes alone, so no list beside the code can say otherwise.
pub fn granted(lanes: Genesis, stated: &[(String, Stated)]) -> Result<Genesis> {
    if !(lanes.grants.is_empty() && lanes.optional.is_empty()) {
        return Err(
            "halo's params name grants, which each program's code states (Program::REQUIRES)"
                .into(),
        );
    }
    let mut genesis = lanes;
    for (id, stated) in stated {
        let Some(halo) = stated.halo.clone() else {
            continue;
        };
        let row = Grants {
            grants: halo.grants,
            targets: halo.targets,
        };
        genesis.grants.push((id.clone(), row));
        if !halo.optional.is_empty() {
            genesis.optional.push((id.clone(), halo.optional));
        }
    }
    Ok(genesis)
}

fn grant(founding: &str, config: &Path, out: &Path, stated: &[(String, Stated)]) -> Result<()> {
    let founding: Table = toml::from_str(founding)?;
    let programs = founding.get("programs").and_then(Value::as_array);
    let halo = programs.into_iter().flatten().find(|program| {
        let roles = program.get("roles").and_then(Value::as_array);
        let mut roles = roles.into_iter().flatten().filter_map(Value::as_str);
        roles.any(|role| role == abi::role::HALO)
    });
    let params = halo.and_then(|halo| halo.get("params")?.as_str());
    let Some(params) = params else {
        return Ok(());
    };
    let bytes = fs::read(config.join(params))?;
    let mut rest = bytes.as_slice();
    let lanes = Genesis::deserialize(&mut rest).map_err(|why| format!("{params}: {why}"))?;
    let mut written = abi::encode(&granted(lanes, stated)?);
    written.extend_from_slice(rest);
    fs::write(out.join(params), written)?;
    Ok(())
}

fn named(config: &Path, text: &str) -> Result<()> {
    let table: Table = toml::from_str(text)?;
    let programs = table.get("programs").and_then(Value::as_array);
    for program in programs.into_iter().flatten() {
        let params = program.get("params").and_then(Value::as_str);
        if let Some(params) = params.filter(|params| !config.join(params).is_file()) {
            let id = program
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            return Err(format!(
                "{id}'s params are {params}, which {} does not hold",
                config.display()
            )
            .into());
        }
    }
    Ok(())
}

fn copied(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        match entry.file_type()?.is_dir() {
            true => copied(&entry.path(), &target)?,
            false => drop(fs::copy(entry.path(), target)?),
        }
    }
    Ok(())
}
