//! The rows harness keyed by a place under a spelling of its program place_names no longer gives
//! (chat's kept name, before chat was named by its contract's id): RespellPlaceKeys moves a bounded
//! page a block to the key harness reads now, each table's owner moving its own, until none is left.
use ::program::{Ctx, Error, ExecCtx, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::Schedule as _;
use store::{Item, PageRequest};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Respelling {
    LastAnswered(Option<Vec<u8>>),
    Answers(Option<Vec<u8>>),
    Records(Option<Vec<u8>>),
    Done,
}

pub(crate) const RESPELLING: Item<Respelling> = Item::new("respelling");

pub(crate) async fn respell(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if respell_page(ctx, limit)? {
        let env = ctx.env();
        let again = crate::Op::RespellPlaceKeys { limit };
        ctx.schedule(env.height + 1, &env.program, &again).await?;
    }
    Ok(())
}

pub(crate) fn respell_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "respelling the place keys needs a nonzero page limit",
        ));
    }
    let page = |after| PageRequest {
        after,
        limit: Some(limit),
    };
    let at = RESPELLING
        .get(ctx)?
        .unwrap_or(Respelling::LastAnswered(None));
    let next = match at {
        Respelling::LastAnswered(after) => match crate::posted::respell(ctx, &page(after))? {
            Some(next) => Respelling::LastAnswered(Some(next)),
            None => Respelling::Answers(None),
        },
        Respelling::Answers(after) => match crate::answering::respell(ctx, &page(after))? {
            Some(next) => Respelling::Answers(Some(next)),
            None => Respelling::Records(None),
        },
        Respelling::Records(after) => match crate::owed::respell(ctx, &page(after))? {
            Some(next) => Respelling::Records(Some(next)),
            None => Respelling::Done,
        },
        Respelling::Done => return Ok(false),
    };
    let more = next != Respelling::Done;
    RESPELLING.put(ctx, &next);
    Ok(more)
}

#[cfg(test)]
mod tests;
