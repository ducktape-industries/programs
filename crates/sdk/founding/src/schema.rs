//! Each program's interface schema, what it tells agents and which ops flush once predicted, from
//! its crate linked natively, and its README.md: what `schemas RELEASE` writes as `<program>.schema`,
//! `.tools`, `.flushes`, `.protocols` and `.guide`, which the bundle packs as the `ducktape.`
//! sections of each.
use std::fs;
use std::path::Path;

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use program::Program;
use program::tools::Tools;

use crate::Result;

type Interface = (BorshSchemaContainer, Tools, Vec<u8>, Vec<u8>);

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

fn protocols<P: Program>() -> Vec<u8> {
    let spoken = program::crosspond::spoken::<P>();
    match spoken.is_empty() {
        true => Vec::new(),
        false => abi::encode(&spoken),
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
    )
}

pub fn write_schemas(release: &Path, programs: &[impl AsRef<str>]) -> Result<()> {
    fs::create_dir_all(release)?;
    for program in programs {
        let program = program.as_ref();
        let (schema, tools, flushes, protocols) = interface(program).ok_or_else(|| {
            format!(
                "{program} has no schema: it is no crate under crates/system, crates/app or an extension's chain whose folder holds program/ and describe/ crates"
            )
        })?;
        let (schema, tools) = borsh_json::tools::sections_of(&schema, &tools)
            .map_err(|why| format!("{program}: {why}"))?;
        fs::write(release.join(format!("{program}.schema")), schema)?;
        fs::write(release.join(format!("{program}.tools")), tools)?;
        fs::write(release.join(format!("{program}.flushes")), flushes)?;
        fs::write(release.join(format!("{program}.protocols")), protocols)?;
        fs::write(release.join(format!("{program}.guide")), guide(program))?;
    }
    Ok(())
}
