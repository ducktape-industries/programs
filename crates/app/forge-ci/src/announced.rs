//! What forge-ci announces at the subscriptions role: how each check goes, from asked to over, at the
//! check's own duck:// path, and what ends a wait there.
use ::program::{Error, ExecCtx, QueryCtx, Reply};
use forge_ci_contract::State;
use store::ends::WaitEnd;
use subscriptions_contract::{Announced, Went};

use crate::state::{CHECKS, CheckRow, RunRow, load_run};

const CHECK: &str = "check";

fn text(run: &RunRow, check: &CheckRow) -> String {
    let id = check.id;
    let (repo, commit) = (&run.repo, &run.commit);
    let (context, word) = (run.context(check), check.state.word());
    let said = format!("check {id}, {context} on {commit} in {repo}: {word}");
    match check.summary.lines().next() {
        Some(why) => format!("{said}, {why}"),
        None => said,
    }
}

fn went(state: State) -> Went {
    match state {
        State::Waiting | State::Queued => Went::Asked,
        State::Running => Went::Started,
        State::Passed | State::Failed => Went::Ended,
        State::Errored => Went::Errored,
        State::Superseded | State::Skipped => Went::Withdrawn,
    }
}

pub(crate) fn moved(ctx: &ExecCtx, run: &RunRow, check: &CheckRow) {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
    let id = check.id.to_string();
    let Some(address) = ducklink::path(&ctx.env().program, &[CHECK, &id]) else {
        return;
    };
    let announced = Announced {
        event: abi::encode(&check.state),
        ..went(check.state).at(address, text(run, check))
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(subscriptions, &announce, Reply::Wanted);
}

pub(crate) fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let [kind, id] = path else {
        return Ok(None);
    };
    let number = id.parse::<u64>().ok();
    let named = number.filter(|number| kind == CHECK && number.to_string() == *id);
    let Some(check) = named.map(|id| CHECKS.get(ctx, &id)).transpose()?.flatten() else {
        return Ok(None);
    };
    if check.state.going() {
        return Ok(Some(WaitEnd::Comes));
    }
    let run = load_run(ctx, check.run)?;
    Ok(Some(WaitEnd::Came {
        text: text(&run, &check),
    }))
}
