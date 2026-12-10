//! Each program's interface schema, what it tells agents and which ops flush once predicted, from
//! its crate linked natively, and its README.md: what `schemas RELEASE` writes as `<program>.schema`,
//! `.tools`, `.flushes` and `.guide`, which the bundle packs as the `ducktape.` sections of each.
use std::fs;
use std::path::Path;

use borsh::schema::BorshSchemaContainer;
use borsh::{BorshDeserialize, BorshSchema};
use program::Program;
use program::tools::Tools;

use crate::Result;

type Interface = (BorshSchemaContainer, Tools, Vec<u8>);

pub fn schema(program: &str) -> Option<BorshSchemaContainer> {
    interface(program).map(|(schema, _, _)| schema)
}

pub fn baseline(schema: &BorshSchemaContainer) -> Result<Vec<u8>> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let bytes = borsh::to_vec(schema)?;
    let json = borsh_json::decode(&container, container.declaration(), "interface", &bytes)
        .map_err(|fault| format!("the interface reads as no baseline: {fault}"))?;
    let mut text = serde_json::to_vec_pretty(&in_key_order(json))?;
    text.push(b'\n');
    Ok(text)
}

fn in_key_order(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let sorted = entries
                .into_iter()
                .map(|(key, value)| (key, in_key_order(value)))
                .collect();
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.into_iter().map(in_key_order).collect())
        }
        other => other,
    }
}

pub(crate) fn from_baseline(text: &[u8]) -> Result<BorshSchemaContainer> {
    let container = BorshSchemaContainer::for_type::<BorshSchemaContainer>();
    let json: serde_json::Value = serde_json::from_slice(text)?;
    let bytes = borsh_json::encode(&container, container.declaration(), "baseline", &json)
        .map_err(|fault| format!("the baseline names no interface: {fault}"))?;
    Ok(BorshSchemaContainer::try_from_slice(&bytes)?)
}

pub fn tools(program: &str) -> Option<Tools> {
    interface(program).map(|(_, tools, _)| tools)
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
    )
}

pub fn write_schemas(release: &Path, programs: &[impl AsRef<str>]) -> Result<()> {
    fs::create_dir_all(release)?;
    for program in programs {
        let program = program.as_ref();
        let (schema, tools, flushes) = interface(program).ok_or_else(|| {
            format!(
                "{program} has no schema: it is no crate under crates/system, crates/app or an extension's chain whose folder holds program/ and describe/ crates"
            )
        })?;
        let (schema, tools) = borsh_json::tools::sections_of(&schema, &tools)
            .map_err(|why| format!("{program}: {why}"))?;
        fs::write(release.join(format!("{program}.schema")), schema)?;
        fs::write(release.join(format!("{program}.tools")), tools)?;
        fs::write(release.join(format!("{program}.flushes")), flushes)?;
        fs::write(release.join(format!("{program}.guide")), guide(program))?;
    }
    Ok(())
}
