//! The program: every op acts as the account the host resolved, and every op and
//! query is handed to its function in `ops.rs`, `commit.rs` or `queries.rs`.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::commit::commit;
use crate::ops::{pin, unpin};
use crate::queries;
use crate::{Op, Query, Reply};

pub struct Files;

impl Program for Files {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        if let Op::Watch { deliver } = op {
            return crate::watchers::watch(ctx, deliver);
        }
        if let Op::HoldHead { after } = op {
            return crate::hold::hold_head(ctx, after);
        }
        if let Op::Migrate {
            height,
            first,
            last,
        } = op
        {
            return crate::watchers::migrate(ctx, height, first, last);
        }
        let writer = ctx.sender()?;
        match op {
            Op::Commit {
                base,
                message,
                changes,
            } => commit(ctx, writer, base, message, changes),
            Op::Pin { name, snapshot } => pin(ctx, writer, name, snapshot),
            Op::Unpin { name } => unpin(ctx, name),
            Op::Watch { .. } => Ok(()),
            Op::Guard { path } => crate::guards::guard(ctx, path),
            Op::Unguard { path } => crate::guards::unguard(ctx, path),
            Op::AdoptOwners { kind, after, limit } => {
                crate::adopt::adopt_owners(ctx, &kind, after, limit)
            }
            Op::Vacate { paths } => crate::guards::vacate(ctx, paths),
            Op::HoldHead { .. } => Ok(()),
            Op::Migrate { .. } => Ok(()),
        }
    }

    // the only messages files wants answered are its watchers': a refusal there keeps the commit
    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn access(_: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        Ok(crate::gate::needs(op))
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::gate::resource(ctx, key)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::watchers::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::LinkPreviews { paths, page } => Ok(Reply::LinkPreviews(crate::previews::read(
                ctx,
                paths.clone(),
                &page,
            )?)),
            Query::LinkPreview { path, lines } => Ok(Reply::LinkPreview(crate::previews::preview(
                ctx, &path, lines,
            )?)),
            Query::Head => Ok(Reply::Head(queries::head(ctx)?)),
            Query::Snapshot { id } => Ok(Reply::Snapshot(queries::snapshot(ctx, &id)?)),
            Query::History { page } => Ok(Reply::History(queries::history(ctx, &page)?)),
            Query::Stat { path, at } => {
                let (snapshot, entry) = queries::stat(ctx, &path, at.as_ref())?;
                Ok(Reply::Stat { snapshot, entry })
            }
            Query::List { path, at, page } => {
                let (snapshot, entries) = queries::list(ctx, &path, at.as_ref(), &page)?;
                Ok(Reply::Listing { snapshot, entries })
            }
            Query::Read {
                path,
                at,
                offset,
                len,
            } => Ok(Reply::Contents(queries::read(
                ctx,
                &path,
                at.as_ref(),
                offset,
                len,
            )?)),
            Query::Find { prefix, at, page } => {
                let (snapshot, entries) = queries::find(ctx, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Listing { snapshot, entries })
            }
            Query::Grep {
                pattern,
                prefix,
                at,
                page,
            } => {
                let (snapshot, hits) = queries::grep(ctx, &pattern, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Hits { snapshot, hits })
            }
            Query::Diff { from, to, prefix } => {
                Ok(Reply::Diff(queries::diff(ctx, &from, &to, &prefix)?))
            }
            Query::Pins { page } => Ok(Reply::Pins(queries::pins(ctx, &page)?)),
            Query::Pin { name } => Ok(Reply::Pin(queries::pin(ctx, &name)?)),
            Query::Guarded { path } => Ok(Reply::Guarded(crate::guards::guarded(ctx, &path)?)),
            Query::Owner { path } => Ok(Reply::Owner(crate::guards::owner(ctx, &path)?)),
            Query::GrepAny {
                patterns,
                fold,
                prefix,
                at,
                page,
            } => {
                let (snapshot, hits) =
                    queries::grep_any(ctx, &patterns, fold, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Found { snapshot, hits })
            }
            Query::GrepFiles {
                patterns,
                fold,
                prefix,
                at,
                count,
                page,
            } => {
                let (snapshot, files) =
                    queries::grep_files(ctx, &patterns, fold, &prefix, at.as_ref(), count, &page)?;
                Ok(Reply::Matched { snapshot, files })
            }
        }
    }
}

#[cfg(feature = "program")]
::program::export!(Files);
