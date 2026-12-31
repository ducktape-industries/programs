//! Whether a report is this network's to mend: its app, and the program whose screen stopped, were built from
//! commits of the repositories named in this program's params. forge is asked anew for each report. A code's
//! id would not do: one commit is packed anew for a release, a founding and a deploy, each time to another.
use ::program::{Error, ExecCtx, QueryCtx, decoded, invalid, unauthorized, unexpected_reply};
use abi::open::Open;
use forge_trait::Lineage;
use programs_role::{Query as Programs, Reply as Roster};

use crate::{PROGRAM, Params, Ran, Takes};

pub(crate) fn params(bytes: &[u8]) -> Result<Params, Error> {
    let params: Params = decoded(PROGRAM, "Params", bytes)?;
    match params.repos.is_empty() {
        true => Err(invalid(
            "params name at least one repository the app is built from",
        )),
        false => Ok(params),
    }
}

fn repos(ctx: &QueryCtx) -> Result<Vec<String>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = Programs::Program(ctx.env().program.clone());
    match ctx.query::<Programs, Roster>(programs.clone(), &asked)? {
        Roster::Program {
            entry: Some(entry), ..
        } => Ok(params(&entry.params)?.repos),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

/// The computer whose door sent this op.
pub(crate) fn door(ctx: &ExecCtx) -> Result<Vec<u8>, Error> {
    let node = ctx.env().signer()?;
    match halo_queue::placed_on(ctx, &node)? {
        Some(_) => Ok(node),
        None => Err(unauthorized(
            "only a computer that places this program says what came: send a report to its door over HTTP",
        )),
    }
}

fn is_held(ctx: &QueryCtx, repos: &[String], commit: &str) -> Result<bool, Error> {
    let commit = || commit.to_owned();
    let lineage = forge_trait::lineage(ctx, repos.to_vec(), commit(), commit())?;
    Ok(lineage == Lineage::Descends)
}

fn runs_here(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let named = programs_role::named_under(ctx, program, None)?;
    Ok(named.program.is_some() || named.view.is_some())
}

fn why_not(ctx: &QueryCtx, app: &str, ran: Option<&Ran>) -> Result<Option<&'static str>, Error> {
    let repos = repos(ctx)?;
    if !is_held(ctx, &repos, app)? {
        return Ok(Some(
            "the app was built from a commit no repository of it here holds",
        ));
    }
    let Some(ran) = ran else {
        return Ok(None);
    };
    if !runs_here(ctx, &ran.program)? {
        return Ok(Some("no program of that name runs here"));
    }
    let is_ours = is_held(ctx, &repos, &ran.commit)?;
    Ok((!is_ours).then_some("the program was built from a commit no repository of it here holds"))
}

pub(crate) fn takes(
    ctx: &QueryCtx,
    app: &str,
    program: Option<&Open<Ran>>,
) -> Result<Takes, Error> {
    let read = |ran: &Open<Ran>| {
        ran.read()
            .ok_or_else(|| invalid("program says no program, commit and code"))
    };
    let ran = program.map(read).transpose()?;
    let why = why_not(ctx, app, ran.as_ref())?;
    Ok(why.map_or(Takes::Ours, |why| Takes::NotOurs { why: why.into() }))
}
