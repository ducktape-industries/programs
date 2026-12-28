//! The asks which login an account of this node is: the provider's own answer names it, and the name
//! goes back on chain sealed to the key the account's owner asked with, or why there is none.
use abi::role::halo::{Event, FollowAsk};
use contract::Op;
use contract::login::{self, Named};
use program::{Ctx, Error};

use crate::{accounts, hosted, taking, usage};

pub(crate) const FOLLOWED: u32 = 7;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::TO_NAME.key(&node.to_vec())],
    }
}

async fn name(ctx: &Ctx, id: &contract::Registered) -> Result<String, String> {
    let held = accounts::named(ctx, id)
        .await
        .map_err(|error| error.message)?;
    let account = held.ok_or_else(|| "this node holds no login of that registration".to_owned())?;
    let source = usage::source_of(&account)
        .map_err(|_| "this account is no login a provider names".to_owned())?;
    let address = login::address(source);
    let now_ms = ctx.env().time;
    let (status, answered) = usage::answered_by(ctx, &account, source, address, now_ms).await?;
    login::named(source, status, &answered)
}

async fn sealed(ctx: &Ctx, id: &contract::Registered, to: [u8; 32]) -> Result<Vec<u8>, String> {
    let name = name(ctx, id).await?;
    let sealed = hosted::sealed(ctx, to.to_vec(), name.into_bytes()).await;
    sealed.map_err(|error| error.message)
}

async fn answered(ctx: &Ctx, node: &[u8], key: (String, String)) -> Result<(), Error> {
    let program = &ctx.env().program;
    if !model::TO_NAME.row_of(ctx, program, &(node.to_vec(), key.clone()))? {
        return Ok(());
    }
    let Some(asked) = model::LOGINS.row_of(ctx, program, &key)? else {
        return Ok(());
    };
    let account = taking::registration(ctx, &key)?;
    let named = sealed(ctx, &account, asked.to)
        .await
        .map_or_else(Named::Unnamed, Named::Sealed);
    let report = Op::ReportLogin {
        account,
        to: asked.to,
        named,
    };
    hosted::land(ctx, &report).await.map(drop)
}

pub(crate) async fn followed(ctx: &Ctx, node: &[u8], event: &Event) -> Result<(), Error> {
    let written = halo_queue::written(event, FOLLOWED).unwrap_or_default();
    let mut asked = Vec::new();
    for (key, stands) in written {
        if stands {
            asked.push(model::TO_NAME.key_of(&key)?.1);
        }
    }
    let ran = program::all(asked.into_iter().map(|key| answered(ctx, node, key))).await;
    crate::first_refusal(ran)
}
