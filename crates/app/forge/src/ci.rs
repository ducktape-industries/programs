//! What forge tells the program in the role `ci`: each event an op makes but what a check said, kept
//! while the op runs and told in calls at its end, before it answers. A refusal undoes nothing here:
//! it is said on the commit it was about, and takes a staged change out of its merge line.
use ::program::{Ctx, Error, ExecCtx, Ticket};
use awaits_contract::{AwaitedCall, BringTo, Ends as _};
use forge_ci_contract::Op;

use crate::ends::Work;
use crate::state::UNTOLD_CI;
use crate::{CheckState, CommitStatus, Watched};

pub(crate) fn tell(ctx: &ExecCtx, event: &Watched) -> Result<(), Error> {
    let somebody_hears = ctx.env().role(forge_ci_contract::ROLE).is_ok();
    let is_what_a_check_said = matches!(event, Watched::Status { .. });
    if is_what_a_check_said || !somebody_hears {
        return Ok(());
    }
    let mut untold = UNTOLD_CI.get(ctx)?.unwrap_or_default();
    untold.push(event.clone());
    UNTOLD_CI.put(ctx, &untold);
    Ok(())
}

fn is_staged(event: &Watched) -> bool {
    matches!(event, Watched::Staged { .. })
}

/// The call that told the program in the role `ci`, and its refusal where it took none of it.
pub(crate) struct Told {
    pub ticket: Ticket,
    pub refused: Option<Error>,
}

pub(crate) async fn told(ctx: &Ctx, heard_by_its_caller: bool) -> Result<Option<Told>, Error> {
    let mut told = None;
    loop {
        let untold = UNTOLD_CI.get(ctx)?.unwrap_or_default();
        if untold.is_empty() {
            return Ok(told);
        }
        UNTOLD_CI.remove(ctx);
        let (staged, happened): (Vec<_>, Vec<_>) = untold.into_iter().partition(is_staged);
        if !happened.is_empty() {
            let this = call(ctx, happened, heard_by_its_caller).await?;
            told = told.or(Some(this));
        }
        for event in staged {
            call(ctx, vec![event], false).await?;
        }
    }
}

async fn call(ctx: &Ctx, events: Vec<Watched>, held: bool) -> Result<Told, Error> {
    let ci = ctx.env().role(forge_ci_contract::ROLE)?.clone();
    let happened = Op::Happened {
        events: events.clone(),
    };
    let mut call = ctx.call_raw(ci.clone(), abi::encode(&happened));
    let ticket = call.ticket()?;
    if held {
        let program = ci;
        let checks = BringTo::Work(abi::encode(&Work::Checks(ticket)));
        ctx.hold(AwaitedCall { program, ticket }, checks)?;
    }
    let refused = call.await.err();
    if let Some(refused) = &refused {
        for event in &events {
            refused_commit(ctx, event, &refused.message)?;
        }
    }
    Ok(Told { ticket, refused })
}

fn refused_commit(ctx: &ExecCtx, event: &Watched, refusal: &str) -> Result<(), Error> {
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
        } => (repo, commit, Some(into)),
        _ => return Ok(()),
    };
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
        Some(into) => crate::line::ci_refused(ctx, repo, into, commit, first_line),
        None => Ok(()),
    }
}
