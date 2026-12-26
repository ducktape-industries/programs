//! What each files op needs of the access program, and who owns each key: a path by the account
//! that created it (beneath a program's root alone, or beside the program its meta names to take it
//! out), a home by the account it is recorded to (`homes.rs`), and a program's root as files' params
//! name it (`paths.rs`).
use ::program::{Error, Need, Ownership, Party, QueryCtx, Resource};

use crate::commit::needs as commit_needs;
use crate::objects::{At, Folders, file_at};
use crate::paths::{Keeper, Roots, change_path};
use crate::state::HEAD;
use crate::{AccountNumber, Node, Op};

#[allow(deprecated)]
pub(crate) fn needs(op: &Op) -> Vec<Need> {
    match op {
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
    }
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let Ok(segments) = change_path(key) else {
        return Ok(Resource::default());
    };
    let roots = Roots::read(ctx)?;
    let owner = match roots.keeper(&segments) {
        Some(Keeper::Home(home)) => {
            crate::homes::owner(ctx, &segments[0], home)?.map(Party::Account)
        }
        Some(Keeper::Program(program)) => Some(Party::Program(program.into())),
        None => created(ctx, &segments)?.map(Party::Account),
    };
    let carried = roots.carried(&segments) && owner.is_some();
    let default = match carried {
        true => kept_to_its_creator(ctx, &segments)?,
        false => None,
    };
    Ok(Resource { owner, default })
}

// The folders a put makes above its file are nobody's, or whoever put the first file for a page's
// messages would keep everyone else's out.
fn kept_to_its_creator(ctx: &QueryCtx, segments: &[String]) -> Result<Option<Ownership>, Error> {
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(None);
    };
    let file = match Folders::of(ctx).node(&head.root, segments, At::Head)? {
        Some(Node::File { file, .. }) => file,
        Some(Node::Symlink { .. }) => return Ok(Some(Ownership::Owner)),
        Some(Node::Dir { .. }) | None => return Ok(None),
    };
    let meta = file_at(ctx, &file, At::Head)?.meta;
    Ok(Some(match crate::guards::taken_out_by(&meta) {
        Some(program) => Ownership::Listed(vec![Party::Program(ctx.runs_as(program)?)]),
        None => Ownership::Owner,
    }))
}

fn created(ctx: &QueryCtx, segments: &[String]) -> Result<Option<AccountNumber>, Error> {
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(None);
    };
    let access = match Folders::of(ctx).above(&head.root, segments, At::Head)? {
        Some((folder, name)) => folder.access(&name)?,
        None => None,
    };
    Ok(access.and_then(|row| row.creator))
}
