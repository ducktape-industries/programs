//! What the kernel, a node and whoever asks the role are answered, all worked out from the one list.
use abi::open::Open;
use abi::{AccountNumber, carrier, kernel, role};
use identity_role::{
    Asker, FOREIGN, Ground, Kind, Known, KnownPage, Nature, PageRequest, Party, ReadsFor,
    Reference, Refusal, Reply, Sort, Standing, Which, name,
};
use program::{Error, QueryCtx, unauthorized};

use crate::Query;
use crate::roll::{Accounts, Entry, Is};
use crate::rules::joined;

pub(crate) fn the_kernel(
    ctx: &QueryCtx,
    read: kernel::identity::Read,
) -> Result<kernel::identity::Reply, Error> {
    use kernel::identity::{Read, Reply};
    let accounts = Accounts::read(ctx)?;
    let number = match read {
        Read::Account(key) => signs_for(&accounts, &key)?,
        Read::OfProgram(program) => accounts.program(&program).map(|entry| entry.number),
        Read::Runs { program, account } => Some(run_by(ctx, &accounts, &program, account)?),
        other => return Err(program::kernel_unasked(&kernel::Read::Identity(other))),
    };
    Ok(Reply::Account(number))
}

pub(crate) fn a_node(
    ctx: &QueryCtx,
    read: carrier::identity::Read,
) -> Result<carrier::identity::Answer, Error> {
    use carrier::identity::{Answer, Read};
    let accounts = Accounts::read(ctx)?;
    let number = match read {
        Read::Account(key) => signs_for(&accounts, &key)?,
        Read::ReadsAs(key) => reads_as(&accounts, &key)?,
        Read::OfProgram(program) => accounts.program(&program).map(|entry| entry.number),
        Read::OfForeign { link, account } => {
            accounts.linked(link, account).map(|entry| entry.number)
        }
        Read::Invite(_) => return Ok(Answer::Invited(None)),
        other => return Err(program::carrier_unasked(&carrier::Read::Identity(other))),
    };
    Ok(Answer::Account(number))
}

pub(crate) fn whoever_asks(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let accounts = Accounts::read(ctx)?;
    let told = |number| accounts.get(number).map(|entry| accounts.told(entry));
    Ok(match query {
        Query::OfKey { key } => Reply::Number(signs_for(&accounts, &key)?),
        Query::Profile { number } => Reply::Profile(told(number).map(|account| account.profile())),
        Query::Get { number } => Reply::Account(told(number)),
        Query::Generation { key } => Reply::Generation(joined(&accounts, &key)),
        Query::ReadsAs { key } => Reply::Number(reads_as(&accounts, &key)?),
        Query::OfForeign { link, account } => {
            let theirs = accounts.linked(link, account);
            Reply::Number(theirs.map(|entry| entry.number))
        }
        Query::Crossing { number } => {
            let crossing = match accounts.get(number).map(|entry| &entry.is) {
                Some(Is::Linked { card, .. }) => Some(card.clone()),
                _ => told(number)
                    .and_then(|account| account.crossing())
                    .map(|crossing| Open::of(&crossing)),
            };
            Reply::Crossing(crossing)
        }
        Query::Refuses { pairs, why } => {
            let refuses = |(by, from): (AccountNumber, AccountNumber)| {
                let by = accounts.get(by);
                by.is_some_and(|by| match why {
                    Refusal::Blocked => by.blocks.contains(&from),
                    Refusal::Unanswered => is_silent_to(&accounts, by, from),
                })
            };
            Reply::Refuses(pairs.into_iter().map(refuses).collect())
        }
        Query::Who { are } => {
            let known = are.iter().map(|is| {
                let known = whose(&accounts, is).map(|entry| known(ctx, &accounts, entry));
                Ok(known.transpose()?.map(|known| Open::of(&known)))
            });
            Reply::Known(known.collect::<Result<_, Error>>()?)
        }
        Query::Find { which, page } => Reply::Listed(find(ctx, &accounts, which, &page)?),
        Query::ActsAs { mut among, on } => {
            match on {
                Ground::Under(by) => {
                    let acted_for = acted_for(&accounts, by);
                    among.retain(|account| acted_for.contains(account));
                }
                Ground::Key { key, since } => {
                    among.retain(|account| signed_since(&accounts, *account, &key, since));
                }
                Ground::Entrusted { .. } | Ground::Agreed(_) => among.clear(),
            }
            Reply::MayActFor(among)
        }
        Query::ReadFor { asker } => {
            let number = match asker {
                Asker::Key(key) => reads_as(&accounts, &key).ok().flatten(),
                Asker::Program {
                    program,
                    account: None,
                } => accounts.program(&program).map(|entry| entry.number),
                Asker::Program {
                    program,
                    account: Some(account),
                } => run_by(ctx, &accounts, &program, account).ok(),
            };
            let reads = number.map_or(ReadsFor::Nobody, ReadsFor::Account);
            Reply::ReadFor(Open::of(&reads))
        }
        Query::DoneBy { .. } => Reply::Sent(Vec::new()),
        Query::GuestsAnsweredBy => Reply::Number(None),
    })
}

fn acting(accounts: &Accounts, number: AccountNumber) -> Result<AccountNumber, Error> {
    match accounts.standing(number) {
        Standing::Active => Ok(number),
        Standing::Suspended => Err(unauthorized(format!("account {number} is suspended"))),
        Standing::Revoked => Err(unauthorized(format!("account {number} has ended"))),
    }
}

fn signs_for(accounts: &Accounts, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let entry = accounts.signing(key);
    entry
        .map(|entry| acting(accounts, entry.number))
        .transpose()
}

fn reads_as(accounts: &Accounts, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    if let Some(number) = signs_for(accounts, key)? {
        return Ok(Some(number));
    }
    let reads = accounts.reading(key).map(|entry| entry.number);
    Ok(reads.filter(|number| accounts.acts(*number)))
}

fn run_by(
    ctx: &QueryCtx,
    accounts: &Accounts,
    program: &str,
    number: AccountNumber,
) -> Result<AccountNumber, Error> {
    let entry = accounts.entry(number)?;
    let env = ctx.env();
    let runs = match &entry.is {
        Is::Agent { script, .. } => script.as_ref().map(|script| script.calls.as_str()),
        Is::Linked { .. } => env.role(role::CROSSPOND).ok().map(String::as_str),
        Is::Person | Is::Program(_) => None,
    };
    match runs == Some(program) {
        true => acting(accounts, number),
        false => Err(unauthorized(format!(
            "{program} does not run account {number}: SetAccount says which program does"
        ))),
    }
}

/// Whether an agent answers others and not this one; whoever is no agent answers for themselves.
fn is_silent_to(accounts: &Accounts, entry: &Entry, from: AccountNumber) -> bool {
    let Some(manager) = entry.manager() else {
        return false;
    };
    let mut sends = vec![Party::Account(from)];
    if let Some(Is::Program(program)) = accounts.get(from).map(|entry| &entry.is) {
        sends.push(Party::Program(program.clone()));
    }
    let manager = Party::Account(manager);
    !entry.answers.allows(Some(&manager), &sends)
}

/// Whether a key signed for an account at that height or later, before it left or the account stopped.
fn signed_since(accounts: &Accounts, number: AccountNumber, key: &[u8], since: u64) -> bool {
    let Some(entry) = accounts.get(number) else {
        return false;
    };
    let Some(held) = entry.joined(key).last() else {
        return false;
    };
    let ends = [held.until, accounts.stopped_at(number)];
    let first = ends.into_iter().flatten().min();
    first.is_none_or(|left_at| left_at > since)
}

/// Itself and whoever is above it, as far up as each acts and took on the one below.
fn acted_for(accounts: &Accounts, by: AccountNumber) -> Vec<AccountNumber> {
    let mut acted_for = Vec::new();
    for entry in accounts.up_from(by) {
        if !accounts.acts(entry.number) {
            break;
        }
        acted_for.push(entry.number);
        let goes_on = matches!(
            entry.is,
            Is::Agent {
                is_taken_on: true,
                ..
            }
        );
        if !goes_on {
            break;
        }
    }
    acted_for
}

fn whose<'a>(accounts: &'a Accounts, is: &Reference) -> Option<&'a Entry> {
    match is {
        Reference::Account(number) => accounts.get(*number),
        Reference::Key(key) => accounts.signing(key),
        Reference::Program(program) => accounts.program(program),
        Reference::Linked { link, account } => accounts.linked(*link, *account),
        Reference::Name(whole) => {
            let whole = name::key(whole);
            let here = accounts.0.iter().filter(|entry| entry.number < FOREIGN);
            let mut called = here.filter(|entry| {
                let is_called_so = name::key(&entry.card.name) == whole;
                is_called_so && !entry.has_ended()
            });
            match (called.next(), called.next()) {
                (Some(only), None) => Some(only),
                _ => None,
            }
        }
    }
}

fn known(ctx: &QueryCtx, accounts: &Accounts, entry: &Entry) -> Result<Known, Error> {
    let account = accounts.told(entry);
    let (home, nature) = match &entry.is {
        Is::Linked { link, card, .. } => {
            let home = crosspond_trait::called(ctx, *link)?;
            (home, card.read().map(|card| card.nature))
        }
        _ => (None, account.nature().as_ref().map(Open::<Nature>::of)),
    };
    Ok(Known {
        looks: entry.looks.iter().map(Open::of).collect(),
        status: entry.status.clone(),
        standing: accounts.standing(entry.number),
        answers: entry.manager().map(|_| entry.answers.clone()),
        departures: entry
            .keys
            .iter()
            .filter(|held| held.until.is_some())
            .count() as u64,
        home,
        nature,
        ..Known::of(&account)
    })
}

fn find(
    ctx: &QueryCtx,
    accounts: &Accounts,
    which: Which,
    page: &PageRequest,
) -> Result<KnownPage, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&which))?;
    let numbers = listed(ctx, accounts, &which)?;
    let all = matches!(which, Which::Of(_)).then_some(numbers.len() as u64);
    let page = listing.slice(&numbers)?.try_map(|number| {
        let known = known(ctx, accounts, accounts.entry(number)?)?;
        Ok(Open::of(&known))
    })?;
    Ok(KnownPage {
        accounts: page.into(),
        all,
    })
}

fn listed(ctx: &QueryCtx, accounts: &Accounts, which: &Which) -> Result<Vec<AccountNumber>, Error> {
    let kind = |entry: &Entry| accounts.told(entry).kind();
    let is_in = |entry: &&Entry| match which {
        Which::Every => true,
        Which::Of(sort) => !entry.has_ended() && Sort::of(&kind(entry)) == *sort,
        Which::Named { .. } => !entry.has_ended(),
        Which::ManagedBy(by) => entry.manager() == Some(*by),
        Which::RunBy(program) => {
            let kind = kind(entry);
            matches!(kind, Kind::Program { script: Some(script), .. } if script.calls == *program)
        }
        Which::Linked { link: from, name } => {
            let is_theirs = matches!(entry.is, Is::Linked { link, .. } if link == *from);
            let called = name.as_ref().is_none_or(|name| entry.card.name == *name);
            is_theirs && called
        }
        Which::BlockedBy(by) => {
            let by = accounts.get(*by);
            by.is_some_and(|by| by.blocks.contains(&entry.number))
        }
    };
    let held = accounts.0.iter().filter(is_in);
    if let Which::Named { starts, programs } = which {
        let held = held.map(|entry| known(ctx, accounts, entry));
        let mut held = held.collect::<Result<Vec<Known>, Error>>()?;
        held.retain(|known| *programs | known.is_somebody());
        let found = name::found(held, starts).into_iter();
        return Ok(found.map(|known| known.number).collect());
    }
    let mut numbers: Vec<AccountNumber> = held.map(|entry| entry.number).collect();
    numbers.sort_unstable();
    Ok(numbers)
}
