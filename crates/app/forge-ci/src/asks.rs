//! Who asked for checks: one ask for each call that starts some, over once each event it brought was
//! acted on and every run that answers it has ended or waits for a runner that is not there, which is
//! said to whoever made the call.
use ::program::{Error, ExecCtx, QueryCtx};
use awaits_contract::{Ending, Ends as _, WorkEnd, WorkWent};
use forge_ci_contract::{Event, State};

use crate::checks::newest_attempts;
use crate::runs::{Started, branch, short};
use crate::state::{
    ASKS, ASKS_OF_RUN, AskRow, CHECKS_UNTAKEN, CheckRow, LAST_ASK, RUNS_OF_ASK, RunRow, load_run,
    next, of_run,
};
use crate::workflow::WORKFLOWS;
use crate::{forge, red};

const SAID_OF: [State; 5] = [
    State::Passed,
    State::Failed,
    State::Errored,
    State::Skipped,
    State::Superseded,
];

/// What the checks of an ask are of, in words and as an address.
struct Subject {
    words: String,
    link: Option<String>,
}

fn subject(ctx: &QueryCtx, repo: &str, commit: &str, event: &Event) -> Result<Subject, Error> {
    let at = short(commit);
    let words = match event {
        Event::Opened { n } | Event::Updated { n } | Event::Merge { n } => {
            return Ok(Subject {
                words: format!("{repo} change {n}"),
                link: forge::link(ctx, &forge_contract::change_path(repo, *n))?,
            });
        }
        Event::Push { reference } => format!("{repo} {} at {at}", branch(reference)),
        Event::Dispatch { event_type } => format!("{repo} at {at} for dispatch {event_type}"),
        Event::Trigger => format!("{repo} at {at}"),
        Event::Announced { address } => {
            format!("{repo} at {at} for what was announced at {address}")
        }
    };
    let link = forge::link(ctx, &forge_contract::commit_path(repo, commit))?;
    Ok(Subject { words, link })
}

fn of_a_change(started: &&Started) -> bool {
    matches!(
        started.event,
        Event::Opened { .. } | Event::Updated { .. } | Event::Merge { .. }
    )
}

fn subject_of(ctx: &QueryCtx, starting: &[Started]) -> Result<Subject, Error> {
    let changes: Vec<&Started> = starting.iter().filter(of_a_change).collect();
    let told: Vec<&Started> = match changes.is_empty() {
        true => starting.iter().collect(),
        false => changes,
    };
    let mut words = Vec::new();
    let mut link = None;
    for started in told {
        let of = subject(ctx, &started.repo, &started.commit, &started.event)?;
        words.push(of.words);
        link = link.or(of.link);
    }
    Ok(Subject {
        words: words.join(" and "),
        link,
    })
}

pub(crate) fn begin(ctx: &ExecCtx, starting: &[Started]) -> Result<u64, Error> {
    let of = subject_of(ctx, starting)?;
    open(ctx, of, starting.len() as u64)
}

pub(crate) fn begin_with(
    ctx: &ExecCtx,
    repo: &str,
    commit: &str,
    event: &Event,
    runs: &[u64],
) -> Result<(), Error> {
    let of = subject(ctx, repo, commit, event)?;
    let ask = open(ctx, of, 0)?;
    join(ctx, ask, runs);
    settle(ctx, ask)
}

fn open(ctx: &ExecCtx, of: Subject, to_act_on: u64) -> Result<u64, Error> {
    let ask = next(ctx, &LAST_ASK)?;
    ctx.ending(Ending::later(&ask, of.link.clone()))?;
    let row = AskRow {
        of: of.words,
        link: of.link,
        to_act_on,
    };
    ASKS.put(ctx, &ask, &row);
    Ok(ask)
}

fn join(ctx: &ExecCtx, ask: u64, runs: &[u64]) {
    for run in runs {
        RUNS_OF_ASK.insert(ctx, &(ask, *run));
        ASKS_OF_RUN.insert(ctx, &(*run, ask));
    }
}

pub(crate) fn acted(ctx: &ExecCtx, ask: u64, runs: &[u64]) -> Result<(), Error> {
    let Some(mut row) = ASKS.get(ctx, &ask)? else {
        return Ok(());
    };
    row.to_act_on = row.to_act_on.saturating_sub(1);
    ASKS.put(ctx, &ask, &row);
    join(ctx, ask, runs);
    settle(ctx, ask)
}

pub(crate) fn run_moved(ctx: &ExecCtx, run: u64) -> Result<(), Error> {
    for (_, ask) in ASKS_OF_RUN.scan(ctx, ASKS_OF_RUN.prefix_of(&run))? {
        settle(ctx, ask)?;
    }
    Ok(())
}

fn settle(ctx: &ExecCtx, ask: u64) -> Result<(), Error> {
    let Some(row) = ASKS.get(ctx, &ask)?.filter(|row| row.to_act_on == 0) else {
        return Ok(());
    };
    let mut runs = Vec::new();
    for (_, id) in RUNS_OF_ASK.scan(ctx, RUNS_OF_ASK.prefix_of(&ask))? {
        let checks = of_run(ctx, id)?;
        if !comes_to_rest(ctx, &checks) {
            return Ok(());
        }
        runs.push((load_run(ctx, id)?, checks));
    }
    for (run, _) in &runs {
        RUNS_OF_ASK.remove(ctx, &(ask, run.id));
        ASKS_OF_RUN.remove(ctx, &(run.id, ask));
    }
    ASKS.remove(ctx, &ask);
    ctx.end(&ask, outcome(ctx, row, &runs))
}

fn comes_to_rest(ctx: &QueryCtx, checks: &[CheckRow]) -> bool {
    let is_untaken = |check: &&CheckRow| CHECKS_UNTAKEN.has(ctx, &check.id);
    let one_is_untaken = checks.iter().any(|check| is_untaken(&check));
    let mut going = checks.iter().filter(|check| check.state.going());
    going.all(|check| is_untaken(&check) || (one_is_untaken && check.state == State::Waiting))
}

/// How one check ended, or a workflow file that could start none.
struct Ended<'a> {
    context: String,
    state: State,
    log: Option<&'a str>,
}

fn ended<'a>((run, checks): &'a (RunRow, Vec<CheckRow>)) -> impl Iterator<Item = Ended<'a>> {
    let unstarted = run.error.as_deref().map(|why| Ended {
        context: format!("{}: {}", run.workflow, why.lines().next().unwrap_or(why)),
        state: State::Errored,
        log: None,
    });
    let checks = newest_attempts(checks).map(|check| Ended {
        context: run.context(check),
        state: check.state,
        log: check.log.as_deref(),
    });
    unstarted.into_iter().chain(checks)
}

fn is_red(state: State) -> bool {
    matches!(state, State::Failed | State::Errored)
}

fn outcome(ctx: &QueryCtx, ask: AskRow, runs: &[(RunRow, Vec<CheckRow>)]) -> WorkEnd {
    if let Some(waits) = waiting_for_a_runner(&ask.of, runs) {
        return WorkEnd {
            went: WorkWent::Failed,
            said: waits,
            link: ask.link,
            data: None,
        };
    }
    let ended: Vec<Ended> = runs.iter().flat_map(ended).collect();
    let red = ended.iter().find(|check| is_red(check.state));
    let gave_way = ended.iter().any(|check| check.state == State::Superseded);
    let went = match (red.is_some(), gave_way) {
        (true, _) => WorkWent::Failed,
        (false, true) => WorkWent::Withdrawn,
        (false, false) => WorkWent::Done,
    };
    let log = red.and_then(|check| red::log_link(ctx, check.log?));
    WorkEnd {
        went,
        said: said(&ask.of, &ended),
        link: log.or(ask.link),
        data: None,
    }
}

fn waiting_for_a_runner(of: &str, runs: &[(RunRow, Vec<CheckRow>)]) -> Option<String> {
    let checks = || runs.iter().flat_map(|(_, checks)| newest_attempts(checks));
    let going = checks().filter(|check| check.state.going()).count();
    let untaken = checks().find(|check| check.state == State::Queued)?;
    let so_many = checks().count();
    Some(format!(
        "{going} of {so_many} checks on {of} wait and have not run: {}. They stay queued and run by themselves once that changes, which is not said here again: Checks lists how they end",
        untaken.summary
    ))
}

fn said(of: &str, ended: &[Ended]) -> String {
    let checks = match ended.len() {
        0 => {
            return format!(
                "no checks run on {of}: no .toml file in {WORKFLOWS} there starts on it"
            );
        }
        1 => "1 check".to_owned(),
        several => format!("{several} checks"),
    };
    let each = SAID_OF.iter().filter_map(|state| so_many(ended, *state));
    let each: Vec<String> = each.collect();
    format!("{checks} on {of} ended: {}", each.join(", "))
}

fn so_many(ended: &[Ended], state: State) -> Option<String> {
    let those = ended.iter().filter(|check| check.state == state);
    let named: Vec<&str> = those.map(|check| check.context.as_str()).collect();
    let count = format!("{} {}", named.len(), state.word());
    match (named.is_empty(), is_red(state)) {
        (true, _) => None,
        (false, true) => Some(format!("{count} ({})", named.join(", "))),
        (false, false) => Some(count),
    }
}
