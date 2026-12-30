//! The tool files running programs bring in their code, as a model is told of them, kept at what runs,
//! for every agent and every model call: a program that moves has its own code read again. One row
//! lists them and each is a row of its own, so what names one tool reads that one alone.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, QueryCtx, tools};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map};

use super::{Keeps, Schemas, ToolRead, made, settle};
use crate::schema::{Section, kept_section};

pub(crate) const BROUGHT: Item<Brought> = Item::new("tools-brought");
pub(crate) const TEXTS: Map<(String, String), BroughtText> = Map::new("tool-brought/");

/// The tool files of every program one roster runs, in the roster's order.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub roster: Vec<(String, BlobId)>,
    pub tools: Vec<BroughtTool>,
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BroughtTool {
    pub name: String,
    pub program: String,
    pub code: BlobId,
}

/// One of them, by its program and its name: its text, which a call runs, and what a model is told of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BroughtText {
    pub text: String,
    pub read: ToolRead,
}

impl BroughtTool {
    fn key(&self) -> (String, String) {
        (self.program.clone(), self.name.clone())
    }

    pub(super) fn kept(&self, ctx: &QueryCtx) -> Result<Option<BroughtText>, Error> {
        TEXTS.get(ctx, &self.key())
    }
}

#[derive(Default)]
pub(super) struct Read {
    pub tools: Vec<(BroughtTool, BroughtText)>,
    pub problems: Vec<String>,
}

fn listed(ctx: &QueryCtx, roster: &[(String, BlobId)]) -> Result<Option<Brought>, Error> {
    Ok(BROUGHT.get(ctx)?.filter(|kept| kept.roster == roster))
}

pub(super) fn read(ctx: &dyn Keeps, roster: &[(String, BlobId)]) -> Result<Read, Error> {
    if let Some(kept) = listed(ctx.query_ctx(), roster)? {
        let mut texts: BTreeMap<(String, String), BroughtText> =
            TEXTS.all(ctx.query_ctx())?.into_iter().collect();
        let tools = kept.tools.into_iter();
        let tools = tools.filter_map(|tool| {
            let text = texts.remove(&tool.key())?;
            Some((tool, text))
        });
        return Ok(Read {
            tools: tools.collect(),
            problems: kept.problems,
        });
    }
    let mut schemas = Schemas::default();
    let mut tools = Vec::new();
    let mut problems = Vec::new();
    for (program, code) in roster {
        let section = kept_section(ctx, program, *code, Section::ToolFiles);
        let Ok(Some(section)) = section else {
            continue;
        };
        let Ok(files) = abi::decode::<Vec<(String, String)>>(&section) else {
            let section = tools::FILES_SECTION;
            problems.push(format!("{program}'s {section} section does not read"));
            continue;
        };
        tools.extend(files.into_iter().map(|(name, text)| {
            let read = ToolRead::of(made(ctx, &name, &text, &mut schemas));
            let tool = BroughtTool {
                name,
                program: program.clone(),
                code: *code,
            };
            (tool, BroughtText { text, read })
        }));
    }
    if let Some(ctx) = ctx.writes() {
        let rows = tools.iter().map(|(tool, text)| (tool.key(), text));
        settle(ctx, TEXTS, TEXTS.all(ctx)?, rows.collect());
        let kept = Brought {
            roster: roster.to_vec(),
            tools: tools.iter().map(|(tool, _)| tool.clone()).collect(),
            problems: problems.clone(),
        };
        BROUGHT.put(ctx, &kept);
    }
    Ok(Read { tools, problems })
}

// the text of the tool `name`, the first of that name
pub(super) fn text(
    ctx: &dyn Keeps,
    roster: &[(String, BlobId)],
    name: &str,
) -> Result<Option<String>, Error> {
    if let Some(kept) = listed(ctx.query_ctx(), roster)? {
        let Some(tool) = kept.tools.iter().find(|tool| tool.name == name) else {
            return Ok(None);
        };
        return Ok(tool.kept(ctx.query_ctx())?.map(|kept| kept.text));
    }
    let brings = read(ctx, roster)?;
    let mut tools = brings.tools.into_iter();
    let found = tools.find(|(tool, _)| tool.name == name);
    Ok(found.map(|(_, kept)| kept.text))
}
