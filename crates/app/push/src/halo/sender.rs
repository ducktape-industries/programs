//! The sender's cursor through the notices record: each pass wakes every recipient's first device with
//! what it has not received and lands the signed batch as push's `Send`. Whether the first device
//! changed is decided once, in `addressed`, which both a pass and a device event call.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use abi::role::halo::{FOLLOW, FollowAsk, HOLD, MAX_PAGE, SecretAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::tables::{CHANGES, NOTICES, RECEIVED, SEQ};
use notifications_contract::{Change, ROLE, Strength};
use program::{Ctx, Error, ProgramId, Range, all, wrong_state};
use push_contract::{Authority, Class, PURPOSE, Signed, Wake};
use store::PageRequest;

use super::hosted::{keep, kept, land, node, put, query, release, secret};
use super::stream::{Cursor, Page, class};
use crate::batch::Batch;
use crate::devices::{Contact, DEVICES, Device, Retired};
use crate::{Op, Query, Reply, Route};

const POSITION: &str = "sender";
const BODY: &str = "push-batch";
pub(super) const FOLLOWED: u32 = 0;
pub(super) const ENROLLED: u32 = 1;

type Noted = (Change, Option<Strength>, Option<u64>);
type Sent = (Retired, Wake);

#[derive(BorshSerialize, BorshDeserialize)]
struct Handed {
    order: u64,
    through: u64,
}

fn handed(account: u64) -> String {
    format!("handed/{account}")
}

fn source(ctx: &Ctx) -> Result<ProgramId, Error> {
    ctx.env().role(ROLE).cloned()
}

fn head(ctx: &Ctx, source: &str) -> Result<u64, Error> {
    Ok(SEQ.row_of(ctx, source)?.unwrap_or_default())
}

fn noted_after(ctx: &Ctx, source: &str, after: u64, through: u64) -> Result<Vec<Noted>, Error> {
    let Some(count) = through.checked_sub(after).filter(|count| *count > 0) else {
        return Ok(Vec::new());
    };
    let scan = Range::prefix(CHANGES.prefix())
        .after(CHANGES.key(&after))
        .limit(count.min(u64::from(MAX_PAGE)));
    let mut noted = Vec::new();
    for (_, change) in CHANGES.rows_of(ctx, source, scan)? {
        let strength = NOTICES.row_of(ctx, source, &(change.recipient, change.seq))?;
        let received = RECEIVED.row_of(ctx, source, &change.recipient)?;
        noted.push((change, strength, received));
    }
    Ok(noted)
}

fn unreceived(
    ctx: &Ctx,
    source: &str,
    account: u64,
    mut after: u64,
    through: u64,
) -> Result<Vec<(u64, Class)>, Error> {
    let mut notices = Vec::new();
    while after < through {
        let scan = NOTICES
            .prefix_of(&account)
            .after(NOTICES.key(&(account, after)))
            .limit(u64::from(MAX_PAGE));
        let rows = NOTICES.rows_of(ctx, source, scan)?;
        let Some(((_, last), _)) = rows.last() else {
            break;
        };
        let last = *last;
        for ((_, seq), strength) in rows {
            if seq > through {
                return Ok(notices);
            }
            let Some(change) = CHANGES.row_of(ctx, source, &seq)? else {
                continue;
            };
            if let Some(class) = class(&change.kind, Some(strength)) {
                notices.push((seq, class));
            }
        }
        after = last;
    }
    Ok(notices)
}

pub(super) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let source = source(ctx)?;
    if kept::<Cursor>(ctx, POSITION).await?.is_none() {
        keep(ctx, POSITION, &Cursor::start(head(ctx, &source)?)).await?;
    }
    let notices = FollowAsk {
        id: FOLLOWED,
        program: source,
        prefixes: vec![SEQ.key()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&notices)).await?;
    let enrolled = FollowAsk {
        id: ENROLLED,
        program: ctx.env().program.clone(),
        prefixes: vec![DEVICES.prefix().as_bytes().to_vec()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&enrolled)).await.map(drop)
}

async fn sending(ctx: &Ctx) -> Result<Option<(Route, Authority)>, Error> {
    let me = node(ctx).await?;
    let route = match query(ctx, Query::Route).await? {
        Reply::Route(route) => route,
        _ => return Err(wrong_state("push answered Route with another reply")),
    };
    let grant = match query(ctx, Query::Outbound).await? {
        Reply::Authority(grant) => grant.filter(|grant| grant.key == me),
        _ => return Err(wrong_state("push answered Outbound with another reply")),
    };
    Ok(route.zip(grant))
}

async fn contact_of(ctx: &Ctx, account: u64, device: &Device) -> Result<Option<Contact>, Error> {
    let ask = SecretAsk::Open {
        sealed: device.registration.sealed.clone(),
    };
    let opened: Vec<u8> = match secret(ctx, ask).await {
        Ok(bytes) => bytes,
        Err(error)
            if matches!(
                error.code.as_str(),
                program::code::INVALID_INPUT | program::code::UNAUTHORIZED
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    Ok(device.contact(&ctx.env().chain_id, account, &opened))
}

async fn first(ctx: &Ctx, account: u64) -> Result<Option<(Device, Contact)>, Error> {
    let mut devices = Vec::new();
    let mut page = PageRequest::default();
    loop {
        let asked = Query::Devices {
            account,
            page: page.clone(),
        };
        let Reply::Devices(found) = query(ctx, asked).await? else {
            return Err(wrong_state("push answered Devices with another reply"));
        };
        devices.extend(found.items);
        page.after = found.next;
        if page.after.is_none() {
            break;
        }
    }
    devices.sort_by_key(|device| Reverse(device.registration.order));
    for device in devices {
        if let Some(contact) = contact_of(ctx, account, &device).await? {
            return Ok(Some((device, contact)));
        }
    }
    Ok(None)
}

async fn wakes(
    ctx: &Ctx,
    account: u64,
    device: &Device,
    contact: &Contact,
    notices: &[(u64, Class)],
) -> Result<Vec<Sent>, Error> {
    let origin = device.retired(ctx, account);
    let network = ctx.env().chain_id.clone();
    let seals = notices.iter().map(|(seq, _)| {
        let ask = SecretAsk::Seal {
            to: contact.recipient.to_vec(),
            plain: device.locator(&network, account, *seq),
        };
        secret::<Vec<u8>>(ctx, ask)
    });
    let mut sent = Vec::new();
    for (sealed, (_, class)) in all(seals).await.into_iter().zip(notices) {
        let wake = Wake {
            token: contact.token.clone(),
            class: *class,
            locator: sealed?,
        };
        sent.push((origin.clone(), wake));
    }
    Ok(sent)
}

fn owed(before: &Handed, order: u64, received: u64) -> Option<(u64, u64)> {
    (before.order != order && received < before.through).then_some((received, before.through))
}

async fn addressed(
    ctx: &Ctx,
    source: &str,
    account: u64,
    fresh: Vec<(u64, Class)>,
) -> Result<Vec<Sent>, Error> {
    let Some((device, contact)) = first(ctx, account).await? else {
        return Ok(Vec::new());
    };
    let order = device.registration.order;
    let before: Option<Handed> = kept(ctx, &handed(account)).await?;
    let mut notices = Vec::new();
    if let Some(before) = &before {
        let received = RECEIVED.row_of(ctx, source, &account)?.unwrap_or_default();
        if let Some((after, through)) = owed(before, order, received) {
            notices = unreceived(ctx, source, account, after, through)?;
        }
    }
    let through = before.as_ref().map_or(0, |before| before.through);
    let through = fresh.iter().map(|(seq, _)| *seq).fold(through, u64::max);
    notices.extend(fresh);
    let sent = wakes(ctx, account, &device, &contact, &notices).await?;
    if before.is_some() || !notices.is_empty() {
        keep(ctx, &handed(account), &Handed { order, through }).await?;
    }
    Ok(sent)
}

async fn hand(
    ctx: &Ctx,
    route: &Route,
    grant: &Authority,
    sequence: u64,
    sent: Vec<Sent>,
) -> Result<(), Error> {
    let (origins, wakes): (Vec<Retired>, Vec<Wake>) = sent.into_iter().unzip();
    let batch = Batch {
        path: grant.path.clone(),
        destination: route.relay.key,
        sequence,
        wakes,
    };
    let (header, body) = batch.parts(ctx);
    let sign = SecretAsk::Sign {
        purpose: PURPOSE.into(),
        message: abi::encode(&header),
    };
    let signature: Vec<u8> = secret(ctx, sign).await?;
    let (bundle, body) = put(ctx, BODY, body).await?;
    let op = Op::Send {
        signed: Signed { header, signature },
        body,
        wakes: origins,
    };
    let landed = land(ctx, &ctx.env().program, abi::encode(&op)).await;
    release(ctx, bundle, BODY).await?;
    landed.map(drop)
}

async fn cursor(ctx: &Ctx) -> Result<Cursor, Error> {
    kept(ctx, POSITION)
        .await?
        .ok_or_else(|| wrong_state("push has no start position"))
}

pub(super) async fn send(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let mut cursor = cursor(ctx).await?;
    let source = source(ctx)?;
    let through = head(ctx, &source)?;
    if through <= cursor.through {
        return Ok(());
    }
    let Some((route, grant)) = sending(ctx).await? else {
        return keep(ctx, POSITION, &cursor.advanced(through, false)?).await;
    };
    while cursor.through < through {
        let noted = noted_after(ctx, &source, cursor.through, through)?;
        let page = Page::after(cursor.through, noted)?;
        let requests = page
            .recipients
            .into_iter()
            .map(|(account, notices)| addressed(ctx, &source, account, notices));
        let mut sent = Vec::new();
        for group in all(requests).await {
            sent.extend(group?);
        }
        cursor = cursor.advanced(page.through, !sent.is_empty())?;
        keep(ctx, POSITION, &cursor).await?;
        if !sent.is_empty() {
            hand(ctx, &route, &grant, cursor.batches, sent).await?;
        }
    }
    Ok(())
}

pub(super) async fn moved(ctx: &Ctx, writes: Vec<(Vec<u8>, Option<Vec<u8>>)>) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let Some((route, grant)) = sending(ctx).await? else {
        return Ok(());
    };
    let source = source(ctx)?;
    let accounts: BTreeSet<u64> = writes
        .iter()
        .filter_map(|(key, _)| DEVICES.key_of(key).ok())
        .map(|(account, _)| account)
        .collect();
    for account in accounts {
        moved_on(ctx, &source, &route, &grant, account).await?;
    }
    Ok(())
}

async fn moved_on(
    ctx: &Ctx,
    source: &str,
    route: &Route,
    grant: &Authority,
    account: u64,
) -> Result<(), Error> {
    let sent = addressed(ctx, source, account, Vec::new()).await?;
    if sent.is_empty() {
        return Ok(());
    }
    let mut cursor = cursor(ctx).await?;
    cursor = cursor.advanced(cursor.through, true)?;
    keep(ctx, POSITION, &cursor).await?;
    hand(ctx, route, grant, cursor.batches, sent).await
}

#[cfg(test)]
mod tests {
    use super::{Handed, owed};

    #[test]
    fn a_new_first_device_is_owed_what_the_last_one_was_handed_and_the_account_did_not_receive() {
        let handed = Handed {
            order: 1,
            through: 10,
        };
        assert_eq!(owed(&handed, 2, 4), Some((4, 10)));
        assert_eq!(owed(&handed, 1, 4), None);
        assert_eq!(owed(&handed, 2, 10), None);
    }
}
