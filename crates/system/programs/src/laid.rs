//! Where each custom section lies in the code of each program that runs, kept as that code comes to
//! run. Code never changes, so nobody who asks what a program carries has its module walked again,
//! and one run walks code that runs nowhere yet once (`Codes`). What a code says of itself in the
//! sections that changes are judged by is kept too, while it runs or waits to: a block judges the
//! changes that are due beside every program that runs, and reads none of their codes for that. So is
//! the interface of each code that runs, by which programs ask each other from inside blocks.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    BlobId, Error, ExecCtx, ProgramId, QueryCtx, crosspond, ends, not_found, requires, schema,
    section, tools,
};
use programs_contract::tables::PROGRAMS;
use store::{Item, Map};

use crate::rules::{Roster, SCHEDULE, book, code_brought, is_brought};
use crate::{CodeSection, Entry, Op, Section, SectionLayout};

pub(crate) const LAID: Map<ProgramId, (BlobId, SectionLayout)> = Map::new("laid/");
// Whether the programs that ran before any was kept are kept too.
pub(crate) const ALL_LAID: Item<bool> = Item::new("all-laid");
// By the code and the section, none where the code has no such section.
pub(crate) const DECLARES: Map<(Vec<u8>, String), Option<Vec<u8>>> = Map::new("declares/");
// Whether what ran or waited before any of it was kept is kept too.
pub(crate) const ALL_DECLARED: Item<bool> = Item::new("all-declared");
// How far the interfaces of the programs that ran before any was kept have come: the last program whose
// own is, by name and empty before the first, and none once they all are.
pub(crate) const INTERFACES_TO: Item<Option<ProgramId>> = Item::new("interfaces-to");
// The sections that a block judges changes by: what a program asks for and what it speaks.
const JUDGED_BY: [&str; 2] = [requires::SECTION, crosspond::SECTION];
// A program asks another by its schema. The first agent run after a change reads the interface
// too, including the tools the program brings and when an operation ends.
const INTERFACE: [&str; 4] = [
    schema::SECTION,
    tools::SECTION,
    tools::FILES_SECTION,
    ends::SECTION,
];

fn kept_sections() -> impl Iterator<Item = &'static str> {
    JUDGED_BY.into_iter().chain(INTERFACE)
}

pub(crate) fn what_runs(ctx: &ExecCtx) -> Result<(), Error> {
    let all_kept = ALL_LAID.get(ctx)?.is_some()
        && ALL_DECLARED.get(ctx)?.is_some()
        && INTERFACES_TO.get(ctx)?.is_some();
    match all_kept {
        true => Ok(()),
        false => anew(ctx),
    }
}

/// Keeps all that the codes a network is founded with say, in the one block nobody waits for.
pub(crate) fn founded(ctx: &ExecCtx) -> Result<(), Error> {
    let codes = Codes::of(ctx);
    judged_by(ctx, &codes)?;
    for (program, entry) in PROGRAMS.all(ctx)? {
        keep_interface(ctx, &codes, &program, entry.code);
    }
    INTERFACES_TO.put(ctx, &None);
    Ok(())
}

/// Keeps what is not kept yet of all that runs and waits, as after a build that kept none of it: at once
/// what a block judges changes by, and the interfaces a program a run from the next block on.
pub(crate) fn anew(ctx: &ExecCtx) -> Result<(), Error> {
    judged_by(ctx, &Codes::of(ctx))?;
    INTERFACES_TO.put(ctx, &Some(ProgramId::new()));
    asks_for_the_next(ctx);
    Ok(())
}

/// Keeps the interface of the next program that ran before any was kept, and answers whether there was
/// one: a block that read all their codes would hold up everybody, so each is kept in a run of its own
/// (`ran::upkeep`). Until its turn a program's interface is read out of its code by whoever asks.
pub(crate) fn one_more_interface(ctx: &ExecCtx) -> Result<bool, Error> {
    let Some(Some(kept)) = INTERFACES_TO.get(ctx)? else {
        return Ok(false);
    };
    let next = PROGRAMS
        .batch(ctx, Some(&PROGRAMS.key(&kept)), 1)?
        .rows
        .pop();
    if let Some((program, entry)) = &next {
        keep_interface(ctx, &Codes::of(ctx), program, entry.code);
    }
    let kept_one = next.is_some();
    INTERFACES_TO.put(ctx, &next.map(|(program, _)| program));
    Ok(kept_one)
}

pub(crate) fn asks_for_the_next(ctx: &ExecCtx) {
    let in_turn = scheduler_role::Op::Book {
        when: scheduler_role::When::InTurn,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Fold),
        told: None,
    };
    book(ctx, &in_turn);
}

fn judged_by(ctx: &ExecCtx, codes: &Codes) -> Result<(), Error> {
    for (_, entry) in PROGRAMS.all(ctx)? {
        keep(ctx, codes, &entry)?;
        declares(ctx, codes, &entry.program, entry.code);
    }
    for ((_, program), change) in SCHEDULE.all(ctx)? {
        if let Some(code) = code_brought(&change) {
            declares(ctx, codes, &program, code);
        }
    }
    ALL_LAID.put(ctx, &true);
    ALL_DECLARED.put(ctx, &true);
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
            keep_interface(ctx, codes, name, entry.code);
        }
    }
    let gone = (before.programs.keys()).filter(|name| !after.programs.contains_key(*name));
    for name in gone {
        LAID.remove(ctx, name);
    }
    let replaced = before.programs.values().filter(|ran| {
        let runs = after.programs.get(&ran.program);
        runs.is_none_or(|runs| runs.code != ran.code)
    });
    forget(ctx, replaced.map(|ran| ran.code).collect())
}

/// Keeps what changes are judged by of the code `code`, as `program` runs it or a change waits to bring
/// it.
pub(crate) fn declares(ctx: &ExecCtx, codes: &Codes, program: &str, code: BlobId) {
    for section in JUDGED_BY {
        keeps(ctx, codes, program, code, section);
    }
}

fn keep_interface(ctx: &ExecCtx, codes: &Codes, program: &str, code: BlobId) {
    for section in INTERFACE {
        keeps(ctx, codes, program, code, section);
    }
}

// Code that can't be read says nothing for good.
fn keeps(ctx: &ExecCtx, codes: &Codes, program: &str, code: BlobId, section: &'static str) {
    if let Ok(said) = codes.says(program, code, section) {
        DECLARES.put(ctx, &declared(code, section), &said);
    }
}

/// Drops what is kept of those of `codes` that no program runs any more and no change waits to bring.
pub(crate) fn forget(ctx: &ExecCtx, codes: Vec<BlobId>) -> Result<(), Error> {
    if codes.is_empty() {
        return Ok(());
    }
    let programs = PROGRAMS.all(ctx)?.into_iter();
    let runs: BTreeSet<BlobId> = programs.map(|(_, entry)| entry.code).collect();
    for code in codes {
        if runs.contains(&code) || is_brought(ctx, &code)? {
            continue;
        }
        for section in kept_sections() {
            DECLARES.remove(ctx, &declared(code, section));
        }
    }
    Ok(())
}

fn declared(code: BlobId, section: &str) -> (Vec<u8>, String) {
    (abi::encode(&code), section.to_owned())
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
        let kept = kept_sections().find(|kept| *kept == name);
        let said = kept.map(|kept| self.known(code, kept)).transpose()?;
        match said.flatten() {
            Some(said) => Ok(said.map_or(Section::Absent, Section::Read)),
            None => self.read_out(program, code, name),
        }
    }

    fn read_out(&self, program: &str, code: BlobId, name: &str) -> Result<Section, Error> {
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

    /// What a code says of itself in a section that is kept, none where it has none. A change of code
    /// that can't be read is refused.
    pub(crate) fn says(
        &self,
        program: &str,
        code: BlobId,
        section: &'static str,
    ) -> Result<Option<Vec<u8>>, Error> {
        if let Some(said) = self.known(code, section)? {
            return Ok(said);
        }
        let said = match self.read_out(program, code, section)? {
            Section::Read(payload) => Some(payload),
            Section::Absent => None,
            Section::Unread(why) => return Err(not_found(why)),
        };
        self.said.borrow_mut().insert((code, section), said.clone());
        Ok(said)
    }

    /// Whether `says` can answer of a code: what it says is kept, or the code itself is held.
    pub(crate) fn can_tell(&self, code: BlobId, section: &'static str) -> Result<bool, Error> {
        Ok(self.known(code, section)?.is_some() || self.ctx.blob_stat(code).is_some())
    }

    fn known(&self, code: BlobId, section: &'static str) -> Result<Option<Option<Vec<u8>>>, Error> {
        if let Some(said) = self.said.borrow().get(&(code, section)) {
            return Ok(Some(said.clone()));
        }
        let kept = DECLARES.get(self.ctx, &declared(code, section))?;
        if let Some(said) = &kept {
            self.said.borrow_mut().insert((code, section), said.clone());
        }
        Ok(kept)
    }
}
