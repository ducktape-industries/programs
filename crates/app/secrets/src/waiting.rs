//! Which owners hear how an account they let read a secret stands to it: as the account sets a
//! sealing key, that it waits for a copy; as identity says a key left it, that the value should be
//! changed. What each is told is read off the rows, a page of the account's secrets a block.
use ::program::{AccountNumber, Cause, Error, ExecCtx, Reply, unauthorized};
use identity_contract::{OPENERS_LEFT_KIND, OpenersLeft};
use subscriptions_contract::{Announcement, Op as Subscriptions, seated};

use crate::copies::row;
use crate::following::PAGE;
use crate::noticed::{self, Why};
use crate::readers::reads_of;
use crate::state::{Name, VALUES};
use crate::{Op, PageRequest, keys, standing, vault};

/// The tag of `Op::Announced`, which the subscriptions role puts before each activity it hands over.
pub fn announced_as() -> Vec<u8> {
    vec![30]
}

/// Has the subscriptions role hand over what identity announces.
pub(crate) fn hear_identity(ctx: &ExecCtx) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let heard = seated(ctx.env()).zip(ducklink::path(&identity, &[]));
    if let Some((subscriptions, address)) = heard {
        let deliver = announced_as();
        let subscribe = Subscriptions::SubscribeToPublic { address, deliver };
        ctx.emit(subscriptions, &subscribe, Reply::None);
    }
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let from_the_role = match seated(ctx.env()) {
        Some(subscriptions) => ctx.sent_by_program(&subscriptions)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands secrets an activity",
        ));
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let is_identitys = match activity.program() {
        Some(program) => ctx.same_program(&program, &identity)?,
        None => false,
    };
    let says_a_key_left = is_identitys & (activity.kind == OPENERS_LEFT_KIND);
    if !says_a_key_left {
        return Ok(());
    }
    let left: OpenersLeft = abi::decode(&activity.event)
        .map_err(|_| ::program::invalid("an openers-left activity carries OpenersLeft"))?;
    let kept_as = keys::kept_as(ctx)?;
    let could_open_ours = left.programs.iter().any(|(program, _)| *program == kept_as);
    match could_open_ours {
        true => tell_soon(ctx, left.account),
        false => Ok(()),
    }
}

/// Has the owners of what an account reads told from the next block on.
pub(crate) fn tell_soon(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    let from_the_first = Op::TellOwners {
        account,
        after: None,
    };
    scheduler_contract::again_next_block(ctx, &from_the_first)
}

/// Tells a page of owners. Only a run the scheduler makes books the next, so whoever else sends it
/// has one page told.
pub(crate) fn tell_owners(
    ctx: &ExecCtx,
    account: AccountNumber,
    after: Option<Vec<u8>>,
) -> Result<(), Error> {
    let left = tell_page(ctx, account, after)?;
    let is_booked = matches!(ctx.env().cause, Cause::Scheduled { .. });
    match left.filter(|_| is_booked) {
        Some(after) => {
            let after = Some(after);
            scheduler_contract::again_next_block(ctx, &Op::TellOwners { account, after })
        }
        None => Ok(()),
    }
}

fn tell_page(
    ctx: &ExecCtx,
    account: AccountNumber,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let read = reads_of(ctx, account, &page)?;
    let live = keys::of_accounts(ctx, &[account])?.remove(&account);
    let live = live.map(|row| row.key.account_key);
    for name in read.items {
        tell(ctx, &name, account, live)?;
    }
    Ok(read.next)
}

fn tell(
    ctx: &ExecCtx,
    name: &Name,
    account: AccountNumber,
    live: Option<[u8; 32]>,
) -> Result<(), Error> {
    let Some(value) = VALUES.get(ctx, name)? else {
        return Ok(());
    };
    let row = row(ctx, name, account, value.number)?;
    let sealed_under = (row.as_ref()).and_then(|row| Some(row.sealed.as_ref()?.account_key));
    let lacks_one_it_opens = live.is_some() & (sealed_under != live);
    if lacks_one_it_opens {
        standing::owes_now(ctx, name.0);
    }
    let a_vault_brings_it = vault::value_left(ctx, name)?.is_some();
    let has_none = lacks_one_it_opens & sealed_under.is_none();
    let waits = has_none & !a_vault_brings_it & (account != name.0);
    if waits {
        noticed::waits(ctx, name, account)?;
    }
    let sealed: Vec<_> = row.map(|row| (account, row.since)).into_iter().collect();
    match standing::keys_left(ctx, &sealed)?.is_empty() {
        true => Ok(()),
        false => noticed::to_change(ctx, name, Why::KeyLeft(account)),
    }
}
