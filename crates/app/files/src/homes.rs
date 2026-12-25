//! Whose each home folder is: `/home/<segment>` belongs to one account, recorded when the folder is
//! made and never read from the account's name again. The segment is the name the account has then,
//! or `<name>-<number>` where that folder is there already or could be read as another's.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply};
use abi::open::Open;
use identity_contract::{
    Face, Kind, Profile, Query as Identity, Reply as Known, Standing, name as found_by,
};
use store::PageRequest;
use unicode_normalization::UnicodeNormalization;

use crate::objects::Folders;
use crate::paths::{Keeper, Roots, join, segments};
use crate::state::{GUARDED, HEAD, HOME_OF, HOMES, HOMES_RECORDED};
use crate::tree::TreeEdit;

pub(crate) fn owner(
    ctx: &QueryCtx,
    root: &str,
    home: &str,
) -> Result<Option<AccountNumber>, Error> {
    if let Some(recorded) = HOMES.get(ctx, &home.to_owned())? {
        return Ok(Some(recorded));
    }
    match made_for_nobody(ctx, root, home)? {
        true => Ok(None),
        false => would_be(ctx, root, home),
    }
}

fn made_for_nobody(ctx: &QueryCtx, root: &str, home: &str) -> Result<bool, Error> {
    let every_home_is_recorded = HOMES_RECORDED.get(ctx)?.is_some();
    Ok(every_home_is_recorded && made(ctx, &[root.to_owned(), home.to_owned()])?)
}

fn would_be(ctx: &QueryCtx, root: &str, home: &str) -> Result<Option<AccountNumber>, Error> {
    let named_for = match numbered(home) {
        Some(number) => Some(number),
        None => the_only_one_named(ctx, home)?,
    };
    let Some(theirs) = named_for else {
        return Ok(None);
    };
    let is_the_home_they_get = segment_of(ctx, root, theirs)?.as_deref() == Some(home);
    Ok(is_the_home_they_get.then_some(theirs))
}

pub(crate) fn homes(
    ctx: &QueryCtx,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<Option<String>>, Error> {
    let roots = Roots::read(ctx)?;
    let Some(root) = roots.homes() else {
        return Ok(vec![None; accounts.len()]);
    };
    let home = |account| {
        let segment = segment_of(ctx, root, account)?;
        Ok(segment.map(|segment| join(&[root.to_owned(), segment])))
    };
    accounts.into_iter().map(home).collect()
}

fn segment_of(ctx: &QueryCtx, root: &str, account: AccountNumber) -> Result<Option<String>, Error> {
    if let Some(kept) = HOME_OF.get(ctx, &account)? {
        return Ok(Some(kept));
    }
    let Some(name) = name_of(ctx, account)? else {
        return Ok(None);
    };
    let Some(plain) = plain(&name) else {
        return Ok(Some(format!("account-{account}")));
    };
    let free = match HOMES.get(ctx, &plain)? {
        Some(held) => held == account,
        None => !made_for_nobody(ctx, root, &plain)?,
    };
    let reads_as_another_accounts = numbered(&plain).is_some_and(|number| number != account);
    let takes_its_plain_name = free && !reads_as_another_accounts;
    Ok(Some(match takes_its_plain_name {
        true => plain,
        false => format!("{plain}-{account}"),
    }))
}

fn plain(name: &str) -> Option<String> {
    let name: String = name.nfc().collect();
    let named = segments(&format!("/{name}")).ok()?;
    <[String; 1]>::try_from(named).ok().map(|[segment]| segment)
}

fn numbered(segment: &str) -> Option<AccountNumber> {
    let (_, number) = segment.rsplit_once('-')?;
    number.parse().ok()
}

fn name_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<String>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Identity::Profile { number: account };
    match ctx.query::<Identity, Known>(&identity, &asked)? {
        Known::Profile(profile) => Ok(profile.map(|profile| profile.name)),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

fn the_only_one_named(ctx: &QueryCtx, name: &str) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let sought = found_by::key(name);
    let mut theirs = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let asked = Identity::Named {
            starts: name.to_owned(),
            programs: true,
            page: page.clone(),
        };
        let found = match ctx.query::<Identity, Known>(&identity, &asked)? {
            Known::Found(found) => found,
            other => return Err(unexpected_reply(&identity, "Named", &other)),
        };
        let faces: Vec<Face> = found.items.iter().filter_map(Open::read).collect();
        let longer_names_began = faces.last().is_none_or(|last| {
            let last = found_by::key(&last.name);
            !found_by::words(&last).any(|word| word == sought)
        });
        let here = faces
            .into_iter()
            .filter(|face| !matches!(face.kind, Kind::Foreign { .. }));
        theirs.extend(here.filter(|face| face.name == name));
        let every_one_was_seen = longer_names_began || found.next.is_none();
        if every_one_was_seen {
            return Ok(match theirs.as_slice() {
                [one] => Some(one.number),
                _ => None,
            });
        }
        page.after = found.next;
    }
}

fn each_by_name(ctx: &QueryCtx) -> Result<BTreeMap<String, Vec<AccountNumber>>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let limit = PageRequest::every().limit() as u32;
    let mut named: BTreeMap<String, Vec<AccountNumber>> = BTreeMap::new();
    let mut after = None;
    loop {
        let asked = Identity::Profiles { after, limit };
        let (profiles, next) = match ctx.query::<Identity, Known>(&identity, &asked)? {
            Known::Profiles { profiles, next } => (profiles, next),
            other => return Err(unexpected_reply(&identity, "Profiles", &other)),
        };
        for profile in profiles.into_iter().filter(lives_here) {
            named.entry(profile.name).or_default().push(profile.number);
        }
        if next.is_none() {
            return Ok(named);
        }
        after = next;
    }
}

fn lives_here(profile: &Profile) -> bool {
    match profile.kind {
        Kind::Foreign { .. } => false,
        Kind::Program { standing, .. } => standing != Standing::Revoked,
        Kind::User | Kind::System(_) => true,
    }
}

fn alone(named: &BTreeMap<String, Vec<AccountNumber>>, name: &str) -> Option<AccountNumber> {
    match named.get(name)?.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

fn record(ctx: &ExecCtx, home: &str, account: AccountNumber) {
    HOMES.put(ctx, &home.to_owned(), &account);
    if !HOME_OF.has(ctx, &account) {
        HOME_OF.put(ctx, &account, &home.to_owned());
    }
}

pub(crate) fn settle(
    ctx: &ExecCtx,
    roots: &Roots,
    path: &[String],
    by: Option<AccountNumber>,
) -> Result<(), Error> {
    let folder = &path[..path.len().min(2)];
    let Some(Keeper::Home(home)) = roots.keeper(folder) else {
        return Ok(());
    };
    if HOMES.has(ctx, &home.to_owned()) {
        return Ok(());
    }
    if let Some(by) = by {
        let is_the_home_they_have = segment_of(ctx, &folder[0], by)?.as_deref() == Some(home);
        if is_the_home_they_have {
            record(ctx, home, by);
            return Ok(());
        }
    }
    if made(ctx, folder)? {
        return Ok(());
    }
    if let Some(theirs) = would_be(ctx, &folder[0], home)? {
        record(ctx, home, theirs);
    }
    Ok(())
}

fn made(ctx: &QueryCtx, folder: &[String]) -> Result<bool, Error> {
    let head = HEAD.get(ctx)?.map(|row| row.root);
    TreeEdit::over(&Folders::of(ctx), head).holds(folder)
}

pub(crate) fn record_those_made_before(ctx: &ExecCtx, roots: &Roots) -> Result<(), Error> {
    if HOMES_RECORDED.get(ctx)?.is_some() {
        return Ok(());
    }
    let Some(root) = roots.homes() else {
        return Ok(());
    };
    HOMES_RECORDED.put(ctx, &ctx.env().height);
    let folder = join(&[root.to_owned()]);
    let homes = homes_in(ctx, &folder)?;
    if homes.is_empty() {
        return Ok(());
    }
    let named = each_by_name(ctx)?;
    for home in &homes {
        if let Some(account) = alone(&named, home) {
            let guarded_by = guards_owner(ctx, &format!("{folder}/{home}"))?;
            if guarded_by.is_none_or(|owner| owner == account) {
                record(ctx, home, account);
            }
        }
    }
    for home in homes {
        if HOMES.has(ctx, &home) {
            continue;
        }
        if let Some(account) = guards_owner(ctx, &format!("{folder}/{home}"))? {
            record(ctx, &home, account);
        }
    }
    Ok(())
}

fn homes_in(ctx: &QueryCtx, folder: &str) -> Result<Vec<String>, Error> {
    if !made(ctx, &segments(folder)?)? {
        return Ok(Vec::new());
    }
    let mut homes = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let (_, listed) = crate::queries::list(ctx, folder, None, &page)?;
        let names = listed.items.into_iter().filter_map(|entry| {
            let name = entry.path.strip_prefix(folder)?.strip_prefix('/')?;
            Some(name.to_owned())
        });
        homes.extend(names);
        let Some(after) = listed.next else {
            return Ok(homes);
        };
        page.after = Some(after);
    }
}

fn guards_owner(ctx: &QueryCtx, path: &str) -> Result<Option<AccountNumber>, Error> {
    let path = path.to_owned();
    let Ok(ownership) = ctx.env().role(abi::role::OWNERSHIP).cloned() else {
        return Ok(None);
    };
    if !GUARDED.has(ctx, &path) {
        return Ok(None);
    }
    let asked = ownership_contract::Query::Record {
        program: ctx.env().program.clone(),
        key: GUARDED.key(&path),
    };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(&ownership, &asked)? {
        ownership_contract::Reply::Record(record) => {
            Ok(record.and_then(|record| match record.owner {
                ownership_contract::Party::Account(account) => Some(account),
                _ => None,
            }))
        }
        other => Err(unexpected_reply(&ownership, "Record", &other)),
    }
}
