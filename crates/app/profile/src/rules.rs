//! What each op checks, then writes: the members of the group that owns the network set and clear
//! entries of the names and kinds the profile takes, and each blob entry holds its blob on its line.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, unexpected_reply};
use ownership_contract::{Query as OwnershipQuery, Reply as OwnershipReply, network_owners_or};
use profile_trait::is_a_publishers_site;

use crate::state::{ENTRIES, OWNERS};
use crate::{
    AccountNumber, Entry, GroupId, Kind, LINKS, LOGO, PUBLISHER, PageRequest, PageResponse, Value,
    kind_of, kinds,
};

const HTTPS: &str = "https://";

pub(crate) fn blob_line(name: &str) -> Vec<u8> {
    [name.as_bytes(), &[0]].concat()
}

pub(crate) fn set(ctx: &ExecCtx, name: String, value: Value) -> Result<(), Error> {
    let account = a_member_of_the_owners(ctx)?;
    let kind = taken(&name)?;
    let is_of_its_kind = kind.admits(&value);
    if !is_of_its_kind {
        return Err(invalid(format!("{name} takes {kind:?}, not {value:?}")));
    }
    match name.as_str() {
        LINKS => opens_links(&value)?,
        PUBLISHER => publishes(&value)?,
        _ => {}
    }
    let already_stands = ENTRIES
        .get(ctx, &name)?
        .is_some_and(|entry| entry.value == value);
    if already_stands {
        return Ok(());
    }
    if let Value::Blob { id, .. } = &value {
        crate::linked::crosses(id)?;
        if let Some(held) = ctx.blob_stat(*id) {
            crate::linked::fits(held.len)?;
        }
        ctx.blob_hold_on(*id, blob_line(&name))?;
    }
    let entry = Entry {
        value,
        set_by: account,
        height: ctx.env().height,
    };
    ENTRIES.put(ctx, &name, &entry);
    changed(ctx, &name)
}

/// A link's password stands after the `#` of this address, so the page is one that nobody on the way
/// may put another in the place of, and has no `#` or `?` of its own.
fn opens_links(page: &Value) -> Result<(), Error> {
    let Value::Text(page) = page else {
        return Ok(());
    };
    let at = page.strip_prefix(HTTPS).unwrap_or_default();
    let is_a_page =
        !at.is_empty() && !at.contains(|c: char| c == '#' || c == '?' || c.is_whitespace());
    match is_a_page {
        true => Ok(()),
        false => Err(invalid(format!(
            "{LINKS} takes the https:// address of the web page that opens links, with no # or ? in it, not {page:?}"
        ))),
    }
}

fn publishes(site: &Value) -> Result<(), Error> {
    match site {
        Value::Text(site) if is_a_publishers_site(site) => Ok(()),
        other => Err(invalid(format!(
            "{PUBLISHER} takes the https:// address people here get Ducktape under, in letters, digits and . - _ ~ % : / alone and with no / at its end, since it stands in a command they paste into a terminal: not {other:?}"
        ))),
    }
}

pub(crate) fn clear(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    a_member_of_the_owners(ctx)?;
    taken(&name)?;
    let Some(entry) = ENTRIES.get(ctx, &name)? else {
        return Ok(());
    };
    if let Value::Blob { .. } = entry.value {
        ctx.blob_release_lines(blob_line(&name));
    }
    ENTRIES.remove(ctx, &name);
    changed(ctx, &name)
}

fn changed(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    match name == LOGO {
        true => crate::linked::logo_changed(ctx),
        false => Ok(()),
    }
}

pub(crate) fn entries(
    ctx: &QueryCtx,
    names: Vec<String>,
) -> Result<Vec<(String, Option<Entry>)>, Error> {
    names
        .into_iter()
        .map(|name| {
            let entry = ENTRIES.get(ctx, &name)?;
            Ok((name, entry))
        })
        .collect()
}

pub(crate) fn named(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<String>, Error> {
    Ok(ENTRIES.range(ctx, page)?.map(|(name, _)| name))
}

fn taken(name: &str) -> Result<Kind, Error> {
    kind_of(name).ok_or_else(|| {
        let taken: Vec<&str> = kinds().iter().map(|(known, _)| *known).collect();
        invalid(format!(
            "the profile takes no entry named {name:?}; it takes {}",
            taken.join(", ")
        ))
    })
}

fn a_member_of_the_owners(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    owners_of(ctx)?;
    ctx.sender_account()
}

/// The group that owns the network, asked by one of its members.
pub(crate) fn owners_of(ctx: &ExecCtx) -> Result<GroupId, Error> {
    let account = ctx.sender_account()?;
    let Some(group) = network_owners_or(ctx, &OWNERS)? else {
        return Err(unauthorized(
            "this network has no owners group yet: the validators' vote names it with ownership's NameOwners",
        ));
    };
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipQuery::InGroup { group, account };
    match ctx.query::<OwnershipQuery, OwnershipReply>(&ownership, &asked)? {
        OwnershipReply::InGroup(true) => Ok(group),
        OwnershipReply::InGroup(false) => Err(unauthorized(format!(
            "account {account} is no member of group {group}, the network's owners, who write the profile: ownership's Members lists them. {}",
            ctx.env().ask_to_sign("one of them", "this op")
        ))),
        other => Err(unexpected_reply(&ownership, "InGroup", &other)),
    }
}
