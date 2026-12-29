//! Follow only the outstanding checks on this node. Each check is for one registration at a fixed
//! observation revision and returns once, including failures and unsupported credentials.
use abi::role::halo::FollowAsk;
use contract::{Measurement, Op, Reading};
use model_adapter_trait::{Ask, Told};
use program::{Ctx, Error};

use crate::accounts::{self, Account};
use crate::{answer, hosted, sending};

pub(crate) const FOLLOWED: u32 = 2;

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![model::CHECKS.key(&node.to_vec())],
    }
}

async fn reading_of(ctx: &Ctx, account: &Account) -> Reading {
    match sending::told(ctx, account, Ask::Usage).await {
        Ok(told) => read_as(&account.provider, told),
        Err(why) => Reading::Unread(why),
    }
}

pub(crate) fn read_as(provider: &str, told: Told) -> Reading {
    match told {
        Told::Usage(limits) => Reading::Windows(answer::windows(limits)),
        Told::Failed(failure) => Reading::Unread(sending::why(&failure)),
        Told::Refused(why) => Reading::Unread(why),
        Told::Model(_) | Told::Models(_) | Told::Login(_) => Reading::Unread(format!(
            "what calls {provider} read another answer than this account's usage"
        )),
    }
}

pub(crate) async fn changed(
    ctx: &Ctx,
    writes: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    failure: Option<String>,
) -> Result<(), Error> {
    let rows = writes
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect();
    read(ctx, rows, failure).await
}

pub(crate) async fn read(
    ctx: &Ctx,
    rows: Vec<(Vec<u8>, Vec<u8>)>,
    failure: Option<String>,
) -> Result<(), Error> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut requested = Vec::new();
    for (raw, bytes) in rows {
        let key = model::CHECKS.key_of(&raw)?;
        let check: model::Check = program::decoded(contract::PROGRAM, "Check", &bytes)?;
        let current = model::CHECKS.row_of(ctx, &ctx.env().program, &key)?;
        if current.as_ref() == Some(&check) {
            requested.push(check);
        }
    }
    if requested.is_empty() {
        return Ok(());
    }
    let renewal = accounts::renew(ctx).await;
    let announced = accounts::announced(ctx, &renewal).await;
    let held = match failure {
        Some(why) => Err(why),
        None => accounts::held(ctx).await.map_err(|error| error.message),
    };
    let at = ctx.env().time;
    for batch in requested.chunks(abi::role::halo::MAX_PAGE as usize) {
        let reads = batch.iter().map(|check| async {
            let reading = match &held {
                Err(why) => Reading::Unread(why.clone()),
                Ok(held) => match accounts::credential(ctx, held, &check.account).await {
                    Ok(Some(account)) => reading_of(ctx, &account).await,
                    Ok(None) => Reading::Unread("The node no longer holds this login.".into()),
                    Err(error) => Reading::Unread(error.message),
                },
            };
            let reading = match (reading, &renewal.failed) {
                (Reading::Unread(_), Some(error)) => Reading::Unread(error.message.clone()),
                (reading, _) => reading,
            };
            Measurement {
                account: check.account.clone(),
                since: check.since,
                at,
                reading,
            }
        });
        let measurements = program::all(reads).await;
        hosted::land(ctx, &Op::Measured(measurements)).await?;
    }
    announced
}
