//! Which program may adapt something for the program that asks. By default it is the one of the asker's
//! own publisher, `<publisher>/<family><word>`, where whoever holds the asker's name holds its name too.
//! Any other only runs the code an owner of the network read, so that an update of it waits for them
//! again. What a word means, and what an owner chose, the asker keeps.
use abi::role::halo::MAX_PAGE;
use program::{BlobId, Error, QueryCtx, not_found, unexpected_reply, wrong_state};
use programs_contract::{Query, Reply, holder_of};
use store::PageRequest;

/// How a program stands as an adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// It may adapt, as this code.
    On(BlobId),
    /// It runs this code, for which nobody's word stands.
    Unread(BlobId),
    /// It doesn't run on this network.
    Gone,
}

fn programs(ctx: &QueryCtx, asked: &Query) -> Result<Reply, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    ctx.query(programs, asked)
}

fn code_of(ctx: &QueryCtx, program: &str) -> Result<Option<BlobId>, Error> {
    match programs(ctx, &Query::Program(program.to_owned()))? {
        Reply::Program { entry, .. } => Ok(entry.map(|entry| entry.code)),
        other => Err(unexpected_reply("programs", "Program", &other)),
    }
}

fn is_of_the_askers_own(ctx: &QueryCtx, family: &str, program: &str) -> Result<bool, Error> {
    Ok(program.starts_with(&own(ctx, family, "")) && held_as_the_asker_is(ctx, program)?)
}

fn held_as_the_asker_is(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let holder = holder_of(ctx, &ctx.env().program)?;
    Ok(holder.is_some() && holder == holder_of(ctx, program)?)
}

/// The name of the asker's own publisher's adapter for a word.
pub fn own(ctx: &QueryCtx, family: &str, word: &str) -> String {
    match ctx.env().program.rsplit_once('/') {
        Some((publisher, _)) => format!("{publisher}/{family}{word}"),
        None => format!("{family}{word}"),
    }
}

/// The words the adapters of the asker's own publisher that run now are named for.
pub fn own_words(ctx: &QueryCtx, family: &str) -> Result<Vec<String>, Error> {
    let own = own(ctx, family, "");
    let mut words = Vec::new();
    let mut page = PageRequest::first(u64::from(MAX_PAGE));
    loop {
        let rows = match programs(ctx, &Query::Programs { page: page.clone() })? {
            Reply::Running(rows) => rows,
            other => return Err(unexpected_reply("programs", "Programs", &other)),
        };
        let named = rows.items.iter().map(|running| running.program.as_str());
        words.extend(named.filter_map(|program| Some(program.strip_prefix(&own)?.to_owned())));
        match rows.next {
            Some(next) => page.after = Some(next),
            None => return Ok(words),
        }
    }
}

/// `read` is the code of it an owner turned on, if one did.
pub fn stands(
    ctx: &QueryCtx,
    family: &str,
    program: &str,
    read: Option<&BlobId>,
) -> Result<Stands, Error> {
    let Some(runs) = code_of(ctx, program)? else {
        return Ok(Stands::Gone);
    };
    let is_on = read == Some(&runs) || is_of_the_askers_own(ctx, family, program)?;
    Ok(match is_on {
        true => Stands::On(runs),
        false => Stands::Unread(runs),
    })
}

/// Refuses to turn on any code but the one a program runs now.
pub fn runs_as_read(ctx: &QueryCtx, program: &str, read: &BlobId) -> Result<(), Error> {
    match code_of(ctx, program)? {
        Some(runs) if runs == *read => Ok(()),
        Some(runs) => Err(wrong_state(format!(
            "{program} runs {} now, not the code you name: read that one first",
            abi::hex(runs.digest())
        ))),
        None => Err(not_found(format!(
            "no program {program} runs on this network"
        ))),
    }
}
