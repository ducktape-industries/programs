//! A founding, from files alone: its config (founding.toml, catalog.toml, each params file they name
//! and whatever else it carries) and the packed code of each program and view it offers: `built` holds
//! its own repository's, `packed` those its catalog says are packed elsewhere, and `released` those a
//! release channel holds, named by id, each of which stands in place of the other two: a network
//! founded with them can follow that channel, which replaces only code it numbered, so with `released`
//! a founding that runs code from the first block which is not among them is refused, and so is one
//! that offers an app which is not among them and asks the codes beside it for what they do not know.
//! What the channel's `by-hand.toml` says people do themselves for those codes goes into the founding as it
//! is, for whoever founds with a script of their own.
//! Each names the commit it was built from: a program founded without one could be replaced by code of
//! any origin.
//! What a program needs beside it, what its node code is granted and the roles it fills, its own code
//! states.
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use borsh::BorshDeserialize;
use halo_contract::{Capability, Genesis, Grants};
use program::requires::{self, Stated};
use program::schema::judge::{self, BuiltAgainst, Runs};
use program::schema::{CALLS_SECTION, SECTION as SCHEMA_SECTION};
use program::{answers, asks};
use toml::{Table, Value};

use crate::catalog::{self, Offer, Said};
use crate::{Result, SOURCE_SECTION, section, validate};

pub const FOUNDING: &str = "founding.toml";
pub const CATALOG: &str = "catalog.toml";
pub const BY_HAND: &str = "by-hand.toml";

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
    if let Some(channel) = codes.released {
        met_as_it_is(&held, &stated, channel)?;
    }
    let every = !codes.packed.is_empty();
    let here = |offer: &Offer| held.contains_key(&offer.id);
    let said = said(&stated);
    let written = catalog::written(&catalog, &founding, every, here, &said)?;
    named(config, &written)?;
    named(config, &founding)?;
    copied(config, out)?;
    let by_hand = codes.released.map(|channel| channel.join(BY_HAND));
    if let Some(steps) = by_hand.filter(|steps| steps.is_file()) {
        fs::copy(steps, out.join(BY_HAND))?;
    }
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

// No update of an app the channel holds no code of ever comes to a network that follows it, so what the
// app asks of the codes beside it they have to know as they are. A released app they do not suit yet waits
// for an update that comes.
fn met_as_it_is(
    held: &BTreeMap<String, (String, Vec<u8>)>,
    stated: &[(String, Stated)],
    channel: &Path,
) -> Result<()> {
    let read = |id: &str, name: &str| -> judge::Read {
        section(&held[id].1, name).map_err(|why| why.to_string())
    };
    let filled_by = |role: &str| {
        let mut stated = stated.iter();
        let program = stated.find(|(_, stated)| stated.fills.iter().any(|fills| fills == role));
        program.map(|(id, _)| id.clone())
    };
    let unreleased = held
        .keys()
        .filter(|id| !channel.join(format!("{id}.wasm")).is_file());
    let mut unmet = Vec::new();
    for id in unreleased {
        let mut sent = judge::asks(read(id, asks::SECTION), id)?;
        let is_program = read(id, SCHEMA_SECTION)?.is_some();
        if is_program {
            sent.extend(judge::calls(read(id, CALLS_SECTION), id)?);
        }
        for call in sent {
            let callee = judge::callee(&call.callee, filled_by).ok();
            let Some(callee) = callee.filter(|callee| held.contains_key(callee)) else {
                continue;
            };
            let schema = read(&callee, SCHEMA_SECTION);
            let runs = Runs::of(&callee, schema, read(&callee, answers::SECTION));
            let built_against = BuiltAgainst::read(&call.built_against);
            if let Some(why) = judge::meets(&callee, &built_against, Some(&runs)) {
                unmet.push(format!("{id}: {}", why.reason(&callee)));
            }
        }
    }
    if unmet.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} holds no code of these, so no update of them ever comes to a network founded so, and they do not suit the codes beside them. Found from a commit whose contracts those codes answer, or take the app out of {CATALOG}:\n{}",
        channel.display(),
        unmet.join("\n")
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

// halo's params with what the network lets each program it is founded with ask a computer's owner for,
// as its code states it, and with each that works for a computer's owner. An app added later brings its
// own in the vote that adds it. The config's name lanes alone, so no list beside the code can say
// otherwise.
pub fn granted(
    lanes: Genesis,
    stated: &[(String, Stated)],
    founds: impl Fn(&str) -> bool,
) -> Result<Genesis> {
    let names_lanes_alone =
        lanes.grants.is_empty() && lanes.optional.is_empty() && lanes.for_owners.is_empty();
    if !names_lanes_alone {
        return Err(
            "halo's params name grants, which each program's code states (Program::REQUIRES)"
                .into(),
        );
    }
    let mut genesis = lanes;
    for (id, stated) in stated.iter().filter(|(id, _)| founds(id)) {
        let Some(halo) = stated.halo.clone() else {
            continue;
        };
        let row = Grants {
            grants: halo.grants,
            targets: halo.targets,
        };
        genesis.grants.push((id.clone(), row));
        let mut beside = halo.optional;
        beside.retain(|power| !waits_for_a_vote(power));
        if !beside.is_empty() {
            genesis.optional.push((id.clone(), beside));
        }
        let does = stated.on_a_computer.as_ref();
        if does.is_some_and(|does| does.has_switch) {
            genesis.for_owners.push((id.clone(), false));
        }
    }
    Ok(genesis)
}

// What a new network lets no program ask for beside what the program needs: a vote of its people adds
// one where they want it. What a computer's owner alone gives is among them, since it reaches only what
// they place themselves and a founding places its programs by the vote.
fn waits_for_a_vote(power: &Capability) -> bool {
    let acts_as_its_user = matches!(
        power,
        Capability::Shell | Capability::Screen | Capability::Input
    );
    acts_as_its_user || power.is_its_owners_alone()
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
    let programs = || programs.into_iter().flatten();
    let halo = programs().find(|program| {
        let mut roles = catalog::fills(said, id(program)).iter();
        roles.any(|role| role == abi::role::HALO)
    });
    let params = halo.and_then(|halo| halo.get("params")?.as_str());
    let Some(params) = params else {
        return Ok(());
    };
    let bytes = fs::read(config.join(params))?;
    let mut rest = bytes.as_slice();
    let lanes = Genesis::deserialize(&mut rest).map_err(|why| format!("{params}: {why}"))?;
    let founds = |named: &str| programs().any(|program| id(program) == named);
    let mut written = abi::encode(&granted(lanes, stated, founds)?);
    written.extend_from_slice(rest);
    fs::write(out.join(params), written)?;
    Ok(())
}

fn id(program: &Value) -> &str {
    program
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn named(config: &Path, text: &str) -> Result<()> {
    let table: Table = toml::from_str(text)?;
    let programs = table.get("programs").and_then(Value::as_array);
    for program in programs.into_iter().flatten() {
        let params = program.get("params").and_then(Value::as_str);
        if let Some(params) = params.filter(|params| !config.join(params).is_file()) {
            let id = id(program);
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
