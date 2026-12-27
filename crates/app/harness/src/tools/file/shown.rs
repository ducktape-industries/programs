//! How a call of a written tool is shown to whoever follows its agent, found in what harness keeps of
//! the tool files as a model call reads them (`folder`, `brought`). It comes of a file's text alone, so
//! what is kept of the text there is now answers for it, whatever has been deployed since.
use ::program::{BlobId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

use super::brought::{self, Brought};
use super::folder::{self, Stands, ToolRead};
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

pub(crate) enum Found {
    Shown(Shown),
    NoTool,
    /// Its file or its program's code changed since a model call last read them.
    NotKept,
}

/// What stands of the tools written for one agent, its own folder before the shared one and what
/// programs bring after both; each is read as it is asked for.
pub(crate) struct Kept {
    folders: Vec<(String, Option<Stands>)>,
    brought: Brought,
    brought_is_whole: bool,
}

impl Kept {
    pub(crate) fn of(ctx: &QueryCtx, agent: AccountNumber) -> Kept {
        let folders = folders(ctx, agent).unwrap_or_else(|_| vec![SHARED.to_owned()]);
        let folders = folders.into_iter().map(|folder| {
            let stands = folder::whatever_ran(ctx, &folder).ok();
            (folder, stands)
        });
        let runs: Vec<(String, BlobId)> = crate::schema::roster(ctx).unwrap_or_default();
        let mut brings = brought::BROUGHT.get(ctx).ok().flatten().unwrap_or_default();
        brings.tools.retain(|tool| {
            let mut runs = runs.iter();
            runs.any(|(program, code)| (program, code) == (&tool.program, &tool.code))
        });
        Kept {
            folders: folders.collect(),
            brought_is_whole: brings.roster == runs,
            brought: brings,
        }
    }

    pub(crate) fn find(&self, ctx: &QueryCtx, name: &str) -> Found {
        for (folder, stands) in &self.folders {
            match stands {
                Some(Stands::Absent) => continue,
                Some(Stands::Kept { .. }) => {}
                Some(Stands::Changed { .. }) | None => return Found::NotKept,
            }
            match folder::kept(ctx, folder, name) {
                Ok(Some(read)) => return found(read),
                Ok(None) => {}
                Err(_) => return Found::NotKept,
            }
        }
        let tool = self.brought.tools.iter().find(|tool| tool.name == name);
        match tool.map(|tool| tool.kept(ctx)) {
            Some(Ok(Some(kept))) => found(kept.read),
            Some(Ok(None) | Err(_)) => Found::NotKept,
            None if self.brought_is_whole => Found::NoTool,
            None => Found::NotKept,
        }
    }
}

fn found(read: ToolRead) -> Found {
    match read {
        ToolRead::Offered { shown, .. } => Found::Shown(shown),
        ToolRead::LeftOut { .. } => Found::NoTool,
    }
}
