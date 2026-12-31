//! What a quickchat is called without its key: its title in the clear, including one given before
//! encryption, or who it is with where it has none.
use ::program::{Error, QueryCtx};
use identity_role::{Known, Reference, ask};

use crate::QuickchatRow;

fn with(agent: Option<Known>) -> Option<String> {
    let agent = agent.map(|agent| agent.called());
    let agent = agent.filter(|name| !name.is_empty());
    agent.map(|name| format!("Quickchat with {name}"))
}

pub(crate) fn all(ctx: &QueryCtx, rows: &[QuickchatRow]) -> Result<Vec<String>, Error> {
    let untitled = rows.iter().filter(|row| row.title.is_none());
    let are: Vec<Reference> = (untitled.map(|row| Reference::Account(row.agent))).collect();
    let agents = match are.is_empty() {
        true => Vec::new(),
        false => ctx.ask_role(ask::Who { are })?,
    };
    let mut agents = agents.into_iter();
    let called = rows.iter().map(|row| match row.title {
        Some(_) => row.shown_title().to_owned(),
        None => {
            let agent = agents.next().flatten().and_then(|known| known.read());
            with(agent).unwrap_or_else(|| row.shown_title().to_owned())
        }
    });
    Ok(called.collect())
}

pub(crate) fn one(ctx: &QueryCtx, row: &QuickchatRow) -> Result<String, Error> {
    let called = all(ctx, std::slice::from_ref(row))?.pop();
    Ok(called.unwrap_or_else(|| row.shown_title().to_owned()))
}
