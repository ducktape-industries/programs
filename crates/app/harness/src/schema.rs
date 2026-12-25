//! Where a program's interface schema comes from: the `ducktape.schema` custom section of the code
//! the programs role runs it from, read out of the code's blob a section header at a time, and
//! what its `ducktape.tools` section tells of its ops and queries.
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;

use ::program::ends::{self, When};
use ::program::schema::SECTION;
use ::program::{BlobId, Ctx, Error, ExecCtx, QueryCtx, code, is_id, section, tools};
pub(crate) use borsh_json::Interface;
use borsh_json::tools::Described;
use programs_contract as role;

use crate::state::{SECTIONS, SectionRow};

pub(crate) trait Keeps {
    fn query_ctx(&self) -> &QueryCtx;
    fn writes(&self) -> Option<&ExecCtx>;
}

impl Keeps for QueryCtx {
    fn query_ctx(&self) -> &QueryCtx {
        self
    }

    fn writes(&self) -> Option<&ExecCtx> {
        None
    }
}

impl Keeps for ExecCtx {
    fn query_ctx(&self) -> &QueryCtx {
        self
    }

    fn writes(&self) -> Option<&ExecCtx> {
        Some(self)
    }
}

impl Keeps for Ctx {
    fn query_ctx(&self) -> &QueryCtx {
        self
    }

    fn writes(&self) -> Option<&ExecCtx> {
        Some(self)
    }
}

pub(crate) fn kept_section(
    ctx: &dyn Keeps,
    program: &str,
    code: BlobId,
    name: &str,
) -> Result<Option<Vec<u8>>, Error> {
    let key = (program.to_owned(), name.to_owned());
    let kept = SECTIONS
        .get(ctx.query_ctx(), &key)?
        .filter(|row| row.code == code);
    if let Some(row) = kept {
        return Ok(row.section);
    }
    let section = section::read(ctx.query_ctx(), code, name)?;
    if let Some(ctx) = ctx.writes() {
        let row = SectionRow {
            code,
            section: section.clone(),
        };
        SECTIONS.put(ctx, &key, &row);
    }
    Ok(section)
}

pub(crate) fn guide_in(ctx: &QueryCtx, code: BlobId) -> Result<Option<Vec<u8>>, Error> {
    section::read(ctx, code, tools::GUIDE_SECTION)
}

pub(crate) fn schema_of(ctx: &dyn Keeps, program: &str) -> Result<Interface, Error> {
    let code = code_of(ctx.query_ctx(), program)?;
    schema_in(ctx, program, code)
}

pub(crate) fn schema_in(ctx: &dyn Keeps, program: &str, code: BlobId) -> Result<Interface, Error> {
    let Some(section) = kept_section(ctx, program, code, SECTION)? else {
        return Err(Error::new(
            code::UNSUPPORTED,
            format!("program {program}'s code carries no {SECTION} section, so it has no schema"),
        ));
    };
    Interface::read(&section).map_err(|unreadable| {
        Error::new(
            code::CORRUPT,
            format!("program {program}'s {SECTION} section {unreadable}"),
        )
    })
}

// What `program`'s code tells of its ops and queries; nothing where it carries no tools section.
pub(crate) fn told_in(ctx: &dyn Keeps, program: &str, code: BlobId) -> Result<Described, Error> {
    let Some(section) = kept_section(ctx, program, code, tools::SECTION)? else {
        return Ok(Described::default());
    };
    borsh_json::tools::read(&section).map_err(|unreadable| {
        Error::new(
            code::CORRUPT,
            format!("program {program}'s code: {unreadable}"),
        )
    })
}

pub(crate) fn ends_in(
    ctx: &dyn Keeps,
    program: &str,
    code: BlobId,
) -> Result<BTreeMap<String, When>, Error> {
    match kept_section(ctx, program, code, ends::SECTION)? {
        Some(section) => ends::read(&section),
        None => Ok(BTreeMap::new()),
    }
}

pub(crate) fn code_of(ctx: &QueryCtx, program: &str) -> Result<BlobId, Error> {
    let unknown = || {
        Error::new(
            code::UNKNOWN_PROGRAM,
            format!("no program named {program} runs on this network"),
        )
    };
    if !is_id(program) {
        return Err(unknown());
    }
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = role::Query::Program(program.to_owned());
    match ctx.query(programs.clone(), &asked)? {
        role::Reply::Program { entry, .. } => entry.map(|entry| entry.code).ok_or_else(unknown),
        other => Err(::program::unexpected_reply(&programs, "Program", &other)),
    }
}

// Each program that runs at this height, with the code it runs.
pub(crate) fn running(ctx: &QueryCtx) -> Result<Vec<role::Entry>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = role::Query::At(ctx.env().height);
    match ctx.query(programs.clone(), &asked)? {
        role::Reply::Programs(entries) => Ok(entries),
        other => Err(::program::unexpected_reply(&programs, "At", &other)),
    }
}

// The same, as what a reading kept at the code it was made from is held against.
pub(crate) fn roster(ctx: &QueryCtx) -> Result<Vec<(String, BlobId)>, Error> {
    let entries = running(ctx)?.into_iter();
    Ok(entries.map(|entry| (entry.program, entry.code)).collect())
}
