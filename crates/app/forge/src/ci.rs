//! What forge tells the program in the role `ci`: each event as it happens, in a message whose
//! refusal never fails forge's write. A refused commit gets a status that says so, and the change
//! whose merge line staged it leaves that line.
use ::program::{Error, ExecCtx, MessageId, Outcome, Reply};

use crate::state::{TELLING_CI, ToldCi};
use crate::{CheckState, CommitStatus, Watched};

pub(crate) fn tell(ctx: &ExecCtx, event: &Watched) {
    let Some(ci) = ctx.env().roles.get(forge_ci_contract::ROLE).cloned() else {
        return;
    };
    let is_what_a_check_said = matches!(event, Watched::Status { .. });
    if is_what_a_check_said {
        return;
    }
    let heard = forge_ci_contract::Op::Heard(event.clone());
    let message = ctx.emit(ci, &heard, Reply::Wanted);
    if let Some(told) = commit_of(event) {
        TELLING_CI.put(ctx, &message.seq, &told);
    }
}

fn commit_of(event: &Watched) -> Option<ToldCi> {
    let (repo, commit, into) = match event {
        Watched::Moved {
            repo,
            new: Some(commit),
            ..
        } => (repo, commit, None),
        Watched::Opened { repo, head, .. } | Watched::Head { repo, head, .. } => (repo, head, None),
        Watched::Dispatched { repo, commit, .. } => (repo, commit, None),
        Watched::Staged {
            repo, commit, into, ..
        } => (repo, commit, Some(into.clone())),
        _ => return None,
    };
    Some(ToldCi {
        repo: repo.clone(),
        commit: commit.clone(),
        into,
    })
}

pub(crate) fn answered(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some(told) = TELLING_CI.get(ctx, &id.seq)? else {
        return Ok(());
    };
    TELLING_CI.remove(ctx, &id.seq);
    match outcome {
        Outcome::Rejected(refused) => refused_commit(ctx, told, &refused.message),
        _ => Ok(()),
    }
}

fn refused_commit(ctx: &ExecCtx, told: ToldCi, refusal: &str) -> Result<(), Error> {
    let ToldCi { repo, commit, into } = told;
    let first_line = refusal.lines().next().unwrap_or_default();
    if let Some(forge) = crate::checks::itself(ctx)? {
        let status = CommitStatus {
            reporter: forge,
            context: format!("ci refused this commit: {first_line}"),
            state: CheckState::Errored,
            url: None,
            height: ctx.env().height,
        };
        crate::checks::record(ctx, repo.clone(), commit.clone(), status)?;
    }
    match into {
        Some(into) => crate::line::ci_refused(ctx, &repo, &into, &commit, first_line),
        None => Ok(()),
    }
}
