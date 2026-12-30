//! What devices said their person saw, kept until the sender took it in, and the waits of the alerts
//! the sender keeps back, which end by the network's clock.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Cause, Error, ExecCtx, Reply as Answered, unauthorized, wrong_state};
use push_contract::{SeenAt, WAIT_MS, Waiting};
use store::Map;

use crate::devices::{next_order, seen_to, signing};
use crate::send::sending;
use crate::{Key, Op};

pub(crate) const SEEN: Map<(AccountNumber, u64), Said> = Map::new("seen/");
pub(crate) const WAITED: Map<AccountNumber, u64> = Map::new("waited/");

/// What one device said its person saw, as it sealed it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Said {
    pub(crate) key: Vec<u8>,
    pub(crate) sealed: Vec<u8>,
}

pub(crate) fn seen(ctx: &ExecCtx, sender: Key, sealed: Vec<u8>) -> Result<(), Error> {
    let (account, key) = signing(ctx)?;
    let Some(reads) = seen_to(ctx, account, &key)? else {
        return Ok(());
    };
    if reads != sender {
        return Err(wrong_state(
            "another computer sends for this network now: seal to the key SeenTo answers",
        ));
    }
    let order = next_order(ctx)?;
    SEEN.put(ctx, &(account, order), &Said { key, sealed });
    Ok(())
}

pub(crate) fn taken_in(ctx: &ExecCtx, seen: &[SeenAt]) -> Result<(), Error> {
    sending(ctx)?;
    for at in seen {
        SEEN.remove(ctx, &(at.account, at.order));
    }
    Ok(())
}

pub(crate) fn wait(ctx: &ExecCtx, waits: Vec<Waiting>) -> Result<(), Error> {
    sending(ctx)?;
    let env = ctx.env();
    let booking = scheduler_role::Op::Book {
        when: scheduler_role::When::Time(env.time.saturating_add(WAIT_MS)),
        target: env.program.clone(),
        payload: abi::encode(&Op::Waited { waits }),
        told: None,
    };
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    ctx.emit(scheduler, &booking, Answered::None);
    Ok(())
}

pub(crate) fn waited(ctx: &ExecCtx, waits: &[Waiting]) -> Result<(), Error> {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let sent_by_this_program = env.sending_program().ok().as_ref() == Some(&env.program);
    let by_its_own_scheduled_run = scheduled && sent_by_this_program;
    if !by_its_own_scheduled_run {
        return Err(unauthorized(
            "a wait ends in this program's own scheduled run alone",
        ));
    }
    for wait in waits {
        WAITED.put(ctx, &wait.account, &wait.through);
    }
    Ok(())
}
