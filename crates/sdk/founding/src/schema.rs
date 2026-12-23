//! Each program's interface schema, what it tells agents, which ops flush, what it speaks, each
//! version's record, the interfaces it calls, its README.md, what it needs and the agent tools it brings, from its crate linked natively: what `schemas RELEASE`
//! writes as `<program>.schema`, `.tools`, `.flushes`, `.protocols`, `.records`, `.calls`, `.guide`, `.requires`, `.tool-files`.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use program::Program;
use program::requires::{self, Stated};
use program::schema::{Callee, Calls};
use program::tools::{ToolFiles, Tools};

use crate::Result;

type Interface = (
    BorshSchemaContainer,
    Tools,
    Vec<u8>,
    Vec<u8>,
    Vec<u8>,
    Stated,
    ToolFiles,
    &'static str,
);

pub fn schema(program: &str) -> Option<BorshSchemaContainer> {
    interface(program).map(|(schema, ..)| schema)
}

pub fn baseline(schema: &BorshSchemaContainer) -> Result<Vec<u8>> {
    Ok(protocol::baseline(schema)?)
}

pub(crate) fn from_baseline(text: &[u8]) -> Result<BorshSchemaContainer> {
    Ok(protocol::from_baseline(text)?)
}

pub fn tools(program: &str) -> Option<Tools> {
    interface(program).map(|(_, tools, ..)| tools)
}

pub fn requires(program: &str) -> Option<Stated> {
    interface(program).map(|(.., requires, _, _)| requires)
}

fn protocols<P: Program>() -> Vec<u8> {
    let spoken = program::crosspond::spoken::<P>();
    match spoken.is_empty() {
        true => Vec::new(),
        false => abi::encode(&spoken),
    }
}

fn records<P: Program>() -> Vec<u8> {
    let records = program::crosspond::records::<P>();
    match records.is_empty() {
        true => Vec::new(),
        false => abi::encode(&records),
    }
}

include!(concat!(env!("OUT_DIR"), "/interfaces.rs"));

fn of<P: Program>() -> Interface
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    (
        program::schema::interface::<P>(),
        P::tools(),
        program::schema::flushes::<P>(),
        protocols::<P>(),
        records::<P>(),
        requires::of::<P>(),
        P::TOOL_FILES,
        P::NAME,
    )
}

fn found(program: &str) -> Result<Interface> {
    Ok(interface(program).ok_or_else(|| {
        format!(
            "{program} has no schema: it is no crate under crates/system, crates/app or an extension's chain whose folder holds program/ and describe/ crates"
        )
    })?)
}

fn sections(
    program: &str,
    schema: &BorshSchemaContainer,
    tools: &Tools,
) -> Result<(Vec<u8>, Vec<u8>)> {
    Ok(borsh_json::tools::sections_of(schema, tools).map_err(|why| format!("{program}: {why}"))?)
}

fn roles() -> Result<BTreeMap<String, String>> {
    let written: toml::Table = toml::from_str(&crate::catalog::written(
        crate::CATALOG,
        crate::FOUNDING,
        true,
        &crate::catalog::Needs::new(),
    )?)?;
    let programs = written.get("programs").and_then(toml::Value::as_array);
    let mut roles = BTreeMap::new();
    for program in programs.into_iter().flatten() {
        let id = program.get("id").and_then(toml::Value::as_str);
        let filled = program.get("roles").and_then(toml::Value::as_array);
        let role = filled
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .find(|role| !program::crosspond::is_protocol_role(role));
        if let (Some(id), Some(role)) = (id, role) {
            roles.insert(id.to_owned(), role.to_owned());
        }
    }
    Ok(roles)
}

fn called(program: &str, roles: &BTreeMap<String, String>) -> Result<Vec<u8>> {
    let mut called: Calls = Vec::new();
    for callee in calls(program) {
        let (schema, tools, .., name) = found(callee)?;
        let named = match roles.get(name) {
            Some(role) => Callee::Role(role.clone()),
            None => Callee::Program(name.to_owned()),
        };
        called.push((named, sections(callee, &schema, &tools)?.0));
    }
    Ok(abi::encode(&called))
}

pub fn write_schemas(release: &Path, programs: &[impl AsRef<str>]) -> Result<()> {
    fs::create_dir_all(release)?;
    let roles = roles()?;
    for program in programs {
        let program = program.as_ref();
        let (schema, tools, flushes, protocols, records, requires, tool_files, _) = found(program)?;
        let (schema, tools) = sections(program, &schema, &tools)?;
        fs::write(release.join(format!("{program}.schema")), schema)?;
        fs::write(release.join(format!("{program}.tools")), tools)?;
        fs::write(release.join(format!("{program}.flushes")), flushes)?;
        fs::write(release.join(format!("{program}.protocols")), protocols)?;
        fs::write(release.join(format!("{program}.records")), records)?;
        fs::write(
            release.join(format!("{program}.calls")),
            called(program, &roles)?,
        )?;
        fs::write(release.join(format!("{program}.guide")), guide(program))?;
        fs::write(
            release.join(format!("{program}.requires")),
            requires::write(&requires),
        )?;
        let brings = (!tool_files.is_empty()).then(|| abi::encode(&tool_files));
        fs::write(
            release.join(format!("{program}.tool-files")),
            brings.unwrap_or_default(),
        )?;
    }
    Ok(())
}
