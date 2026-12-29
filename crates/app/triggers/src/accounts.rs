//! What triggers asks of the network's accounts: whom a trigger can wake, and what one is called. An agent
//! narrowed to some accounts is woken only by whom it hears: this program, that speaks to it, and whoever
//! set the trigger, whose words those are.
use ::program::{AccountNumber, Error, QueryCtx, invalid, not_found, unexpected_reply};
use identity_contract::{AsksAccount as _, Query, Reply, Standing};

const IDENTITY: &str = identity_contract::PROGRAM;

fn standings(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<Option<Standing>>, Error> {
    let asked = Query::Standings {
        accounts: accounts.to_vec(),
    };
    match ctx.query(IDENTITY, &asked)? {
        Reply::Standings(standings) => Ok(standings),
        other => Err(unexpected_reply(IDENTITY, "Standings", &other)),
    }
}

fn own_account(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query(IDENTITY, &asked)? {
        Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(IDENTITY, "Number", &other)),
    }
}

fn hears(ctx: &QueryCtx, account: AccountNumber, from: AccountNumber) -> Result<bool, Error> {
    match ctx.query(IDENTITY, &Query::Hears { account, from })? {
        Reply::Hears(hears) => Ok(hears),
        other => Err(unexpected_reply(IDENTITY, "Hears", &other)),
    }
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
    for from in own_account(ctx)?.into_iter().chain(its_own) {
        if !hears(ctx, account, from)? {
            return Ok(Some(from));
        }
    }
    Ok(None)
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
            "agent {account} answers only whom it was narrowed to, and account {from}, {who}, is not among them: whoever manages it lets that in with identity narrow_to, or name another in wake"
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

pub(crate) fn called(ctx: &QueryCtx, account: AccountNumber) -> Result<String, Error> {
    let face = identity_contract::face_of(ctx, account)?;
    Ok(face.map_or_else(|| format!("account {account}"), |face| face.called()))
}
