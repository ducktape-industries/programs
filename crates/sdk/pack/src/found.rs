//! A founding, from files alone: its config (founding.toml, catalog.toml, each params file they name
//! and whatever else it carries) and the packed code of each program and view it offers: `built` holds
//! its own repository's, `packed` those its catalog says are packed elsewhere, and `released` those a
//! release channel holds, named by id, each of which stands in place of the other two: a network
//! founded with them can follow that channel, which replaces only code it numbered, so with `released`
//! a founding that runs code from the first block which is not among them is refused. Each names the
//! commit it was built from: a program founded without one could be replaced by code of any origin.
//! What a program needs beside it, what its node code is granted and the roles it fills, its own code
//! states.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use borsh::BorshDeserialize;
use halo_contract::{Genesis, Grants};
use program::requires::{self, Stated};
use toml::{Table, Value};

use crate::catalog::{self, Offer, Said};
use crate::{Result, SOURCE_SECTION, section, validate};

pub const FOUNDING: &str = "founding.toml";
pub const CATALOG: &str = "catalog.toml";

#[derive(Clone, Copy)]
pub struct Codes<'a> {
    pub built: &'a Path,
    pub packed: &'a [PathBuf],
    pub released: Option<&'a Path>,
}

impl Codes<'_> {
    fn of(&self, offer: &Offer) -> Option<PathBuf> {
        let file = |path: PathBuf| Some(path).filter(|path| path.is_file());
        let released = |folder: &Path| file(folder.join(format!("{}.wasm", offer.id)));
        let held = |folder: &Path| file(folder.join(offer.code()));
        self.released
            .and_then(released)
            .or_else(|| match offer.packed {
                None => held(self.built),
                Some(_) => self.packed.iter().find_map(|folder| held(folder)),
            })
    }
}

pub fn found(config: &Path, codes: Codes, out: &Path) -> Result<()> {
    let text = |name: &str| {
        let path = config.join(name);
        fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let (founding, catalog) = (text(FOUNDING)?, text(CATALOG)?);
    let mut held = BTreeMap::new();
    let mut stated = Vec::new();
    let offers = catalog::offers(&catalog)?;
    if let Some(channel) = codes.released {
        numbered(&founding, &offers, channel)?;
    }
    for offer in offers {
        let Some(path) = codes.of(&offer) else {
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
    let every = !codes.packed.is_empty();
    let here = |offer: &Offer| held.contains_key(&offer.id);
    let said = said(&stated);
    let written = catalog::written(&catalog, &founding, every, here, &said)?;
    named(config, &written)?;
    named(config, &founding)?;
    copied(config, out)?;
    for (file, text) in foundings(config)? {
        let founded = catalog::founded_in_roles(&file, &text, &said)?;
        fs::write(out.join(file), founded)?;
    }
    grant(&founding, config, out, &stated, &said)?;
    for (file, bytes) in held.values() {
        fs::write(out.join(file), bytes)?;
    }
    fs::write(out.join(CATALOG), written)?;
    Ok(())
}

fn numbered(founding: &str, offers: &[Offer], channel: &Path) -> Result<()> {
    let founding: Table = toml::from_str(founding)?;
    let named = |list: &str, key: &str| -> Vec<String> {
        let rows = founding.get(list).and_then(Value::as_array);
        let rows = rows.into_iter().flatten();
        let names = rows.filter_map(|row| row.get(key)?.as_str());
        names.map(str::to_owned).collect()
    };
    let run = [named("programs", "id"), named("blobs", "name")].concat();
    let lacking: Vec<&str> = offers
        .iter()
        .map(|offer| offer.id.as_str())
        .filter(|id| run.iter().any(|run| run == id))
        .filter(|id| !channel.join(format!("{id}.wasm")).is_file())
        .collect();
    if lacking.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} holds no code of {}: a network founded so would hold its releases until a person lets one in. Release it on that channel first, or take it out of {FOUNDING}",
        channel.display(),
        lacking.join(", ")
    )
    .into())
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

pub fn said(stated: &[(String, Stated)]) -> Vec<(String, Said)> {
    let said = |(id, stated): &(String, Stated)| {
        let said = Said {
            programs: stated.programs.clone(),
            roles: stated.roles.clone(),
            fills: stated.fills.clone(),
        };
        (id.clone(), said)
    };
    stated.iter().map(said).collect()
}

fn foundings(config: &Path) -> Result<Vec<(String, String)>> {
    let mut foundings = Vec::new();
    for entry in fs::read_dir(config)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str());
        let Some(name) = name.filter(|name| name.ends_with(".toml") && *name != CATALOG) else {
            continue;
        };
        let text = fs::read_to_string(&path)?;
        let table: Table = toml::from_str(&text).map_err(|why| format!("{name}: {why}"))?;
        if table.contains_key("programs") {
            foundings.push((name.to_owned(), text));
        }
    }
    Ok(foundings)
}

// halo's params with every program's grants, and with each that works for a computer's owner, as its
// code states them: a program added later needs no vote for them. The config's name lanes alone, so
// no list beside the code can say otherwise.
pub fn granted(lanes: Genesis, stated: &[(String, Stated)]) -> Result<Genesis> {
    let names_lanes_alone =
        lanes.grants.is_empty() && lanes.optional.is_empty() && lanes.for_owners.is_empty();
    if !names_lanes_alone {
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
        let does = stated.on_a_computer.as_ref();
        if does.is_some_and(|does| does.has_switch) {
            genesis.for_owners.push((id.clone(), true));
        }
    }
    Ok(genesis)
}

fn grant(
    founding: &str,
    config: &Path,
    out: &Path,
    stated: &[(String, Stated)],
    said: &[(String, Said)],
) -> Result<()> {
    let founding: Table = toml::from_str(founding)?;
    let programs = founding.get("programs").and_then(Value::as_array);
    let halo = programs.into_iter().flatten().find(|program| {
        let id = program.get("id").and_then(Value::as_str);
        let mut roles = catalog::fills(said, id.unwrap_or_default()).iter();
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
