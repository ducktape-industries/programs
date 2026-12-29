//! A folder's tool files as a model is told of them, kept at the folder's tree and at what runs: an
//! unchanged folder is read once, for every agent and every model call that offers it. Each file is a
//! row of its own, in the order the folder lists them, so what names one tool reads that one alone.
use ::program::{BlobId, Error, QueryCtx, unexpected_reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use super::{FileTool, Keeps, Schemas, Shown, checked, listed, settle};

pub(crate) const FOLDERS: Map<String, ToolFolder> = Map::new("tools-in-folder/");
pub(crate) const FILES: Map<(String, String), ToolRead> = Map::new("tool-file/");

/// The tree a folder's rows of `FILES` are of, and the roster of programs that ran as they were read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolFolder {
    pub tree: BlobId,
    pub roster: Vec<(String, BlobId)>,
}

pub(super) struct ToolFile {
    pub stem: String,
    pub path: String,
    pub read: ToolRead,
}

/// What a model is told of a tool file (its schema as JSON) and how a call of it is shown, or why the
/// file is left out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolRead {
    LeftOut {
        why: String,
    },
    Offered {
        description: String,
        schema: String,
        shown: Shown,
    },
}

impl ToolRead {
    pub(super) fn of(checked: Result<FileTool, String>) -> ToolRead {
        match checked {
            Ok(tool) => ToolRead::Offered {
                schema: crate::tools::offered(tool.schema(), tool.shown.answer).to_string(),
                description: tool.description,
                shown: tool.shown,
            },
            Err(why) => ToolRead::LeftOut { why },
        }
    }
}

pub(super) enum Stands {
    Absent,
    Kept { snapshot: BlobId },
    Changed { snapshot: BlobId, tree: BlobId },
}

// the snapshot and the tree a folder is at now; none where it is not there
fn now(ctx: &QueryCtx, folder: &str) -> Result<Option<(BlobId, BlobId)>, Error> {
    let asked = files_contract::Query::Stat {
        path: folder.to_owned(),
        at: None,
    };
    let (snapshot, entry) = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Stat { snapshot, entry } => (snapshot, entry),
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
    };
    Ok(match (snapshot, entry.map(|entry| entry.node)) {
        (Some(snapshot), Some(files_contract::Node::Dir { tree, .. })) => Some((snapshot, tree)),
        _ => None,
    })
}

fn stands(
    ctx: &QueryCtx,
    folder: &str,
    is_of: impl FnOnce(&ToolFolder) -> bool,
) -> Result<Stands, Error> {
    let Some((snapshot, tree)) = now(ctx, folder)? else {
        return Ok(Stands::Absent);
    };
    let kept = FOLDERS.get(ctx, &folder.to_owned())?;
    let kept = kept
        .filter(|kept| kept.tree == tree)
        .is_some_and(|kept| is_of(&kept));
    Ok(match kept {
        true => Stands::Kept { snapshot },
        false => Stands::Changed { snapshot, tree },
    })
}

// how the folder's files are kept of the tree it is at, whatever ran as they were read
pub(super) fn whatever_ran(ctx: &QueryCtx, folder: &str) -> Result<Stands, Error> {
    stands(ctx, folder, |_| true)
}

fn key(folder: &str, name: &str) -> (String, String) {
    (folder.to_owned(), format!("{name}.toml"))
}

pub(super) fn kept(ctx: &QueryCtx, folder: &str, name: &str) -> Result<Option<ToolRead>, Error> {
    FILES.get(ctx, &key(folder, name))
}

// the tool files a changed folder is read from
pub(super) fn unlisted(
    ctx: &QueryCtx,
    folder: &str,
    roster: &[(String, BlobId)],
) -> Result<Vec<String>, Error> {
    match stands(ctx, folder, |kept| kept.roster == roster)? {
        Stands::Absent | Stands::Kept { .. } => Ok(Vec::new()),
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
    let (snapshot, tree) = match stands(ctx.query_ctx(), folder, |kept| kept.roster == roster)? {
        Stands::Absent => return Ok(None),
        Stands::Kept { snapshot } => return Ok(Some((snapshot, every(ctx.query_ctx(), folder)?))),
        Stands::Changed { snapshot, tree } => (snapshot, tree),
    };
    let mut schemas = Schemas::default();
    let files: Vec<ToolFile> = listed(ctx.query_ctx(), folder, snapshot)?
        .into_iter()
        .map(|(stem, path)| {
            let read = checked(
                ctx,
                &stem,
                &path,
                Some(files_trait::Snapshot::named(snapshot)),
                &mut schemas,
            );
            let read = ToolRead::of(read);
            ToolFile { stem, path, read }
        })
        .collect();
    if let Some(ctx) = ctx.writes() {
        let paths = files.iter().map(|file| file.path.clone());
        let read_whole = crate::copies::unread(ctx, paths)?.is_empty();
        if read_whole {
            let kept = FILES.scan(ctx, FILES.prefix_of(&folder.to_owned()))?;
            let rows = files
                .iter()
                .map(|file| (key(folder, &file.stem), &file.read));
            settle(ctx, FILES, kept, rows.collect());
            let roster = roster.to_vec();
            FOLDERS.put(ctx, &folder.to_owned(), &ToolFolder { tree, roster });
        }
    }
    Ok(Some((snapshot, files)))
}

fn every(ctx: &QueryCtx, folder: &str) -> Result<Vec<ToolFile>, Error> {
    let rows = FILES.scan(ctx, FILES.prefix_of(&folder.to_owned()))?;
    let files = rows.into_iter().map(|((_, name), read)| {
        let path = format!("{folder}/{name}");
        let stem = name.strip_suffix(".toml").unwrap_or(&name).to_owned();
        ToolFile { stem, path, read }
    });
    Ok(files.collect())
}
