//! What each files op needs of the access program, and who owns each key: a path by the account
//! that created it (beneath a program's root alone, or beside the program its meta names to take it
//! out), a home by the account it is recorded to (`homes.rs`), and a program's root as files' params
//! name it (`paths.rs`).
use ::program::{Error, Need, Ownership, Party, QueryCtx, Resource};

use crate::Op;
use crate::commit::needs as commit_needs;
use crate::now::{Made, Tree};
use crate::objects::{At, Folders, file_at};
use crate::paths::{Keeper, Roots, change_path};
use crate::tables::Standing;

#[allow(deprecated)]
pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::Tool(tool) => crate::tool_answer::needs(ctx, tool)?,
        Op::Commit { changes, .. } | Op::SealedCommit { changes, .. } => commit_needs(changes),
        Op::SealPersonal { path, .. } | Op::SealProgramPersonal { path, .. } => {
            vec![Need::write(path.clone())]
        }
        Op::PublishPersonal { changes, .. } => commit_needs(changes),
        Op::CloseSealed { path, .. } => vec![Need::delete(path.clone())],
        Op::SealFolderBeside { path, to, .. } => {
            vec![Need::write(path.clone()), Need::write(to.clone())]
        }
        Op::SealPersonalBeside { to, .. } => vec![Need::write(to.clone())],
        Op::DropWatch
        | Op::Guard { .. }
        | Op::Unguard { .. }
        | Op::AdoptOwners { .. }
        | Op::Vacate { .. }
        | Op::SealFolder { .. }
        | Op::RequestFolderKey { .. }
        | Op::DeliverFolderKeys { .. }
        | Op::RotateFolderKey { .. }
        | Op::PublishKeyPackages { .. }
        | Op::CommitFolder { .. }
        | Op::Rejoin { .. }
        | Op::SetFileLimit { .. }
        | Op::OpenLanes
        | Op::SweepRemoved
        | Op::CarryOn => Vec::new(),
    })
}

/// Whose each path is, for a question that names many: what the paths share is read once.
pub(crate) struct Owners<'a> {
    roots: Roots,
    folders: Folders<'a>,
}

impl<'a> Owners<'a> {
    pub(crate) fn read(ctx: &'a QueryCtx) -> Result<Self, Error> {
        Ok(Owners {
            roots: Roots::read(ctx)?,
            folders: Folders::of(ctx),
        })
    }

    fn stands(&self, path: &[String]) -> Result<Option<Made>, Error> {
        Tree::now(self.folders.ctx())?.itself(&self.folders, path)
    }

    pub(crate) fn of(&self, path: &[String]) -> Result<Option<Party>, Error> {
        Ok(match self.roots.keeper(path) {
            Some(Keeper::Home(home)) => {
                crate::homes::owner(self.folders.ctx(), &path[0], home)?.map(Party::Account)
            }
            Some(Keeper::Program(program)) => Some(Party::Program(program.into())),
            None => {
                let creator = self.stands(path)?.and_then(|made| made.creator);
                creator.map(Party::Account)
            }
        })
    }
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let Ok(segments) = change_path(key) else {
        return Ok(Resource::default());
    };
    let owners = Owners::read(ctx)?;
    let owner = owners.of(&segments)?;
    let carried = owners.roots.carried(&segments) && owner.is_some();
    let default = match carried {
        true => kept_to_its_creator(ctx, owners.stands(&segments)?)?,
        false => None,
    };
    Ok(Resource { owner, default })
}

// The folders a put makes above its file are nobody's, or whoever put the first file for a page's
// messages would keep everyone else's out.
fn kept_to_its_creator(ctx: &QueryCtx, stands: Option<Made>) -> Result<Option<Ownership>, Error> {
    let file = match stands.map(|made| made.is) {
        Some(Standing::File { file, .. }) => file,
        Some(Standing::Symlink { .. }) => return Ok(Some(Ownership::Owner)),
        Some(Standing::Folder | Standing::Landed) | None => return Ok(None),
    };
    let meta = file_at(ctx, &file, At::Head)?.meta;
    Ok(Some(match crate::guards::taken_out_by(&meta) {
        Some(program) => Ownership::Listed(vec![Party::Program(ctx.runs_as(program)?)]),
        None => Ownership::Owner,
    }))
}
