//! A folder's tool files as a model is told of them, kept at the folder's tree and at what runs:
//! an unchanged folder is read once, for every agent and every model call that offers it.
use ::program::{BlobId, Error, QueryCtx, unexpected_reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use super::{FileTool, Keeps, Schemas, checked, listed};
use crate::ToolKind;

pub(crate) const FOLDERS: store::Map<String, ToolFolder> = store::Map::new("tool-folder/");

/// A folder's tool files as read at one tree of it, while one roster of programs ran.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolFolder {
    pub tree: BlobId,
    pub roster: Vec<(String, BlobId)>,
    pub files: Vec<ToolFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolFile {
    pub stem: String,
    pub path: String,
    pub read: ToolRead,
}

/// What a model is told of a tool file (its schema as JSON) and the kind of act a call of it is, or
/// why the file is left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolRead {
    /// As it was kept before a tool's kind was: what runs has changed since, so it is read anew.
    Offered {
        description: String,
        schema: String,
    },
    LeftOut {
        why: String,
    },
    OfferedAs {
        description: String,
        schema: String,
        kind: Option<ToolKind>,
    },
}

impl ToolRead {
    pub(super) fn of(checked: Result<FileTool, String>) -> ToolRead {
        match checked {
            Ok(tool) => ToolRead::OfferedAs {
                kind: tool.kind(),
                schema: crate::tools::offered(tool.schema(), tool.answer).to_string(),
                description: tool.description,
            },
            Err(why) => ToolRead::LeftOut { why },
        }
    }
}

enum Stands {
    Absent,
    Kept(BlobId, Vec<ToolFile>),
    Changed { snapshot: BlobId, tree: BlobId },
}

fn stands(ctx: &QueryCtx, folder: &str, roster: &[(String, BlobId)]) -> Result<Stands, Error> {
    let asked = files_contract::Query::Stat {
        path: folder.to_owned(),
        at: None,
    };
    let (snapshot, entry) = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Stat { snapshot, entry } => (snapshot, entry),
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
    };
    let (Some(snapshot), Some(files_contract::Node::Dir { tree, .. })) =
        (snapshot, entry.map(|entry| entry.node))
    else {
        return Ok(Stands::Absent);
    };
    let kept = FOLDERS.get(ctx, &folder.to_owned())?;
    Ok(
        match kept.filter(|kept| kept.tree == tree && kept.roster == roster) {
            Some(kept) => Stands::Kept(snapshot, kept.files),
            None => Stands::Changed { snapshot, tree },
        },
    )
}

// the tool files a changed folder is read from
pub(super) fn unlisted(
    ctx: &QueryCtx,
    folder: &str,
    roster: &[(String, BlobId)],
) -> Result<Vec<String>, Error> {
    match stands(ctx, folder, roster)? {
        Stands::Absent | Stands::Kept(..) => Ok(Vec::new()),
        Stands::Changed { snapshot, .. } => {
            let files = listed(ctx, folder, snapshot)?;
            Ok(files.into_iter().map(|(_, path)| path).collect())
        }
    }
}

// the folder's tool files and the snapshot they stand at; none where the folder is not there
pub(super) fn read(
    ctx: &dyn Keeps,
    folder: &str,
    roster: &[(String, BlobId)],
) -> Result<Option<(BlobId, Vec<ToolFile>)>, Error> {
    let (snapshot, tree) = match stands(ctx.query_ctx(), folder, roster)? {
        Stands::Absent => return Ok(None),
        Stands::Kept(snapshot, files) => return Ok(Some((snapshot, files))),
        Stands::Changed { snapshot, tree } => (snapshot, tree),
    };
    let mut schemas = Schemas::default();
    let files: Vec<ToolFile> = listed(ctx.query_ctx(), folder, snapshot)?
        .into_iter()
        .map(|(stem, path)| {
            let read = checked(ctx, &stem, &path, Some(snapshot), &mut schemas);
            let read = ToolRead::of(read);
            ToolFile { stem, path, read }
        })
        .collect();
    if let Some(ctx) = ctx.writes() {
        let paths = files.iter().map(|file| file.path.clone());
        let read_whole = crate::copies::unread(ctx, paths)?.is_empty();
        if read_whole {
            let kept = ToolFolder {
                tree,
                roster: roster.to_vec(),
                files: files.clone(),
            };
            FOLDERS.put(ctx, &folder.to_owned(), &kept);
        }
    }
    Ok(Some((snapshot, files)))
}
