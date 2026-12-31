//! The programs role as native tests read it: `Renamer` answers the renames its op sets and each
//! program rostered at `ROSTERED` under the id they leave it, and
//! `Rostered` answers every program rostered at `ROSTERED`, with no renames. Both answer what the code
//! carries that a test put there on the stand-in's own host. `held` and `carries` are what a stand-in of a
//! program's own test answers `Names` and `Carries` with.
use abi::open::{Later, Open};
use program::{Error, ExecCtx, Program, ProgramId, QueryCtx, carried_in, code};

use crate::{CarriedSections, Entry, Holder, PageRows, Query, Reply, Section, UnderName};

/// Each of these names, held by `holder` and with nothing at it.
pub fn held(names: Vec<ProgramId>, holder: Option<Holder>) -> Reply {
    let held = names.into_iter().map(|name| {
        Open::of(&UnderName {
            holder: holder.clone(),
            ..UnderName::unheld(name)
        })
    });
    Reply::Names(held.collect())
}

impl UnderName {
    /// `name`, which nobody holds and where nothing runs.
    pub fn unheld(name: ProgramId) -> UnderName {
        UnderName {
            names: vec![name],
            program: None,
            view: None,
            waits: Vec::new(),
            holder: None,
            makes_names: None,
            before: None,
            hears_all: false,
            brought: Later(None),
        }
    }
}

/// What the code of each of these programs holds in the sections asked for, as `said` gives it: none for
/// one that doesn't run.
pub fn carries(programs: Vec<ProgramId>, said: impl Fn(&str) -> Option<Vec<Section>>) -> Reply {
    let carried = programs.into_iter().filter_map(|program| {
        let sections = said(&program)?;
        Some(CarriedSections { program, sections })
    });
    Reply::Carries(PageRows {
        items: carried.collect(),
        next: None,
    })
}

pub struct Renamer;

const RENAMES: &[u8] = b"renames";

impl Program for Renamer {
    const NAME: &'static str = "programs";
    type Op = Vec<(ProgramId, ProgramId)>;
    type Query = Query;
    type Reply = Reply;

    fn execute(ctx: &ExecCtx, renames: Vec<(ProgramId, ProgramId)>) -> Result<(), Error> {
        ctx.set(RENAMES, abi::encode(&renames));
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let renames: Vec<(ProgramId, ProgramId)> = match ctx.get(RENAMES) {
            Some(bytes) => abi::decode(&bytes).map_err(program::kernel::error_from)?,
            None => Vec::new(),
        };
        match query {
            Query::Changes { .. } => Ok(no_changes()),
            Query::Renames(_) => Ok(Reply::Renames(renames)),
            Query::Program(asked) => {
                let now = renames.iter().fold(asked, |id, (from, to)| {
                    let moved = *from == id;
                    if moved { to.clone() } else { id }
                });
                Ok(rostered(ctx, now))
            }
            Query::Carries {
                programs, sections, ..
            } => Ok(carried_by_all(ctx, programs, &sections)),
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's programs role does not answer {other:?}"),
            )),
        }
    }
}

fn rostered(ctx: &QueryCtx, program: ProgramId) -> Reply {
    Reply::Program {
        height: ctx.env().height,
        entry: Some(Entry {
            program,
            code: ROSTERED,
            params: Vec::new(),
        }),
    }
}

/// What the code at `ROSTERED` carries, whichever program it is asked of.
pub fn carried_by_all(ctx: &QueryCtx, programs: Vec<ProgramId>, sections: &[String]) -> Reply {
    let carried = match ctx.blob_get(ROSTERED) {
        Some(code) => carried_in(&code.body, sections),
        None => vec![Section::Unread("the test put no code there".to_owned()); sections.len()],
    };
    carries(programs, |_| Some(carried.clone()))
}

pub struct Rostered;

pub const ROSTERED: abi::BlobId = abi::BlobId::Sha256([9; 32]);

impl Program for Rostered {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = Query;
    type Reply = Reply;

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Changes { .. } => Ok(no_changes()),
            Query::Program(program) => Ok(rostered(ctx, program)),
            Query::Renames(_) => Ok(Reply::Renames(Vec::new())),
            Query::Carries {
                programs, sections, ..
            } => Ok(carried_by_all(ctx, programs, &sections)),
            other => Err(Error::new(
                code::UNSUPPORTED,
                format!("the test's roster does not answer {other:?}"),
            )),
        }
    }
}

/// A roster that has stood unchanged since founding.
pub fn no_changes() -> Reply {
    Reply::Changes {
        as_one: true,
        page: PageRows {
            items: Vec::new(),
            next: None,
        },
    }
}
