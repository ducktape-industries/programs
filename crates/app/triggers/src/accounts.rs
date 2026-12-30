//! What triggers asks of the network's accounts: whom a trigger can wake, and what one is called. An agent
//! narrowed to some accounts is woken only by whom it hears: this program, that speaks to it, and whoever
//! set the trigger, whose words those are.
use ::program::{AccountNumber, Error, QueryCtx, invalid, not_found};
use identity_role::{AsksAccount as _, Reference, Refusal, Standing, account_of, ask};

fn standings(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<Option<Standing>>, Error> {
    let are = accounts.iter().copied().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?.into_iter();
    let standing = known.map(|known| Some(known?.read()?.standing));
    Ok(standing.collect())
}

/// Whom an account would have to hear to be woken by a trigger that `set_by` set, and does not.
fn unheard(
    ctx: &QueryCtx,
    account: AccountNumber,
    set_by: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    if !ctx.is_an_agent(account)? {
        return Ok(None);
    }
    let its_own = (account != set_by).then_some(set_by);
    let speaks = account_of(ctx, &ctx.env().program)?;
    let speak: Vec<AccountNumber> = speaks.into_iter().chain(its_own).collect();
    let unheard = ctx.ask_role(ask::Refuses {
        pairs: speak.iter().map(|from| (account, *from)).collect(),
        why: Refusal::Unanswered,
    })?;
    let mut speak = speak.into_iter().zip(unheard);
    Ok(speak.find_map(|(from, is_unheard)| is_unheard.then_some(from)))
}

/// Refuses an account that a trigger of `set_by`'s never wakes: one there is not, one revoked, and an
/// agent that answers only others. One suspended may be back by then.
pub(crate) fn may_be_woken(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    set_by: AccountNumber,
) -> Result<(), Error> {
    for (&account, standing) in accounts.iter().zip(standings(ctx, accounts)?) {
        match standing {
            Some(Standing::Active | Standing::Suspended) => {}
            Some(Standing::Revoked) => {
                return Err(invalid(format!(
                    "account {account} is revoked, so nothing wakes it: name in wake whoever does its work now"
                )));
            }
            None => return Err(not_found(format!("there is no account {account}"))),
        }
        let Some(from) = unheard(ctx, account, set_by)? else {
            continue;
        };
        let who = match from == set_by {
            true => "yours, whose words wake it",
            false => "this program's",
        };
        return Err(invalid(format!(
            "agent {account} answers only whom it was narrowed to, and account {from}, {who}, is not among them: whoever manages it lets that in with identity set_account, or name another in wake"
        )));
    }
    Ok(())
}

/// The first of them whom a trigger of `set_by`'s wakes now: one who acts, and hears it.
pub(crate) fn first_woken(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    set_by: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    for (&account, standing) in accounts.iter().zip(standings(ctx, accounts)?) {
        let acts = standing == Some(Standing::Active);
        if acts && unheard(ctx, account, set_by)?.is_none() {
            return Ok(Some(account));
        }
    }
    Ok(None)
}
