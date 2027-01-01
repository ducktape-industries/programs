//! The programs role keeps the interface of every program it runs. Keep what the agent reads by
//! the code it was read from, so each run need not ask again for every program's tools. A request
//! pinned to another version still has to read that code.
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeMap;

use ::program::ends::{self, When};
use ::program::schema::SECTION;
use ::program::{BlobId, Ctx, Error, ExecCtx, QueryCtx, code, is_id, section, tools};
pub(crate) use borsh_json::Interface;
use borsh_json::tools::{Described, Told};
use programs_role as role;
use serde::Deserialize;
use serde_json::value::RawValue;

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

/// A section of a program's code that harness reads and keeps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Schema,
    Tools,
    ToolFiles,
    Ends,
}

impl Section {
    const ALL: [Section; 4] = [
        Section::Schema,
        Section::Tools,
        Section::ToolFiles,
        Section::Ends,
    ];

    fn name(self) -> &'static str {
        match self {
            Section::Schema => SECTION,
            Section::Tools => tools::SECTION,
            Section::ToolFiles => tools::FILES_SECTION,
            Section::Ends => ends::SECTION,
        }
    }
}

pub(crate) fn kept_section(
    ctx: &dyn Keeps,
    program: &str,
    code: BlobId,
    section: Section,
) -> Result<Option<Vec<u8>>, Error> {
    let key = |section: Section| (program.to_owned(), section.name().to_owned());
    let kept = SECTIONS
        .get(ctx.query_ctx(), &key(section))?
        .filter(|row| row.code == code);
    if let Some(row) = kept {
        return Ok(row.section);
    }
    let Some(ctx) = ctx.writes() else {
        let name = section.name();
        return Ok(sections(ctx.query_ctx(), program, code, &[name])?.remove(name));
    };
    let mut found = sections(ctx, program, code, &Section::ALL.map(Section::name))?;
    let mut asked = None;
    for each in Section::ALL {
        let row = SectionRow {
            code,
            section: found.remove(each.name()),
        };
        SECTIONS.put(ctx, &key(each), &row);
        if each == section {
            asked = row.section;
        }
    }
    Ok(asked)
}

/// The tool files in the code of each program of `roster`, read in this run, those of one program after
/// those of another: one question to the programs role, however many run.
pub(crate) fn tool_files(
    ctx: &QueryCtx,
    roster: &[(String, BlobId)],
) -> Result<Vec<(String, String)>, Error> {
    let mut files = Vec::new();
    let mut after = None;
    loop {
        let asked = role::ask::Carries {
            programs: roster.iter().map(|(program, _)| program.clone()).collect(),
            sections: vec![tools::FILES_SECTION.to_owned()],
            page: role::PageRequest::resume(after, roster.len() as u64),
        };
        let page = match ctx.ask_role(asked) {
            Err(err) if err.code == code::UNSUPPORTED => return walked_tool_files(ctx, roster),
            answer => answer?,
        };
        let sections = page.items.into_iter().flat_map(|one| one.sections);
        files.extend(sections.flat_map(|section| match section {
            role::Section::Read(bytes) => files_in(&bytes),
            role::Section::Absent | role::Section::Unread(_) => Vec::new(),
        }));
        after = page.next;
        if after.is_none() {
            return Ok(files);
        }
    }
}

fn walked_tool_files(
    ctx: &QueryCtx,
    roster: &[(String, BlobId)],
) -> Result<Vec<(String, String)>, Error> {
    let each = roster
        .iter()
        .map(|(_, code)| section::read(ctx, *code, tools::FILES_SECTION));
    let read = each.filter_map(|section| section.ok().flatten());
    Ok(read.flat_map(|section| files_in(&section)).collect())
}

fn files_in(section: &[u8]) -> Vec<(String, String)> {
    abi::decode(section).unwrap_or_default()
}

// Carries follows renames and answers for what runs now, not necessarily what a queued
// ListProgram named. Never stamp today's interface with yesterday's code.
fn sections(
    ctx: &QueryCtx,
    program: &str,
    code: BlobId,
    names: &[&'static str],
) -> Result<BTreeMap<&'static str, Vec<u8>>, Error> {
    if ctx.code_of(program)? != Some(code) {
        return section::read_each(ctx, code, names);
    }
    let asked = role::ask::Carries {
        programs: vec![program.to_owned()],
        sections: names.iter().map(|name| name.to_string()).collect(),
        page: role::PageRequest::first(1),
    };
    let page = match ctx.ask_role(asked) {
        // The programs role need not provide the sections feature.
        Err(err) if err.code == code::UNSUPPORTED => return section::read_each(ctx, code, names),
        answer => answer?,
    };
    let Some(one) = page
        .items
        .into_iter()
        .next()
        .filter(|one| one.sections.len() == names.len())
    else {
        return Err(::program::not_found(format!(
            "no complete interface answer for {program}"
        )));
    };
    let mut found = BTreeMap::new();
    for (&name, said) in names.iter().zip(one.sections) {
        match said {
            role::Section::Read(bytes) => {
                found.insert(name, bytes);
            }
            role::Section::Absent => {}
            role::Section::Unread(why) => return Err(::program::not_found(why)),
        }
    }
    Ok(found)
}

pub(crate) fn guide_in(ctx: &QueryCtx, code: BlobId) -> Result<Option<Vec<u8>>, Error> {
    section::read(ctx, code, tools::GUIDE_SECTION)
}

pub(crate) fn schema_of(ctx: &dyn Keeps, program: &str) -> Result<Interface, Error> {
    let code = code_of(ctx.query_ctx(), program)?;
    schema_in(ctx, program, code)
}

pub(crate) fn schema_in(ctx: &dyn Keeps, program: &str, code: BlobId) -> Result<Interface, Error> {
    let Some(section) = kept_section(ctx, program, code, Section::Schema)? else {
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
    let Some(section) = kept_section(ctx, program, code, Section::Tools)? else {
        return Ok(Described::default());
    };
    borsh_json::tools::read(&section).map_err(|unreadable| {
        Error::new(
            code::CORRUPT,
            format!("program {program}'s code: {unreadable}"),
        )
    })
}

/// What `told_in` answers without what weighs most in a tools section and a list of every program does
/// not say: what an op or a query does, returns and is written like. A section that is not of that form
/// goes to `told_in`, whose reader owns the format and says what is wrong with it.
pub(crate) fn named_in(ctx: &dyn Keeps, program: &str, code: BlobId) -> Result<Described, Error> {
    let Some(section) = kept_section(ctx, program, code, Section::Tools)? else {
        return Ok(Described::default());
    };
    match names_of(&section) {
        Some(named) => Ok(named),
        None => told_in(ctx, program, code),
    }
}

type Object<'a> = BTreeMap<String, &'a RawValue>;

fn names_of(section: &[u8]) -> Option<Described> {
    fn read<'a, T: Default + Deserialize<'a>>(object: &Object<'a>, key: &str) -> Option<T> {
        match object.get(key) {
            Some(value) => serde_json::from_str(value.get()).ok(),
            None => Some(T::default()),
        }
    }
    let section: Object = serde_json::from_slice(section).ok()?;
    let named = |key: &str| {
        let group: BTreeMap<String, Object> = read(&section, key)?;
        let told = group.into_iter().map(|(name, entry)| {
            let deprecated = match entry.get("deprecated") {
                Some(note) => Some(serde_json::from_str(note.get()).ok()?),
                None => None,
            };
            let told = Told {
                deprecated,
                ..Told::default()
            };
            Some((name, told))
        });
        told.collect::<Option<BTreeMap<_, _>>>()
    };
    Some(Described {
        about: read(&section, "about")?,
        ops: named("ops")?,
        queries: named("queries")?,
    })
}

pub(crate) fn ends_in(
    ctx: &dyn Keeps,
    program: &str,
    code: BlobId,
) -> Result<BTreeMap<String, When>, Error> {
    match kept_section(ctx, program, code, Section::Ends)? {
        Some(section) => ends::read(&section),
        None => Ok(BTreeMap::new()),
    }
}

pub(crate) fn code_of(ctx: &QueryCtx, program: &str) -> Result<BlobId, Error> {
    let unknown = || {
        let runs = running(ctx).unwrap_or_default();
        Error::new(code::UNKNOWN_PROGRAM, role::no_program(program, &runs))
    };
    if !is_id(program) {
        return Err(unknown());
    }
    let (_, entry) = ctx.ask_role(role::ask::Program(program.to_owned()))?;
    entry.map(|entry| entry.code).ok_or_else(unknown)
}

// Each program that runs at this height, with the code it runs.
pub(crate) fn running(ctx: &QueryCtx) -> Result<Vec<role::Entry>, Error> {
    let (_, programs, _) = ctx.ask_role(role::ask::Roster)?;
    Ok(programs)
}

// The same, as what a reading kept at the code it was made from is held against.
pub(crate) fn roster(ctx: &QueryCtx) -> Result<Vec<(String, BlobId)>, Error> {
    let entries = running(ctx)?.into_iter();
    Ok(entries.map(|entry| (entry.program, entry.code)).collect())
}
