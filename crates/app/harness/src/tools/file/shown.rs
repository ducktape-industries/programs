//! How a call of a written tool is shown to whoever follows its agent, found in what harness keeps of
//! the tool files as a model call reads them (`folder`, `brought`). It comes of a file's text alone, so
//! what is kept of the text there is now answers for it, whatever has been deployed since.
use ::program::{BlobId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

use super::brought::{BROUGHT, BroughtTool};
use super::folder::{self, ToolFile, ToolRead};
use super::{SHARED, folders};
use crate::ToolKind;
use crate::tools::Answer;

/// The words, the picture and the kind of a call of the tool, and what it answers the turn that makes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub doing: String,
    pub icon: Option<String>,
    pub kind: Option<ToolKind>,
    pub answer: Answer,
}

pub(crate) enum Found<'k> {
    Shown(&'k Shown),
    NoTool,
    /// Its file or its program's code changed since a model call last read them.
    NotKept,
}

/// What is kept of the tools written for one agent, its own folder before the shared one and what
/// programs bring after both.
pub(crate) struct Kept {
    folders: Vec<Option<Vec<ToolFile>>>,
    brought: Vec<BroughtTool>,
    brought_is_whole: bool,
}

impl Kept {
    pub(crate) fn of(ctx: &QueryCtx, agent: AccountNumber) -> Kept {
        let folders = folders(ctx, agent).unwrap_or_else(|_| vec![SHARED.to_owned()]);
        let folders = folders.iter();
        let folders = folders.map(|folder| folder::kept_now(ctx, folder).ok().flatten());
        let runs: Vec<(String, BlobId)> = crate::schema::roster(ctx).unwrap_or_default();
        let mut brings = BROUGHT.get(ctx).ok().flatten().unwrap_or_default();
        let is_running = |tool: &BroughtTool| {
            let mut runs = runs.iter();
            runs.any(|(program, code)| (program, code) == (&tool.program, &tool.code))
        };
        brings.tools.retain(is_running);
        Kept {
            folders: folders.collect(),
            brought_is_whole: brings.roster == runs,
            brought: brings.tools,
        }
    }

    pub(crate) fn find(&self, name: &str) -> Found<'_> {
        for files in &self.folders {
            let Some(files) = files else {
                return Found::NotKept;
            };
            if let Some(file) = files.iter().find(|file| file.stem == name) {
                return found(&file.read);
            }
        }
        match self.brought.iter().find(|tool| tool.name == name) {
            Some(tool) => found(&tool.read),
            None if self.brought_is_whole => Found::NoTool,
            None => Found::NotKept,
        }
    }
}

fn found(read: &ToolRead) -> Found<'_> {
    match read {
        ToolRead::OfferedShown { shown, .. } => Found::Shown(shown),
        ToolRead::LeftOut { .. } => Found::NoTool,
        ToolRead::Offered { .. } | ToolRead::OfferedAs { .. } => Found::NotKept,
    }
}
