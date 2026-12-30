//! Who may write an item, what the kernel is told of each write, and the ops.
use abi::AccountNumber;
use abi::kernel::ownership::Guard;
use identity_role::{RequireAccount as _, account_of};
use ownership_role::{
    Amended, GroupId, Letting, Party, Recorded, Rule, Whose, Writers, acting_account,
};
use program::{Error, ExecCtx, QueryCtx, already_exists, not_found, unauthorized, wrong_state};

use crate::deeds::{At, DEEDS, Deed, OWNERS, Said, rule, said_as};

/// The one group there is, whose members own the network.
pub(crate) const THE_OWNERS: GroupId = 1;

const ALONE: &str = "Its owner alone";

pub(crate) fn owners(ctx: &QueryCtx, group: GroupId) -> Result<Vec<AccountNumber>, Error> {
    match group {
        THE_OWNERS => Ok(OWNERS.get(ctx)?.unwrap_or_default()),
        _ => Ok(Vec::new()),
    }
}

/// Whether an account is `party`, or the program or one of the group that `party` is.
pub(crate) fn acts_for(
    ctx: &QueryCtx,
    party: &Party,
    account: AccountNumber,
) -> Result<bool, Error> {
    match party {
        Party::Group(group) => Ok(owners(ctx, *group)?.contains(&account)),
        party => Ok(acting_account(ctx, party)? == Some(account)),
    }
}

pub(crate) fn is_let_in(
    ctx: &QueryCtx,
    write: &Writers,
    account: AccountNumber,
) -> Result<bool, Error> {
    let parties = match write {
        Writers::Anyone => return Ok(true),
        Writers::Owner => return Ok(false),
        Writers::Listed(parties) => parties,
    };
    for party in parties {
        if acts_for(ctx, party, account)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn said(ctx: &QueryCtx, deed: &Deed) -> Result<Said, Error> {
    let kept = rule(ctx, deed.rule)?;
    kept.ok_or_else(|| {
        wrong_state(format!(
            "an item links to rule #{}, which was never said",
            deed.rule
        ))
    })
}

fn may_write(ctx: &QueryCtx, deed: &Deed, by: &Party) -> Result<bool, Error> {
    let Some(account) = acting_account(ctx, by)? else {
        let is_open = said(ctx, deed)?.write == Writers::Anyone;
        return Ok(is_open | (deed.owner == *by));
    };
    match acts_for(ctx, &deed.owner, account)? {
        true => Ok(true),
        false => is_let_in(ctx, &said(ctx, deed)?.write, account),
    }
}

fn not_theirs(deed: &Deed) -> Error {
    unauthorized(format!(
        "that item is {}'s: have them send this, or LetWrite with you in add to let you write it",
        deed.owner
    ))
}

pub(crate) fn guard(ctx: &ExecCtx, guard: Guard) -> Result<(), Error> {
    ctx.env().kernel()?;
    let by = match guard.sender {
        Some(abi::Principal::Account(number)) => Party::Account(number),
        Some(abi::Principal::System) | None => Party::Program(guard.program.clone()),
    };
    for write in guard.writes {
        let at = (guard.program.clone(), write.key);
        let is_new = !write.existed & write.kept;
        if is_new & write.claimed.is_some() {
            links(ctx, &at, by.clone(), ALONE, Writers::Owner)?;
            continue;
        }
        let Some(deed) = DEEDS.get(ctx, &at)? else {
            continue;
        };
        if !may_write(ctx, &deed, &by)? {
            return Err(not_theirs(&deed));
        }
        if !write.kept {
            DEEDS.remove(ctx, &at);
        }
    }
    Ok(())
}

/// The item is `owner`'s, and links to their rule that lets just those of `write` in.
fn links(ctx: &ExecCtx, at: &At, owner: Party, name: &str, write: Writers) -> Result<(), Error> {
    let rule = said_as(ctx, &owner, name, write)?;
    DEEDS.put(ctx, at, &Deed { owner, rule });
    Ok(())
}

fn deed(ctx: &QueryCtx, at: &At) -> Result<Deed, Error> {
    DEEDS.get(ctx, at)?.ok_or_else(|| {
        not_found(format!(
            "{} keeps no item at that key: Rule says the whole key of one named without it",
            at.0
        ))
    })
}

fn deed_of_the_sender(ctx: &ExecCtx, at: &At) -> Result<Deed, Error> {
    let deed = deed(ctx, at)?;
    if ctx.env().authority().is_ok() {
        return Ok(deed);
    }
    match acts_for(ctx, &deed.owner, ctx.sender_account()?)? {
        true => Ok(deed),
        false => Err(not_theirs(&deed)),
    }
}

fn is_there(ctx: &QueryCtx, party: &Party) -> Result<bool, Error> {
    match party {
        Party::Account(number) => ctx.holds_account(*number),
        Party::Program(program) => Ok(account_of(ctx, program)?.is_some()),
        Party::Group(group) => Ok(!owners(ctx, *group)?.is_empty()),
        Party::Vote => Ok(true),
    }
}

pub(crate) fn transfer(ctx: &ExecCtx, at: At, to: Party) -> Result<(), Error> {
    if deed(ctx, &at)?.owner == to {
        return Ok(());
    }
    deed_of_the_sender(ctx, &at)?;
    if !is_there(ctx, &to)? {
        return Err(not_found(format!(
            "there is no {to}: read whose number it is first (identity's Find, or GroupWith of owners for the one group)"
        )));
    }
    links(ctx, &at, to, ALONE, Writers::Owner)?;
    let (program, key) = at;
    resource_trait::changed_hands(ctx, program, key);
    Ok(())
}

/// The item's owner says it, and the program whose key it is may say it whole for them.
pub(crate) fn let_write(ctx: &ExecCtx, at: At, name: &str, to: Letting) -> Result<(), Error> {
    let said_whole = matches!(to, Letting::Whole(_));
    let by_its_program = said_whole & itself(ctx).is_ok_and(|program| program == at.0);
    let deed = match by_its_program {
        true => deed(ctx, &at)?,
        false => deed_of_the_sender(ctx, &at)?,
    };
    let stands = said(ctx, &deed)?.write;
    let (write, not_listed) = match to {
        Letting::Whole(write) => (write.amended_for_item(&[], &[]), Vec::new()),
        Letting::Amended { add, remove } => {
            let write = stands.clone().amended_for_item(&add, &remove);
            (write, stands.missing(&remove))
        }
    };
    if !write.lets_the_same(&stands) {
        links(ctx, &at, deed.owner, name, write)?;
    }
    ctx.set_return_data(abi::encode(&Amended { not_listed }));
    Ok(())
}

/// The program whose own message this is, sent as its own account.
fn itself(ctx: &ExecCtx) -> Result<String, Error> {
    let program = ctx.env().sending_program()?;
    match account_of(ctx, &program)? == Some(ctx.sender_account()?) {
        true => Ok(program),
        false => Err(unauthorized(
            "a program says this of its own keys, in its own message and as its own account",
        )),
    }
}

pub(crate) fn record(ctx: &ExecCtx, items: Vec<Recorded>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    for Recorded { key, whose } in items {
        match whose {
            Whose::MovedFrom(from) => moved(ctx, from, key)?,
            Whose::Of { owner, rule, .. } => is_theirs(ctx, (program.clone(), key), owner, rule)?,
        }
    }
    Ok(())
}

/// What is recorded stays, unless it is the program's own to give away.
fn is_theirs(ctx: &ExecCtx, at: At, owner: Party, rule: Rule) -> Result<(), Error> {
    let its_own = Party::Program(at.0.clone());
    let recorded = DEEDS.get(ctx, &at)?;
    if recorded.is_some_and(|deed| deed.owner != its_own) {
        return Ok(());
    }
    let rule = match rule {
        Rule::Open => said_as(ctx, &owner, "Anyone", Writers::Anyone)?,
        Rule::OwnerOnly => said_as(ctx, &owner, ALONE, Writers::Owner)?,
        Rule::List { at, write, by } => said_as(ctx, &by, &at, write)?,
    };
    DEEDS.put(ctx, &at, &Deed { owner, rule });
    Ok(())
}

fn moved(ctx: &ExecCtx, from: Vec<u8>, to: Vec<u8>) -> Result<(), Error> {
    let program = itself(ctx)?;
    let (from, to) = ((program.clone(), from), (program, to));
    let deed = deed(ctx, &from)?;
    if DEEDS.has(ctx, &to) {
        return Err(already_exists(
            "that key has a record already: move the item to a key that has none",
        ));
    }
    DEEDS.remove(ctx, &from);
    DEEDS.put(ctx, &to, &deed);
    Ok(())
}
