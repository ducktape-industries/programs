//! What each files op needs of the access program, and who owns each key: a path by the account
//! that created it (alone beneath a program's root), a home by the account it is recorded to
//! (`homes.rs`), and a program's root as files' params name it (`paths.rs`).
use ::program::{Error, Need, Ownership, Party, QueryCtx, Resource};

use crate::commit::needs as commit_needs;
use crate::objects::{At, Folders};
use crate::paths::{Keeper, Roots, change_path};
use crate::state::HEAD;
use crate::{AccountNumber, Op};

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
        Op::Watch { .. }
        | Op::DropWatch
        | Op::Guard { .. }
        | Op::Unguard { .. }
        | Op::AdoptOwners { .. }
        | Op::Vacate { .. }
        | Op::HoldHead { .. }
        | Op::Migrate { .. }
        | Op::SealFolder { .. }
        | Op::RequestFolderKey { .. }
        | Op::DeliverFolderKeys { .. }
        | Op::RotateFolderKey { .. }
        | Op::PublishKeyPackages { .. }
        | Op::CommitFolder { .. }
        | Op::Sweep { .. }
        | Op::Rejoin { .. }
        | Op::SetFileLimit { .. }
        | Op::OpenLanes
        | Op::SweepRemoved
        | Op::CarryOn
        | Op::IndexExtensions { .. } => Vec::new(),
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
    Ok(Resource {
        owner,
        default: carried.then_some(Ownership::Owner),
    })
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
