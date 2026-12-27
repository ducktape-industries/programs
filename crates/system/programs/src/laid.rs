//! Where each custom section lies in the code of each program that runs, kept as that code comes to
//! run. Code never changes, so nobody who asks what a program carries has its module walked again.
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, section};
use programs_contract::tables::PROGRAMS;
use store::{Item, Map};

use crate::rules::Roster;
use crate::{CodeSection, Entry, Section, SectionLayout};

pub(crate) const LAID: Map<ProgramId, (BlobId, SectionLayout)> = Map::new("laid/");
// Whether the programs that ran before any was kept are kept too.
pub(crate) const ALL_LAID: Item<bool> = Item::new("all-laid");

pub(crate) fn what_runs(ctx: &ExecCtx) -> Result<(), Error> {
    if ALL_LAID.get(ctx)?.is_none() {
        for (_, entry) in PROGRAMS.all(ctx)? {
            keep(ctx, &entry);
        }
        ALL_LAID.put(ctx, &true);
    }
    Ok(())
}

pub(crate) fn landed(ctx: &ExecCtx, before: &Roster, after: &Roster) {
    for (name, entry) in &after.programs {
        let ran = before.programs.get(name).map(|ran| ran.code);
        if ran != Some(entry.code) {
            keep(ctx, entry);
        }
    }
    let gone = (before.programs.keys()).filter(|name| !after.programs.contains_key(*name));
    for name in gone {
        LAID.remove(ctx, name);
    }
}

// Code that could not be read says nothing for good: it is walked again by whoever asks.
fn keep(ctx: &ExecCtx, entry: &Entry) {
    match walked(ctx, entry.code) {
        SectionLayout::Unread(_) => LAID.remove(ctx, &entry.program),
        layout => LAID.put(ctx, &entry.program, &(entry.code, layout)),
    }
}

fn walked(ctx: &QueryCtx, code: BlobId) -> SectionLayout {
    match section::list(ctx, code) {
        Ok(Some(customs)) => SectionLayout::Module(
            customs
                .into_iter()
                .map(|custom| CodeSection {
                    name: custom.name,
                    offset: custom.offset,
                    len: custom.len,
                })
                .collect(),
        ),
        Ok(None) => SectionLayout::NoModule,
        Err(error) => SectionLayout::Unread(error.message),
    }
}

pub(crate) fn layout(
    ctx: &QueryCtx,
    program: &ProgramId,
    code: BlobId,
) -> Result<SectionLayout, Error> {
    match LAID.get(ctx, program)? {
        Some((laid, layout)) if laid == code => Ok(layout),
        _ => Ok(walked(ctx, code)),
    }
}

pub(crate) fn section(
    ctx: &QueryCtx,
    program: &ProgramId,
    code: BlobId,
    name: &str,
) -> Result<Section, Error> {
    let sections = match layout(ctx, program, code)? {
        SectionLayout::Module(sections) => sections,
        SectionLayout::NoModule => return Ok(Section::Absent),
        SectionLayout::Unread(why) => return Ok(Section::Unread(why)),
    };
    let Some(lies) = sections.iter().find(|section| section.name == name) else {
        return Ok(Section::Absent);
    };
    Ok(match section::at(ctx, code, lies.offset, lies.len) {
        Ok(payload) => Section::Read(payload),
        Err(error) => Section::Unread(error.message),
    })
}
