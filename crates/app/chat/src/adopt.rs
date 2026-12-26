//! One-time: `AdoptOwners` links each channel chat keeps with no owner record, or on its owner's
//! built-in Open, to the policy matching what the access program enforces for it now, one page a
//! block until the last. Goes once every network that had such rows has run it.
use ::program::{Error, ExecCtx, Reply, invalid};
use identity_contract::by_itself;
use ownership_contract::{Adopted, adopt, owner_of, rule_of, writers_of};
use scheduler_contract::again_next_block;

use crate::gate::resource;
use crate::state::CHANNELS;
use crate::{Op, PROGRAM};

const CHANNEL: &str = "chat.channel";

pub(crate) fn adopt_owners(
    ctx: &ExecCtx,
    kind: &str,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if kind != CHANNEL {
        return Err(invalid(format!("chat keeps no owned kind {kind}")));
    }
    let at = after.as_deref();
    if !by_itself(ctx)? {
        let next = CHANNELS.batch(ctx, at, limit)?.next;
        ctx.set_return_data(abi::encode(&next));
        let again = Op::AdoptOwners {
            kind: kind.to_owned(),
            after,
            limit,
        };
        ctx.emit(PROGRAM, &again, Reply::None);
        return Ok(());
    }
    let today = |key: &str| writers_of(ctx, PROGRAM, key, |at| resource(ctx, at));
    let mut items = Vec::new();
    let page = CHANNELS.batch(ctx, at, limit)?;
    for (id, row) in page.rows {
        let owner = owner_of(&row.owner, PROGRAM);
        let rule = rule_of(&owner, &today(&id)?);
        items.push(Adopted {
            key: crate::owned_key(&id),
            owner,
            kind: Some(kind.to_owned()),
            rule,
        });
    }
    adopt(ctx, items)?;
    let Some(after) = page.next else {
        return Ok(());
    };
    let again = Op::AdoptOwners {
        kind: kind.to_owned(),
        after: Some(after),
        limit,
    };
    again_next_block(ctx, &again)
}
