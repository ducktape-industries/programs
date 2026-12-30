//! Which program may adapt something for the program that asks. By default it is the one of the asker's
//! own publisher, `<publisher>/<family><word>`, where whoever holds the asker's name holds its name too.
//! Any other only runs the code an owner of the network read, so that an update of it waits for them
//! again. What a word means, and what an owner chose, the asker keeps.
use program::{BlobId, Error, QueryCtx, not_found, wrong_state};
use programs_role::{UnderName, ask, named, named_under};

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

fn code_of(name: &UnderName) -> Option<BlobId> {
    name.program.as_ref().map(|entry| entry.code)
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
    let (_, programs, _) = ctx.ask_role(ask::Roster)?;
    let words = programs
        .iter()
        .map(|entry| entry.program.strip_prefix(&own));
    Ok(words.flatten().map(str::to_owned).collect())
}

/// `read` is the code of it an owner turned on, if one did.
pub fn stands(
    ctx: &QueryCtx,
    family: &str,
    program: &str,
    read: Option<&BlobId>,
) -> Result<Stands, Error> {
    let asker = ctx.env().program.clone();
    let both = named(ctx, vec![asker, program.to_owned()], None)?;
    let [asker, adapter] = both.as_slice() else {
        return Ok(Stands::Gone);
    };
    let Some(runs) = code_of(adapter) else {
        return Ok(Stands::Gone);
    };
    let is_held_alike = asker.holder.is_some() && asker.holder == adapter.holder;
    let is_the_askers_own = is_held_alike && program.starts_with(&own(ctx, family, ""));
    Ok(match is_the_askers_own || read == Some(&runs) {
        true => Stands::On(runs),
        false => Stands::Unread(runs),
    })
}

/// Refuses to turn on any code but the one a program runs now.
pub fn runs_as_read(ctx: &QueryCtx, program: &str, read: &BlobId) -> Result<(), Error> {
    match code_of(&named_under(ctx, program, None)?) {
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
