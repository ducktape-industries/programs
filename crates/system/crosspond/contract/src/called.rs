//! What an account of a linked network is called here: its name after its network's, so two of one
//! name are told apart.
use program::{Error, QueryCtx, unexpected_reply};

use crate::{LinkId, Query, Reply};

pub fn called(ctx: &QueryCtx, link: LinkId, name: &str) -> Result<String, Error> {
    let network = match ctx.env().role(abi::role::CROSSPOND) {
        Ok(crosspond) => match ctx.query::<Query, Reply>(crosspond, &Query::Link { link })? {
            Reply::Link(row) => row.map(|row| row.name),
            other => return Err(unexpected_reply(crosspond, "Link", &other)),
        },
        Err(_) => None,
    };
    Ok(match network {
        Some(network) => format!("{network}/{name}"),
        None => format!("link {link}/{name}"),
    })
}
