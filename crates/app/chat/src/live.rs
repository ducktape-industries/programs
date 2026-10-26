//! Offchain typing permissions follow the room's read and post policy.
use crate::state::{MEMBERS, channel};
use crate::{ChannelRow, dm_peers};
use program::live::{self, Grant};
use program::{Error, ExecCtx, Principal};
use sha2::{Digest, Sha256};

pub fn typing_room(channel: &str) -> String {
    format!(
        "typing/{}",
        program::abi::hex(&Sha256::digest(channel.as_bytes()))
    )
}

fn grant(channel: &ChannelRow, sealed: bool, seated: bool, principal: Option<&Principal>) -> Grant {
    let direct = dm_peers(&channel.id).is_some();
    let reads = !direct || principal.is_some_and(|principal| channel.owner == *principal || seated);
    let admitted = principal.map_or(!channel.members_only(), |principal| {
        channel.admits(principal, seated)
    });
    let writes = reads && !sealed && !channel.archived && admitted;
    Grant {
        publish: if writes {
            vec!["typing/{account}/*".into()]
        } else {
            vec![]
        },
        subscribe: if reads {
            vec!["typing/*".into()]
        } else {
            vec![]
        },
    }
}

fn put_member(ctx: &ExecCtx, channel: &ChannelRow, principal: &Principal) -> Result<(), Error> {
    let Principal::Account(account) = principal else {
        return Ok(());
    };
    let seated = MEMBERS.has(ctx, &(channel.id.clone(), principal.clone()));
    let sealed = crate::sealed::is_sealed(ctx, &channel.id);
    live::grant(
        ctx,
        &typing_room(&channel.id),
        Some(*account),
        grant(channel, sealed, seated, Some(principal)),
    );
    Ok(())
}

pub(crate) fn prepare(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    let sealed = crate::sealed::is_sealed(ctx, id);
    live::grant(
        ctx,
        &typing_room(id),
        None,
        grant(&channel, sealed, false, None),
    );
    put_member(ctx, &channel, &channel.owner)?;
    let sender = ctx.sender()?;
    let seated = MEMBERS.has(ctx, &(channel.id.clone(), sender.clone()));
    let admitted = channel.owner == sender || seated;
    if admitted {
        put_member(ctx, &channel, &sender)?;
    }
    Ok(())
}

pub(crate) fn refresh(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    let sealed = crate::sealed::is_sealed(ctx, id);
    live::grant(
        ctx,
        &typing_room(id),
        None,
        grant(&channel, sealed, false, None),
    );
    put_member(ctx, &channel, &channel.owner)?;
    for ((_, principal), _) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id.to_owned()))? {
        put_member(ctx, &channel, &principal)?;
    }
    Ok(())
}

pub(crate) fn membership(ctx: &ExecCtx, id: &str, principal: &Principal) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    let seated = MEMBERS.has(ctx, &(channel.id.clone(), principal.clone()));
    let admitted = seated || channel.owner == *principal;
    if admitted {
        return put_member(ctx, &channel, principal);
    }
    if let Principal::Account(account) = principal {
        live::revoke(ctx, &typing_room(id), Some(*account));
    }
    Ok(())
}
