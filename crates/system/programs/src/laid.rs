//! Where each custom section lies in the code of each program that runs, kept as that code comes to
//! run. Code never changes, so nobody who asks what a program carries has its module walked again,
//! and one run walks code that runs nowhere yet once (`Codes`).
use std::cell::RefCell;
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, not_found, section};
use programs_contract::tables::PROGRAMS;
use store::{Item, Map};

use crate::rules::Roster;
use crate::{CodeSection, Entry, Section, SectionLayout};

pub(crate) const LAID: Map<ProgramId, (BlobId, SectionLayout)> = Map::new("laid/");
// Whether the programs that ran before any was kept are kept too.
pub(crate) const ALL_LAID: Item<bool> = Item::new("all-laid");

pub(crate) fn what_runs(ctx: &ExecCtx) -> Result<(), Error> {
    if ALL_LAID.get(ctx)?.is_none() {
        let codes = Codes::of(ctx);
        for (_, entry) in PROGRAMS.all(ctx)? {
            keep(ctx, &codes, &entry)?;
        }
        ALL_LAID.put(ctx, &true);
    }
    Ok(())
}

pub(crate) fn landed(
    ctx: &ExecCtx,
    codes: &Codes,
    before: &Roster,
    after: &Roster,
) -> Result<(), Error> {
    for (name, entry) in &after.programs {
        let ran = before.programs.get(name).map(|ran| ran.code);
        if ran != Some(entry.code) {
            keep(ctx, codes, entry)?;
        }
    }
    let gone = (before.programs.keys()).filter(|name| !after.programs.contains_key(*name));
    for name in gone {
        LAID.remove(ctx, name);
    }
    Ok(())
}

// Code that could not be read says nothing for good: it is walked again by whoever asks.
fn keep(ctx: &ExecCtx, codes: &Codes, entry: &Entry) -> Result<(), Error> {
    match codes.layout(&entry.program, entry.code)? {
        SectionLayout::Unread(_) => LAID.remove(ctx, &entry.program),
        layout => LAID.put(ctx, &entry.program, &(entry.code, layout)),
    }
    Ok(())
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

type Said = BTreeMap<(BlobId, &'static str), Option<Vec<u8>>>;

/// The codes one run asks about, each by the program it is for: it walks none twice, and none whose
/// layout is kept.
pub(crate) struct Codes<'a> {
    ctx: &'a QueryCtx,
    laid: RefCell<BTreeMap<BlobId, SectionLayout>>,
    said: RefCell<Said>,
}

impl<'a> Codes<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Codes<'a> {
        Codes {
            ctx,
            laid: RefCell::default(),
            said: RefCell::default(),
        }
    }

    pub(crate) fn layout(&self, program: &str, code: BlobId) -> Result<SectionLayout, Error> {
        if let Some(layout) = self.laid.borrow().get(&code) {
            return Ok(layout.clone());
        }
        let layout = match LAID.get(self.ctx, &program.to_owned())? {
            Some((laid, layout)) if laid == code => layout,
            _ => walked(self.ctx, code),
        };
        self.laid.borrow_mut().insert(code, layout.clone());
        Ok(layout)
    }

    pub(crate) fn section(
        &self,
        program: &str,
        code: BlobId,
        name: &str,
    ) -> Result<Section, Error> {
        let sections = match self.layout(program, code)? {
            SectionLayout::Module(sections) => sections,
            SectionLayout::NoModule => return Ok(Section::Absent),
            SectionLayout::Unread(why) => return Ok(Section::Unread(why)),
        };
        let Some(lies) = sections.iter().find(|section| section.name == name) else {
            return Ok(Section::Absent);
        };
        Ok(match section::at(self.ctx, code, lies.offset, lies.len) {
            Ok(payload) => Section::Read(payload),
            Err(error) => Section::Unread(error.message),
        })
    }

    /// What a code says of itself in a section that changes are judged by, none where it has none. A
    /// change of code that can't be read is refused.
    pub(crate) fn says(
        &self,
        program: &str,
        code: BlobId,
        section: &'static str,
    ) -> Result<Option<Vec<u8>>, Error> {
        if let Some(said) = self.said.borrow().get(&(code, section)) {
            return Ok(said.clone());
        }
        let said = match self.section(program, code, section)? {
            Section::Read(payload) => Some(payload),
            Section::Absent => None,
            Section::Unread(why) => return Err(not_found(why)),
        };
        self.said.borrow_mut().insert((code, section), said.clone());
        Ok(said)
    }
}
