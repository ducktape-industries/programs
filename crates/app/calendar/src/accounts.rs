//! What calendar asks of the network's accounts: who may be in an event as a person and who as an agent. An
//! agent narrowed to some accounts does only what those ask of it: this program, that speaks to it, and
//! whoever wrote what it does or moves it.
use ::program::{AccountNumber, Error, QueryCtx, invalid, unauthorized};
use identity_role::{AsksAccount as _, CallsAccount as _, Reference, Refusal, Standing};
use identity_role::{account_of, ask};

fn standing(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Standing>, Error> {
    let are = vec![Reference::Account(account)];
    let known = ctx.ask_role(ask::Who { are })?.into_iter().next();
    let known = known.flatten().and_then(|known| known.read());
    Ok(known.map(|known| known.standing))
}

/// Refuses whoever is no person to be asked in. One suspended may be back by then.
pub(crate) fn is_a_person(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    match standing(ctx, account)? {
        Some(Standing::Active | Standing::Suspended) => {}
        Some(Standing::Revoked) => {
            return Err(invalid(format!(
                "{} is no account of anybody's any more",
                ctx.called(account)?
            )));
        }
        None => return Err(invalid(format!("there is no account {account}"))),
    }
    match ctx.is_an_agent(account)? {
        true => Err(invalid(format!(
            "{} is an agent: say in work (create) or with set_work what it does there",
            ctx.called(account)?
        ))),
        false => Ok(()),
    }
}

/// Whom of these an agent does not answer.
fn unheard(
    ctx: &QueryCtx,
    agent: AccountNumber,
    from: Vec<AccountNumber>,
) -> Result<Option<AccountNumber>, Error> {
    let from: Vec<AccountNumber> = from.into_iter().filter(|from| *from != agent).collect();
    let pairs = from.iter().map(|from| (agent, *from)).collect();
    let unheard = ctx.ask_role(ask::Refuses {
        pairs,
        why: Refusal::Unanswered,
    })?;
    let mut said = from.into_iter().zip(unheard);
    Ok(said.find_map(|(from, is_unheard)| is_unheard.then_some(from)))
}

/// Why an agent wouldn't do what `by` wants of it here, in words for whoever has to see to that.
pub(crate) fn why_not(
    ctx: &QueryCtx,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<Option<String>, Error> {
    let called = ctx.called(agent)?;
    match standing(ctx, agent)? {
        Some(Standing::Active) => {}
        Some(Standing::Suspended) => return Ok(Some(format!("{called} is paused"))),
        Some(Standing::Revoked) | None => return Ok(Some(format!("{called} is no more"))),
    }
    let speaks = account_of(ctx, &ctx.env().program)?;
    let from: Vec<AccountNumber> = speaks.into_iter().chain([by]).collect();
    let Some(from) = unheard(ctx, agent, from)? else {
        return Ok(None);
    };
    let whom = match from == by {
        true => ctx.called(by)?,
        false => "the calendar".to_owned(),
    };
    Ok(Some(format!(
        "{called} answers only whom it was narrowed to, and {whom} is not among them: whoever manages it lets that in"
    )))
}

/// Refuses an agent that wouldn't do what `by` wants of it. One that is paused may be back by then.
pub(crate) fn answers(
    ctx: &QueryCtx,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<(), Error> {
    if !ctx.is_an_agent(agent)? {
        return Err(invalid(format!(
            "{} is no agent, and work is what an agent does: ask a person in with people",
            ctx.called(agent)?
        )));
    }
    if standing(ctx, agent)? == Some(Standing::Suspended) {
        return Ok(());
    }
    match why_not(ctx, agent, by)? {
        Some(why) => Err(unauthorized(why)),
        None => Ok(()),
    }
}
