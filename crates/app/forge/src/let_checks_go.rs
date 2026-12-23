//! `LetChecksGo` lets go of what forge kept while it ran checks itself, a page a block: its own
//! statuses still pending end superseded, and each run's rows go with its hold on files. A program
//! that takes the role `ci` asks for it as it arrives, and hears first which squashes wait for it.
use ::program::{Error, ExecCtx, Range, invalid};
use identity_contract::account_of;
use scheduler_contract::again_next_block;
use store::Set;

use crate::state::STATUSES;
use crate::{CheckState, CommitStatus, Op, Principal};

const ROWS: &[u8] = b"ci-";
const COUNTERS: [&[u8]; 2] = [b"ci-last-run", b"ci-last-check"];
pub(crate) const CHECKED: Set<(String, String, u64)> = Set::new("ci-by-commit/");
const RUNS: &[u8] = b"ci-runs/";
const HELD_BY_RUN: &[u8] = b"ci-run/";

pub(crate) fn let_checks_go(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let limit = crate::collect::bounded(ctx, limit)?;
    if after.is_none() {
        crate::line::tell_ci_what_waits_for_it(ctx)?;
    }
    let mut range = Range::prefix(ROWS).limit(limit);
    if let Some(after) = &after {
        if !after.starts_with(ROWS) {
            return Err(invalid(
                "after is a cursor this op answered, or null for the first page",
            ));
        }
        range = range.after(after);
    }
    let own = account_of(ctx, &ctx.env().program)?.map(Principal::Account);
    let rows = ctx.scan(range);
    let full = rows.len() as u64 == limit;
    let next = rows.last().filter(|_| full).map(|row| row.key.clone());
    for row in rows {
        if COUNTERS.contains(&row.key.as_slice()) {
            continue;
        }
        if let (true, Some(own)) = (CHECKED.owns(&row.key), &own) {
            let (repo, commit, _) = CHECKED.key_of(&row.key)?;
            end_pending(ctx, own, repo, commit)?;
        }
        if let Some(run) = row.key.strip_prefix(RUNS) {
            ctx.blob_release_lines([HELD_BY_RUN, run].concat());
        }
        ctx.delete(row.key);
    }
    if let Some(after) = next.clone() {
        let after = Some(after);
        again_next_block(ctx, &Op::LetChecksGo { after, limit })?;
    }
    Ok(next)
}

fn end_pending(ctx: &ExecCtx, own: &Principal, repo: String, commit: String) -> Result<(), Error> {
    let own_here = STATUSES.prefix_of(&(repo.clone(), commit.clone(), own.clone()));
    let mut pending = STATUSES.scan(ctx, own_here)?;
    pending.retain(|(_, status)| status.state == CheckState::Pending);
    for ((repo, commit, _, _), status) in pending {
        let ended = CommitStatus {
            state: CheckState::Superseded { by: None },
            height: ctx.env().height,
            ..status
        };
        crate::checks::record(ctx, repo, commit, ended)?;
    }
    Ok(())
}
