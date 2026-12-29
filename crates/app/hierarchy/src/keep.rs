//! Kept folders, shown to people as Personal Workspaces: a top folder whose owner alone reads and
//! changes what sits within it, the account each folder and entry is kept for, whom a query reads
//! for, and how a program is asked whether its resources go in and told when they go in or come out.
use std::cell::OnceCell;

use ::program::{
    AccountNumber, Error, ExecCtx, Origin, ProgramId, QueryCtx, Reply as Answer, WHOEVER_ASKED,
    code, invalid, stale, unauthorized, wrong_state,
};
use identity_contract::{AsksAccount as _, Reading, ReadingAccount as _};

use crate::address;
use crate::brought_back::begins_anew;
use crate::levels::first_held;
use crate::names::{NAMES, shown};
use crate::rules::{filed_under, holder, said_from, under};
use crate::state::{ENDED, ENDED_KEPT, FOLDERS, KEEPING, KEPT_FOLDERS, TELL_BY_TRAIT};
use crate::{Child, Filing, Hooks, Op, Parent, Spot};

pub(crate) fn keeper(ctx: &QueryCtx, parent: &Parent) -> Result<Option<AccountNumber>, Error> {
    let mut at = parent.clone();
    loop {
        at = match at {
            Parent::Top => return Ok(None),
            Parent::Folder(folder) => {
                if let Some(owner) = KEPT_FOLDERS.get(ctx, &folder)? {
                    return Ok(Some(owner));
                }
                match FOLDERS.get(ctx, &folder)? {
                    Some(row) => under(row.parent),
                    None => return Ok(None),
                }
            }
            Parent::Entry(address) => match filed_under(ctx, &address)? {
                Some(above) => above,
                None => return ended_for(ctx, &address),
            },
        };
    }
}

pub(crate) fn kept(ctx: &QueryCtx, child: &Child) -> Result<Option<AccountNumber>, Error> {
    match child {
        Child::Folder(folder) => keeper(ctx, &Parent::Folder(*folder)),
        Child::Entry(address) => keeper(ctx, &Parent::Entry(address.clone())),
    }
}

fn ended_for(ctx: &QueryCtx, address: &str) -> Result<Option<AccountNumber>, Error> {
    match address::read(address) {
        Ok(read) => ENDED_KEPT.get(ctx, &read.key()),
        Err(_) => Ok(None),
    }
}

pub(crate) fn begins_again(
    ctx: &ExecCtx,
    key: &(String, String),
    address: &str,
) -> Result<(), Error> {
    if ENDED.has(ctx, key) {
        begins_anew(ctx, key)?;
    }
    if !ENDED_KEPT.has(ctx, key) {
        return Ok(());
    }
    ENDED_KEPT.remove(ctx, key);
    tell(ctx, address)
}

pub(crate) fn kept_for(
    ctx: &QueryCtx,
    children: &[Child],
) -> Result<Vec<(Child, Option<AccountNumber>)>, Error> {
    children
        .iter()
        .map(|child| Ok((child.clone(), kept(ctx, child)?)))
        .collect()
}

pub(crate) fn writes_in(
    ctx: &QueryCtx,
    by: AccountNumber,
    keeper: Option<AccountNumber>,
) -> Result<(), Error> {
    match keeper {
        Some(owner) if owner != by => Err(unauthorized(format!(
            "what sits in account {owner}'s Personal Workspace is theirs alone to change. {}",
            ctx.ask_account_to_sign(owner, "this op")?
        ))),
        _ => Ok(()),
    }
}

pub(crate) struct Reader<'a> {
    pub(crate) ctx: &'a QueryCtx,
    reading: OnceCell<Reading>,
}

impl<'a> Reader<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Reader<'a> {
        Reader {
            ctx,
            reading: OnceCell::new(),
        }
    }

    fn reading(&self) -> Result<Reading, Error> {
        if let Some(reading) = self.reading.get() {
            return Ok(*reading);
        }
        let reading = self.ctx.reading()?;
        Ok(*self.reading.get_or_init(|| reading))
    }

    pub(crate) fn sees(&self, keeper: Option<AccountNumber>) -> Result<bool, Error> {
        if keeper.is_none() {
            return Ok(true);
        }
        Ok(self.reading()?.sees(keeper))
    }

    pub(crate) fn sees_child(&self, child: &Child) -> Result<bool, Error> {
        self.sees(kept(self.ctx, child)?)
    }
}

pub(crate) fn keep(ctx: &ExecCtx, hooks: Hooks) -> Result<(), Error> {
    let Origin::Program(program) = &ctx.env().origin else {
        return Err(unauthorized(
            "Keep comes from a program, as itself, for its own resources",
        ));
    };
    KEEPING.put(ctx, &NAMES.stored(ctx, program)?, &hooks);
    Ok(())
}

/// The calling program tells by trait from now on, so the hooks an earlier build of it named go.
pub(crate) fn told_by_trait(ctx: &ExecCtx) -> Result<(), Error> {
    let program = NAMES.stored(ctx, &ctx.env().sending_program()?)?;
    if !TELL_BY_TRAIT.has(ctx, &program) {
        TELL_BY_TRAIT.insert(ctx, &program);
        KEEPING.remove(ctx, &program);
    }
    Ok(())
}

pub(crate) fn filing(ctx: &QueryCtx, by: AccountNumber, filing: &Filing) -> Result<(), Error> {
    let from = kept(ctx, &Child::Entry(filing.address.clone()))?;
    let to = keeper(ctx, &filing.parent)?;
    writes_in(ctx, by, from)?;
    writes_in(ctx, by, to)?;
    if from != to {
        crossing(
            ctx,
            &filing.address,
            to.map(|owner| (owner, &filing.parent)),
        )?;
    }
    Ok(())
}

pub(crate) fn everyone_would_read(ctx: &QueryCtx, address: &str) -> Result<Error, Error> {
    let address = shown(ctx, address.to_owned())?;
    Ok(stale(format!(
        "{address} is in your Personal Workspace, and everyone would read it where it goes: take it out of there first"
    )))
}

pub(crate) fn stays_kept(ctx: &QueryCtx, filing: &Filing) -> Result<(), Error> {
    let from = kept(ctx, &Child::Entry(filing.address.clone()))?;
    if from.is_none() {
        return Ok(());
    }
    if from != keeper(ctx, &filing.parent)? {
        return Err(everyone_would_read(ctx, &filing.address)?);
    }
    Ok(())
}

pub(crate) fn taking_out(ctx: &QueryCtx, by: AccountNumber, filed: &str) -> Result<(), Error> {
    let from = kept(ctx, &Child::Entry(filed.to_owned()))?;
    writes_in(ctx, by, from)?;
    if from.is_some() {
        crossing(ctx, filed, None)?;
    }
    Ok(())
}

fn crossing(
    ctx: &QueryCtx,
    address: &str,
    into: Option<(AccountNumber, &Parent)>,
) -> Result<(), Error> {
    let it = Parent::Entry(address.to_owned());
    if let Some(held) = first_held(ctx, &holder(&it)?)? {
        let held = said_from(ctx, &it, &held)?;
        let address = shown(ctx, address.to_owned())?;
        return Err(wrong_state(format!(
            "{address} holds {held}: only an entry holding none, not even one that is over, goes into or out of a Personal Workspace"
        )));
    }
    match into {
        Some((owner, parent)) => alone(ctx, address, owner, parent),
        None => Ok(()),
    }
}

fn alone(
    ctx: &QueryCtx,
    address: &str,
    owner: AccountNumber,
    parent: &Parent,
) -> Result<(), Error> {
    let filed = address::read(address)?;
    let program = &NAMES.now(ctx, &filed.program)?;
    let address = shown(ctx, address.to_owned())?;
    let held_alone = match TELL_BY_TRAIT.has(ctx, &filed.program) {
        true => match personal_trait::is_alone(ctx, program, filed.rest.clone(), owner) {
            Err(refused) if refused.code == code::UNSUPPORTED => None,
            answered => Some(answered?),
        },
        false => alone_by_hooks(ctx, &filed, program, owner)?,
    };
    match held_alone {
        Some(true) => return Ok(()),
        Some(false) => {}
        None => {
            return Err(wrong_state(format!(
                "{program} names no way to tell that one account alone holds its resources, so {address} does not go into a Personal Workspace"
            )));
        }
    }
    let why = format!(
        "{address} is not account {owner}'s alone and stays where it is: only what that account made, holds itself and nobody else has changed goes into its Personal Workspace, which nobody else sees. To keep it for account {owner}, make a new one as that account and file that there"
    );
    if !ctx.is_an_agent(owner)? {
        return Err(wrong_state(why));
    }
    let ask_them = ask_for_their_own(ctx, &address, parent)?;
    Err(wrong_state(format!(
        "{why}. To keep it for whoever asked you, this folder is the wrong one: it is account {owner}'s, and they never see it; theirs is one they make themselves. {ask_them}"
    )))
}

fn alone_by_hooks(
    ctx: &QueryCtx,
    filed: &address::Address,
    program: &ProgramId,
    owner: AccountNumber,
) -> Result<Option<bool>, Error> {
    let Some(hooks) = KEEPING.get(ctx, &filed.program)? else {
        return Ok(None);
    };
    let mut request = vec![hooks.alone.query];
    request.extend(abi::encode(&(filed.rest.clone(), owner)));
    let answer = ctx.query_raw(program.clone(), request)?;
    match answer.split_first() {
        Some((tag, rest)) if *tag == hooks.alone.reply => abi::decode::<bool>(rest)
            .map(Some)
            .map_err(|_| invalid(format!("{program} answered alone in another shape"))),
        _ => Err(invalid(format!(
            "{program} answered alone with another reply"
        ))),
    }
}

// The folder of that name that whoever asked makes for themselves, and the filing.
fn ask_for_their_own(ctx: &QueryCtx, address: &str, parent: &Parent) -> Result<String, Error> {
    let named = match parent {
        Parent::Folder(folder) => FOLDERS.get(ctx, folder)?.map(|row| row.name),
        Parent::Top | Parent::Entry(_) => None,
    };
    let Some(name) = named else {
        let both = "create_kept and then file_by_path, both in one request";
        return Ok(ctx.env().ask_to_sign(WHOEVER_ASKED, both));
    };
    let make = Op::CreateKept {
        name: name.clone(),
        description: String::new(),
        spot: Spot::Last,
    };
    let file = Op::FileByPath {
        address: address.to_owned(),
        folders: vec![name],
    };
    let ops = [make, file].map(|op| abi::encode(&op));
    Ok(ctx.env().ask_to_sign_instead(WHOEVER_ASKED, &ops))
}

pub(crate) fn tell(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let filed = address::read(address)?;
    let program = NAMES.now(ctx, &filed.program)?;
    if TELL_BY_TRAIT.has(ctx, &filed.program) {
        let owner = kept(ctx, &Child::Entry(address.to_owned()))?;
        personal_trait::kept(ctx, program, filed.rest, owner);
        return Ok(());
    }
    let Some(hooks) = KEEPING.get(ctx, &filed.program)? else {
        return Ok(());
    };
    let mut payload = vec![hooks.kept];
    payload.extend(abi::encode(&filed.rest));
    ctx.emit_raw(program, payload, Answer::None);
    Ok(())
}
