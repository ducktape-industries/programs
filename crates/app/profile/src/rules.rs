//! What each op checks, then writes: the vote names the owners group, its members set and clear
//! entries of the names and kinds the profile takes, and each blob entry holds its blob on its line.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, unexpected_reply};
use ownership_contract::{Query as OwnershipQuery, Reply as OwnershipReply};

use crate::state::{ENTRIES, OWNERS};
use crate::{
    AccountNumber, Entry, GroupId, Kind, PageRequest, PageResponse, Value, kind_of, kinds,
};

pub(crate) fn blob_line(name: &str) -> Vec<u8> {
    [name.as_bytes(), &[0]].concat()
}

pub(crate) fn set_owners(ctx: &ExecCtx, group: GroupId) -> Result<(), Error> {
    ctx.env().authority()?;
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipQuery::Group { id: group };
    match ctx.query::<OwnershipQuery, OwnershipReply>(&ownership, &asked)? {
        OwnershipReply::Group(Some(_)) => {}
        OwnershipReply::Group(None) => {
            return Err(not_found(format!("ownership has no group {group}")));
        }
        other => return Err(unexpected_reply(&ownership, "Group", &other)),
    }
    OWNERS.put(ctx, &group);
    Ok(())
}

pub(crate) fn set(ctx: &ExecCtx, name: String, value: Value) -> Result<(), Error> {
    let account = a_member_of_the_owners(ctx)?;
    let kind = taken(&name)?;
    let is_of_its_kind = kind.admits(&value);
    if !is_of_its_kind {
        return Err(invalid(format!("{name} takes {kind:?}, not {value:?}")));
    }
    if let Value::Blob { id, .. } = &value {
        ctx.blob_hold_on(*id, blob_line(&name))?;
    }
    let entry = Entry {
        value,
        set_by: account,
        height: ctx.env().height,
    };
    ENTRIES.put(ctx, &name, &entry);
    Ok(())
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
    Ok(())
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

pub(crate) fn owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error> {
    OWNERS.get(ctx)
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
    let account = ctx.sender_account()?;
    let Some(group) = OWNERS.get(ctx)? else {
        return Err(unauthorized(
            "the profile has no owners group yet: the validators' vote names it with set_owners",
        ));
    };
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = OwnershipQuery::InGroup { group, account };
    match ctx.query::<OwnershipQuery, OwnershipReply>(&ownership, &asked)? {
        OwnershipReply::InGroup(true) => Ok(account),
        OwnershipReply::InGroup(false) => Err(unauthorized(format!(
            "account {account} is no member of group {group}, whose members write the profile"
        ))),
        other => Err(unexpected_reply(&ownership, "InGroup", &other)),
    }
}
