//! A registrant's ask on the login lane, answered on its stream: the signer must be the account
//! that added the registration this node holds, the provider's own answer names the login, and the
//! name goes back sealed to the ask's one-time key; anything else is answered with why.
use abi::role::halo::{LaneAsk, StreamId};
use abi::{BLOCK_BYTES, Scheme};
use contract::login::{self, Answer, Drawn, Request};
use program::view_sign::{VIEW_SIGN, statement};
use program::{Ctx, Error, invalid, not_found, unauthorized, wrong_state};

use crate::accounts::{self, Account};
use crate::{hosted, taking, usage};

#[cfg(test)]
mod tests;

type Acting = Option<(u64, identity_contract::Account)>;

fn unsigned() -> Error {
    unauthorized("this ask is not signed by a key that acts as an account")
}

pub(crate) fn signer(
    program: &str,
    node: &[u8],
    request: &Request,
    acting: Acting,
    verify: impl FnOnce(Scheme, Vec<u8>, Vec<u8>) -> Result<bool, Error>,
) -> Result<u64, Error> {
    let (number, held) = acting.ok_or_else(unsigned)?;
    let key = (held.keys().iter())
        .find(|held| held.key == request.key)
        .ok_or_else(unsigned)?;
    let message = login::signed(node, &request.account, &request.to);
    let statement = statement(program, login::PURPOSE, &message);
    match verify(key.scheme, statement, request.signature.clone())? {
        true => Ok(number),
        false => Err(unsigned()),
    }
}

pub(crate) fn registrant(
    asker: u64,
    added_by: Option<u64>,
    account: &contract::Registered,
) -> Result<(), Error> {
    let login = format!("{} {}", account.provider, account.name);
    match added_by {
        Some(owner) if owner == asker => Ok(()),
        Some(_) => Err(unauthorized(format!("account {asker} did not add {login}"))),
        None => Err(not_found(format!(
            "{login} is no registration of this pool"
        ))),
    }
}

fn added_by(ctx: &Ctx, account: &contract::Registered) -> Result<Option<u64>, Error> {
    let key = account.key();
    if taking::registration(ctx, &key)? != *account {
        return Ok(None);
    }
    let kept = model::ACCOUNTS.row_of(ctx, &ctx.env().program, &key)?;
    Ok(kept.map(|kept| kept.owner()))
}

async fn identity(
    ctx: &Ctx,
    query: &identity_contract::Query,
) -> Result<identity_contract::Reply, Error> {
    hosted::asked(ctx, identity_contract::PROGRAM, query).await
}

async fn acting(ctx: &Ctx, key: &[u8]) -> Result<Acting, Error> {
    let of_key = identity_contract::Query::OfKey { key: key.to_vec() };
    let identity_contract::Reply::Number(number) = identity(ctx, &of_key).await? else {
        return Err(wrong_state("identity answered OfKey with another reply"));
    };
    let Some(number) = number else {
        return Ok(None);
    };
    let get = identity_contract::Query::Get { number };
    let identity_contract::Reply::Account(held) = identity(ctx, &get).await? else {
        return Err(wrong_state("identity answered Get with another reply"));
    };
    Ok(held.map(|held| (number, held)))
}

async fn provider_named(ctx: &Ctx, account: &Account) -> Result<String, String> {
    let Ok(source) = usage::source_of(account) else {
        return Err("this account is no login a provider names".to_owned());
    };
    let address = login::address(source);
    let now_ms = ctx.env().time;
    let (status, answered) = usage::answered_by(ctx, account, source, address, now_ms).await?;
    login::named(source, status, &answered)
}

fn fixed<const N: usize>(drawn: Vec<u8>) -> Result<[u8; N], Error> {
    drawn
        .try_into()
        .map_err(|_| wrong_state("the halo's randomness answered another length"))
}

async fn drawn(ctx: &Ctx) -> Result<Drawn, Error> {
    Ok(Drawn {
        key: fixed(hosted::random(ctx, 32).await?)?,
        nonce: fixed(hosted::random(ctx, 24).await?)?,
        ephemeral: fixed(hosted::random(ctx, 32).await?)?,
    })
}

async fn answer_to(ctx: &Ctx, node: &[u8], request: &Request) -> Result<Answer, Error> {
    let acting = acting(ctx, &request.key).await?;
    let verify = |scheme, statement, signature| {
        ctx.verify(scheme, request.key.clone(), VIEW_SIGN, statement, signature)
    };
    let asker = signer(&ctx.env().program, node, request, acting, verify)?;
    let account = &request.account;
    registrant(asker, added_by(ctx, account)?, account)?;
    let Some(held) = accounts::named(ctx, account).await? else {
        return Err(not_found("this node holds no login of that registration"));
    };
    let name = match provider_named(ctx, &held).await {
        Ok(name) => name,
        Err(why) => return Ok(Answer::Unnamed(why)),
    };
    let sealed = login::sealed(&request.to, account, asker, &name, &drawn(ctx).await?);
    sealed.map(Answer::Named).map_err(invalid)
}

async fn read(ctx: &Ctx, stream: StreamId) -> Result<Vec<u8>, Error> {
    let mut whole = Vec::new();
    loop {
        let bytes = hosted::lane(ctx, &LaneAsk::Read { stream }).await?;
        if bytes.is_empty() {
            return Ok(whole);
        }
        whole.extend(bytes);
        if whole.len() > BLOCK_BYTES {
            let past = format!("a login ask past {BLOCK_BYTES} bytes is past a block's");
            return Err(invalid(past));
        }
    }
}

async fn answered(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<Answer, Error> {
    let asked = read(ctx, stream).await?;
    let request = abi::decode::<Request>(&asked)
        .map_err(program::kernel::error_from)
        .map_err(|why| invalid(format!("this is no login ask: {}", why.message)))?;
    hosted::hold(ctx).await?;
    answer_to(ctx, node, &request).await
}

pub(crate) async fn asked(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<(), Error> {
    let answer = match answered(ctx, node, stream).await {
        Ok(answer) => answer,
        Err(why) => Answer::Failed(why.message),
    };
    let bytes = abi::encode(&answer);
    hosted::lane(ctx, &LaneAsk::Write { stream, bytes }).await?;
    hosted::lane(ctx, &LaneAsk::Finish { stream })
        .await
        .map(drop)
}
