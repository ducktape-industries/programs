//! The key of a quickchat of a person and an agent, which the program in the role `encryption` has that
//! person's own devices make. The person alone opens it: the agent is named for no key, and hears what is
//! said there from an app of the person's.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use encryption_role::ROLE;
use encryption_role::chain::{self, Encryption};
use identity_role::Nature;
use resource_trait::Resource;

use crate::QuickchatRow;
use crate::discussed::resource;
use crate::program::Quickchat;

impl Encryption for Quickchat {}

fn itself(ctx: &QueryCtx, row: &QuickchatRow) -> Resource {
    resource(ctx.env().program.as_str(), row.id)
}

/// Whether what is said here can be encrypted at all: some program of the network has keys made.
pub(crate) fn makes_keys(ctx: &QueryCtx) -> bool {
    ctx.env().roles.get(ROLE).is_some()
}

pub(crate) fn keyed(ctx: &ExecCtx, row: &QuickchatRow) -> Result<(), Error> {
    if !makes_keys(ctx) {
        return Ok(());
    }
    match crate::rules::nature(ctx, row.opener)? {
        Some(Nature::Person) => {
            chain::bring_over(&Quickchat, ctx, &itself(ctx, row), vec![row.opener])
        }
        _ => Ok(()),
    }
}

/// Whether something was said there encrypted, as whoever keeps the conversations says.
pub(crate) fn is_encrypted(ctx: &QueryCtx, row: &QuickchatRow) -> Result<bool, Error> {
    use sealed_answers_trait::{Op, Query, Reply};
    if crate::state::NAMES.get(ctx, &row.id)?.is_some() {
        return Ok(true);
    }
    let Some(program) = messaging_trait::seated(ctx) else {
        return Ok(false);
    };
    let query = Query::AgentWords {
        resource: itself(ctx, row),
        after: u64::MAX,
        limit: 1,
        reader: Some(row.agent),
    };
    let answer = ::program::within::asked_of::<Op>(ctx, program, &query)?;
    Ok(matches!(answer, Some(Reply::AgentWords(Some(_)))))
}

/// Whether `words` are encrypted under its newest key, by a name the person's devices open them by.
pub(crate) fn may_stand(
    ctx: &QueryCtx,
    row: &QuickchatRow,
    sender: u64,
    words: &str,
) -> Result<(), Error> {
    if !sealed_words::is_sealed(words) {
        return Err(invalid(
            "a name kept here is parts of encrypted text and nothing beside them",
        ));
    }
    sealed_words::landing::check(ctx, &itself(ctx, row), &sender.to_string(), words)
}
