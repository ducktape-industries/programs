//! Each program's parts from its crate linked natively: what `schemas RELEASE` writes, and founding's
//! tests read. The program crates are this repository's; `parts` says what the parts are.
use std::path::Path;

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use parts::Written;
use program::Program;
use program::answers::{self, Routes};
use program::crosspond::Spoken;
use program::requires::{self, Stated};
use program::schema::Calls;
use program::tools::Tools;

use crate::Result;

struct Interface {
    name: &'static str,
    schema: fn() -> BorshSchemaContainer,
    tools: fn() -> Tools,
    calls: fn() -> Option<Calls>,
    requires: fn() -> Stated,
    answers: fn() -> &'static [u8],
    spoken: fn() -> Spoken,
    parts: fn(&str) -> std::result::Result<Written, String>,
}

// The id the program's crate names it by.
pub fn name(program: &str) -> Option<&'static str> {
    interface(program).map(|program| program.name)
}

pub fn schema(program: &str) -> Option<BorshSchemaContainer> {
    interface(program).map(|program| (program.schema)())
}

pub fn tools(program: &str) -> Option<Tools> {
    interface(program).map(|program| (program.tools)())
}

pub fn calls(program: &str) -> Option<Calls> {
    interface(program).and_then(|program| (program.calls)())
}

pub fn requires(program: &str) -> Option<Stated> {
    interface(program).map(|program| (program.requires)())
}

pub fn answers(program: &str) -> Option<Routes> {
    interface(program).map(|program| {
        answers::read((program.answers)()).expect("the SDK reads the answers its derive wrote")
    })
}

pub fn spoken(program: &str) -> Option<Spoken> {
    interface(program).map(|program| (program.spoken)())
}

include!(concat!(env!("OUT_DIR"), "/interfaces.rs"));

fn of<P: Program>() -> Interface
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    Interface {
        name: P::NAME,
        schema: program::schema::interface::<P>,
        tools: program::schema::tools::<P>,
        calls: P::calls,
        requires: requires::of::<P>,
        answers: answers::routes::<P>,
        spoken: program::crosspond::spoken::<P>,
        parts: parts::of::<P>,
    }
}

pub fn write_schemas(release: &Path, programs: &[impl AsRef<str>]) -> Result<()> {
    for name in programs {
        let name = name.as_ref();
        let found = interface(name).ok_or_else(|| {
            format!(
                "{name} has no schema: it is no crate under crates/system, crates/app or an extension's chain whose folder holds program/ and describe/ crates"
            )
        })?;
        let parts = (found.parts)(guide(name)).map_err(|why| format!("{name}: {why}"))?;
        parts::write(release, name, &parts)?;
    }
    Ok(())
}
