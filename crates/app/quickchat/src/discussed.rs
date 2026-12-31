//! What quickchat answers of a quickchat's conversation: its two peers read it and post in it, its
//! agent hears it whole, it keeps no threads, and it is called as `called` says.
use ::program::{AccountNumber, Error, Principal, QueryCtx};
pub(crate) use quickchat_contract::{QUICKCHAT, resource};

use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, Resources, To, What,
};

use crate::program::Quickchat;
use crate::state::QUICKCHATS;
use crate::{QuickchatId, QuickchatRow, called};
use identity_role::ReadingAccount as _;

pub(crate) fn quickchat_of(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<QuickchatRow>, Error> {
    let names_a_quickchat = kind == QUICKCHAT;
    if !names_a_quickchat {
        return Ok(None);
    }
    let Ok(quickchat) = id.parse::<QuickchatId>() else {
        return Ok(None);
    };
    let Some(row) = QUICKCHATS.get(ctx, &quickchat)? else {
        return Ok(None);
    };
    match resource_trait::asked_by_a_program(ctx) {
        true => Ok(Some(row)),
        false => shown(ctx, row),
    }
}

pub(crate) fn shown(ctx: &QueryCtx, row: QuickchatRow) -> Result<Option<QuickchatRow>, Error> {
    let reading = ctx.reading()?;
    let is_a_peer = peers(&row).into_iter().any(|peer| reading.sees(Some(peer)));
    Ok(is_a_peer.then_some(row))
}

pub(crate) fn peers(row: &QuickchatRow) -> Vec<AccountNumber> {
    let mut peers = vec![row.opener, row.agent];
    peers.sort();
    peers.dedup();
    peers
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(None);
    };
    Ok(Some(Access {
        readers: Readers::Peers(peers(&row)),
        posting: Posting::Asked,
        hearing: Some(Hearing {
            owner: Some(row.agent),
            level: Level::All,
        }),
        apart: true,
        threads: false,
        tells_around: false,
        rules: None,
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let Some(row) = quickchat_of(ctx, kind, id)? else {
        return Ok(false);
    };
    let Principal::Account(account) = sender else {
        return Ok(false);
    };
    Ok(peers(&row).contains(account))
}

/// Its title is words of the two's: whoever keeps the conversation shows it to them alone, and no
/// other program is told it.
pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let row = match (quickchat_of(ctx, kind, id)?, messaging_trait::asks(ctx)?) {
        (Some(row), false) => shown(ctx, row)?,
        (row, _) => row,
    };
    let Some(row) = row else {
        return Ok(None);
    };
    let path = vec![row.id.to_string()];
    let title = called::one(ctx, &row)?;
    Ok(Some(Label { title, path }))
}

impl Resources for Quickchat {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        let mut admitted = Vec::new();
        for one in who {
            let is_let = match to {
                To::Post => may_post(ctx, kind, id, &one)?,
                To::TakePart | To::Answer => true,
                To::BeNamed => resource_trait::is_of_this_network(&one),
            };
            if is_let {
                admitted.push(one);
            }
        }
        Ok(admitted)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let (kind, id) = match what {
            What::Object { kind, id, part } if part.is_empty() => (kind, id),
            What::Object { .. } | What::Item { .. } => return Ok(None),
            What::Link { tail } => match tail.as_slice() {
                [id] => (QUICKCHAT.to_owned(), id.clone()),
                _ => return Ok(None),
            },
        };
        let label = label(ctx, &kind, &id)?;
        Ok(label.map(|label| Described {
            at: Address::of(resource_trait::Resource::new(
                ctx.env().program.as_str(),
                &kind,
                &id,
            )),
            seq: None,
            label: Some(label),
        }))
    }
}
