//! The tool files running programs bring in their code, as a model is told of them, kept at what
//! runs, for every agent and every model call: a program that moves has its own code read again.
use ::program::{BlobId, Error, tools};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use super::{Keeps, Schemas, ToolRead, made};
use crate::schema::kept_section;

pub(crate) const BROUGHT: store::Item<Brought> = store::Item::new("brought-tools");

/// The tool files of every program one roster runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub roster: Vec<(String, BlobId)>,
    pub tools: Vec<BroughtTool>,
    pub problems: Vec<String>,
}

/// One of them: its text, which a call runs, and what a model is told of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BroughtTool {
    pub name: String,
    pub text: String,
    pub program: String,
    pub code: BlobId,
    pub read: ToolRead,
}

pub(super) fn read(ctx: &dyn Keeps, roster: &[(String, BlobId)]) -> Result<Brought, Error> {
    let kept = BROUGHT.get(ctx.query_ctx())?;
    if let Some(kept) = kept.filter(|kept| kept.roster == roster) {
        return Ok(kept);
    }
    let mut schemas = Schemas::default();
    let mut brings = Brought {
        roster: roster.to_vec(),
        ..Brought::default()
    };
    for (program, code) in roster {
        let section = kept_section(ctx, program, *code, tools::FILES_SECTION);
        let Ok(Some(section)) = section else {
            continue;
        };
        let Ok(files) = abi::decode::<Vec<(String, String)>>(&section) else {
            let section = tools::FILES_SECTION;
            let problem = format!("{program}'s {section} section does not read");
            brings.problems.push(problem);
            continue;
        };
        brings
            .tools
            .extend(files.into_iter().map(|(name, text)| BroughtTool {
                read: ToolRead::of(made(ctx, &name, &text, &mut schemas)),
                name,
                text,
                program: program.clone(),
                code: *code,
            }));
    }
    if let Some(ctx) = ctx.writes() {
        BROUGHT.put(ctx, &brings);
    }
    Ok(brings)
}
