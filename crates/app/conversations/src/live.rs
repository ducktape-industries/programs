//! Offchain typing permissions follow who reads a conversation and who posts there, as its
//! program told; the accounts it follows are its members.
use crate::state::FOLLOWING;
use crate::{Access, Posting, Readers};

use program::live::{self, Grant};

use program::{AccountNumber, Error, ExecCtx, invalid};

fn typing_room(root_key: &str) -> Result<String, Error> {
    let resource = crate::Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    Ok(conversations_contract::typing_room(&resource))
}

fn grant(access: &Access, sealed: bool, member: bool, account: Option<AccountNumber>) -> Grant {
    let reads = match &access.readers {
        Readers::Anyone => true,
        Readers::Peers(peers) => account.is_some_and(|account| peers.contains(&account)),
    };
    let posts = match access.posting {
        Posting::Anyone => true,
        Posting::Asked => member,
        Posting::Closed => false,
    };
    let writes = reads && !sealed && posts;
    Grant {
        publish: match writes {
            true => vec!["typing/{account}/*".into()],
            false => vec![],
        },
        subscribe: match reads {
            true => vec!["typing/*".into()],
            false => vec![],
        },
    }
}

fn put_member(
    ctx: &ExecCtx,
    root_key: &str,
    access: &Access,
    account: AccountNumber,
) -> Result<(), Error> {
    let member = crate::opened::follows(ctx, root_key, account);
    let sealed = crate::sealed::takes_sealed_alone(ctx, root_key)?;
    live::grant(
        ctx,
        &typing_room(root_key)?,
        Some(account),
        grant(access, sealed, member, Some(account)),
    );
    Ok(())
}

pub(crate) fn prepare(ctx: &ExecCtx, root_key: &str) -> Result<(), Error> {
    let access = crate::opened::opened(ctx, root_key)?;
    let sealed = crate::sealed::takes_sealed_alone(ctx, root_key)?;
    live::grant(
        ctx,
        &typing_room(root_key)?,
        None,
        grant(&access, sealed, false, None),
    );
    put_member(ctx, root_key, &access, ctx.sender_account()?)
}

pub(crate) fn followed(
    ctx: &ExecCtx,
    root_key: &str,
    account: AccountNumber,
    following: bool,
) -> Result<(), Error> {
    let Some(access) = crate::opened::told(ctx, root_key)? else {
        return Ok(());
    };
    match following {
        true => put_member(ctx, root_key, &access, account),
        false => {
            live::revoke(ctx, &typing_room(root_key)?, Some(account));
            Ok(())
        }
    }
}

pub(crate) fn refresh(ctx: &ExecCtx, root_key: &str) -> Result<(), Error> {
    let access = crate::opened::opened(ctx, root_key)?;
    let sealed = crate::sealed::takes_sealed_alone(ctx, root_key)?;
    live::grant(
        ctx,
        &typing_room(root_key)?,
        None,
        grant(&access, sealed, false, None),
    );
    let resource_key = crate::address::resource_key(root_key).to_owned();
    for (_, account) in FOLLOWING.scan(ctx, FOLLOWING.prefix_of(&resource_key))? {
        put_member(ctx, root_key, &access, account)?;
    }
    Ok(())
}
