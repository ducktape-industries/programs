//! What forge-ci answers: its rows as the contract's own shapes.
use ::program::{Error, QueryCtx};
use abi::open::Open;
use forge_ci_contract::{Check, Event, Need, PageRequest, PageResponse, Query, Reply, Run, Target};

use crate::state::{
    CHECKS, CHECKS_AT_COMMIT, CheckRow, ENROLLED, RUNS, RUNS_OF_EVENT, RunRow, load_check, load_run,
};
use crate::{announced, enrolment, hearing, keeps, offers, runs};

pub(crate) fn answer(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Enrolled { repo } => Reply::Enrolled(ENROLLED.get(ctx, &repo)?.map(Open::from)),
        Query::Repos { page } => {
            let on = ENROLLED.range(ctx, &page)?;
            Reply::Repos(on.try_map(|(repo, enrolment)| Ok((repo, enrolment.into())))?)
        }
        Query::Run { id } => Reply::Run(RUNS.get(ctx, &id)?.map(run)),
        Query::Runs { repo, event, page } => Reply::Runs(runs(ctx, repo, &event, &page)?),
        Query::Latest { repo, event, page } => Reply::Latest(latest(ctx, repo, &event, &page)?),
        Query::Check { id } => {
            let row = CHECKS.get(ctx, &id)?;
            Reply::Check(row.map(|row| check(ctx, row)).transpose()?)
        }
        Query::Checks { repo, commit, page } => {
            let at = CHECKS_AT_COMMIT.range_of(ctx, &(repo, commit), &page)?;
            Reply::Checks(at.try_map(|(_, _, id)| check(ctx, load_check(ctx, id)?))?)
        }
        Query::Offered { account, page } => {
            let offered = offers::offered(ctx, account, &page)?;
            Reply::Offered(offered.try_map(|offer| Ok(offer.into()))?)
        }
        Query::Offer { check } => {
            let offer = offers::asked_to_run(ctx, check)?;
            Reply::Offer(offer.map(Open::from))
        }
        Query::Unstarted { repo, change } => {
            Reply::Unstarted(enrolment::unstarted(ctx, &repo, change)?)
        }
        Query::WaitForHead { repo, commit } => {
            Reply::WaitForHead(runs::wait_for_the_heads(ctx, &repo, &commit)?)
        }
        Query::LinkEnds(ask) => Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
            announced::end(ctx, path)
        })?),
        Query::Listeners { amiss, page } => {
            Reply::Listeners(hearing::listeners(ctx, amiss, &page)?)
        }
    })
}

fn runs(
    ctx: &QueryCtx,
    repo: String,
    event: &Event,
    page: &PageRequest,
) -> Result<PageResponse<Open<Run>>, Error> {
    let of = RUNS_OF_EVENT.range_of(ctx, &(repo, abi::encode(event)), page)?;
    of.try_map(|(_, _, id)| Ok(run(load_run(ctx, id)?)))
}

fn latest(
    ctx: &QueryCtx,
    repo: String,
    event: &Event,
    page: &PageRequest,
) -> Result<PageResponse<Open<Run>>, Error> {
    let of = (repo, abi::encode(event));
    let listing = page.listing(ctx, PageRequest::scope_of(&("latest", &of)))?;
    let mut older = RUNS_OF_EVENT.prefix_of(&of).reverse();
    if let Some(after) = listing.after() {
        older.end = Some(after.to_vec());
    }
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    let found = RUNS_OF_EVENT.scan(ctx, older.limit(one_more_says_if_a_page_follows))?;
    let keyed = found
        .into_iter()
        .map(|key| (RUNS_OF_EVENT.key(&key), key.2));
    let ids = listing.reply_descending(keyed);
    ids.try_map(|id| Ok(run(load_run(ctx, id)?)))
}

fn run(row: RunRow) -> Open<Run> {
    Open::from(Run {
        id: row.id,
        repo: row.repo,
        commit: row.commit,
        workflow: row.workflow,
        name: row.name,
        event: row.event,
        by: row.by,
        height: row.height,
        error: row.error,
        target: row.target.map(|target| Target {
            branch: target.branch,
            commit: target.commit,
        }),
        jobs: row.jobs.into_iter().map(|job| job.id).collect(),
    })
}

fn check(ctx: &QueryCtx, row: CheckRow) -> Result<Open<Check>, Error> {
    let run = load_run(ctx, row.run)?;
    let job = run.job(&row.job)?;
    let needs = match row.met.is_empty() {
        false => row.met,
        true => {
            let unmet = job.needs.iter().cloned();
            unmet.map(|job| Need { job, check: None }).collect()
        }
    };
    let runners = job.runners.clone();
    let mut outputs = row.outputs;
    outputs.retain(|output| keeps::is_there(ctx, output));
    Ok(Open::from(Check {
        id: row.id,
        run: row.run,
        repo: run.repo,
        commit: run.commit,
        workflow: run.workflow,
        job: row.job,
        attempt: row.attempt,
        state: row.state,
        runners,
        claimant: row.claimant,
        queued: row.queued,
        started: row.started,
        finished: row.finished,
        summary: row.summary,
        log: row.log,
        at: row.at,
        needs,
        outputs,
    }))
}
