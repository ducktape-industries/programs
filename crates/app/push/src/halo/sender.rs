//! The sender: it follows the notices record and wakes the first device of each account it is to,
//! one page of the record to a batch. One write keeps its place in the record, the batch the relay
//! has not answered and what that batch hands each account; the same batch is handed, under its
//! number, before the next is built.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use abi::BlobId;
use abi::role::halo::{FOLLOW, FollowAsk, HOLD, MAX_PAGE, SecretAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::{Query as Identity, Reply as Answer};
use notifications_contract::tables::{CHANGES, ENDS, NOTICES, RECEIVED, SEQ};
use notifications_contract::{Actor, ROLE};
use program::{Ctx, Error, ProgramId, Range, all, wrong_state};
use programs_contract::tables::ROLES;
use push_contract::{
    Authority, Enrolled, Enrollment, Letter, PURPOSE, Routed, Signed, Told, Wake, What,
};
use store::PageRequest;

use super::hosted::{asked, keep, kept, land, node, offered, put, query, release, secret};
use super::stream::{Due, Noted, Page, owed};
use crate::batch::Batch;
use crate::cards::MOVED;
use crate::devices::{DEVICES, Device, Registration, Retired};
use crate::{Op, Query, Reply};

const PLACE: &str = "place";
/// Where the sender of a `SetSender` route stood: through which change, and how many batches it built.
/// A relay sends no batch of a key whose number it took already, so the count goes on from there.
const COUNTED: &str = "sender";
const BODY: &str = "push-batch";
pub(super) const FOLLOWED: u32 = 0;
pub(super) const ENROLLED: u32 = 1;
pub(super) const SEATED: u32 = 2;
pub(super) const CARDED: u32 = 3;

pub(super) type Sent = (Retired, Wake);

/// Where the sender stands: in which program's record, through which change, through which
/// enrollment, how many batches it built, the last of them until the relay answers it, and what the
/// last write handed each account, until that is kept under the account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(super) struct Place {
    record: ProgramId,
    pub(super) through: u64,
    enrolled: u64,
    batches: u64,
    unanswered: Option<Built>,
    marks: Vec<(u64, Handed)>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Built {
    signed: Signed,
    body: BlobId,
    bundle: u64,
    wakes: Vec<Retired>,
}

/// Through which change of `record` an account was handed its notices, on the device of that order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(super) struct Handed {
    record: ProgramId,
    order: u64,
    through: u64,
}

fn handed(account: u64) -> String {
    format!("marked.{account}")
}

async fn mark(ctx: &Ctx, place: &mut Place) -> Result<(), Error> {
    for (account, mark) in std::mem::take(&mut place.marks) {
        keep(ctx, &handed(account), &mark).await?;
    }
    Ok(())
}

fn source(ctx: &Ctx) -> Result<ProgramId, Error> {
    ctx.env().role(ROLE).cloned()
}

fn head(ctx: &Ctx, source: &str) -> Result<u64, Error> {
    Ok(SEQ.row_of(ctx, source)?.unwrap_or_default())
}

fn noted(ctx: &Ctx, source: &str, change: notifications_contract::Change) -> Result<Noted, Error> {
    Ok(Noted {
        strength: NOTICES.row_of(ctx, source, &(change.recipient, change.seq))?,
        ends: ENDS.row_of(ctx, source, &change.seq)?,
        change,
    })
}

fn noted_after(
    ctx: &Ctx,
    source: &str,
    after: u64,
    through: u64,
) -> Result<Vec<(Noted, Option<u64>)>, Error> {
    let Some(count) = through.checked_sub(after).filter(|count| *count > 0) else {
        return Ok(Vec::new());
    };
    let scan = Range::prefix(CHANGES.prefix())
        .after(CHANGES.key(&after))
        .limit(count.min(u64::from(MAX_PAGE)));
    let mut page = Vec::new();
    for (_, change) in CHANGES.rows_of(ctx, source, scan)? {
        let received = RECEIVED.row_of(ctx, source, &change.recipient)?;
        page.push((noted(ctx, source, change)?, received));
    }
    Ok(page)
}

fn due_between(
    ctx: &Ctx,
    source: &str,
    account: u64,
    mut after: u64,
    through: u64,
) -> Result<Vec<(u64, Due)>, Error> {
    let mut due = Vec::new();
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
        for ((_, seq), _) in rows {
            if seq > through {
                return Ok(due);
            }
            let Some(change) = CHANGES.row_of(ctx, source, &seq)? else {
                continue;
            };
            if let Some(owes) = noted(ctx, source, change)?.due() {
                due.push((seq, owes));
            }
        }
        after = last;
    }
    Ok(due)
}

/// The sender's place in the record the network seats at the role now: a record it did not follow
/// yet is followed from its newest change on, and is its place only once it is followed.
pub(super) async fn placed(ctx: &Ctx) -> Result<Place, Error> {
    let record = source(ctx)?;
    let mut before: Option<Place> = kept(ctx, PLACE).await?;
    if let Some(place) = &mut before {
        mark(ctx, place).await?;
    }
    let place = match before {
        Some(place) if place.record == record => return Ok(place),
        Some(place) => Place {
            through: head(ctx, &record)?,
            record,
            ..place
        },
        None => {
            let counted: Option<(u64, u64)> = kept(ctx, COUNTED).await?;
            Place {
                through: head(ctx, &record)?,
                record,
                enrolled: 0,
                batches: counted.map_or(0, |(_, batches)| batches),
                unanswered: None,
                marks: Vec::new(),
            }
        }
    };
    follow_record(ctx, &place.record).await?;
    keep(ctx, PLACE, &place).await?;
    Ok(place)
}

async fn follow_record(ctx: &Ctx, record: &str) -> Result<(), Error> {
    let notices = FollowAsk {
        id: FOLLOWED,
        program: record.to_owned(),
        prefixes: vec![SEQ.key()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&notices)).await.map(drop)
}

pub(super) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let place = placed(ctx).await?;
    follow_record(ctx, &place.record).await?;
    let enrolled = FollowAsk {
        id: ENROLLED,
        program: ctx.env().program.clone(),
        prefixes: vec![DEVICES.prefix().as_bytes().to_vec()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&enrolled)).await?;
    let carded = FollowAsk {
        id: CARDED,
        program: ctx.env().program.clone(),
        prefixes: vec![MOVED.prefix().as_bytes().to_vec()],
    };
    ctx.call_raw(FOLLOW, abi::encode(&carded)).await?;
    let seated = FollowAsk {
        id: SEATED,
        program: programs_contract::PROGRAM.to_owned(),
        prefixes: vec![ROLES.key(&ROLE.to_owned())],
    };
    ctx.call_raw(FOLLOW, abi::encode(&seated)).await.map(drop)
}

/// The role's own row moved: the record of the program it names now is followed from here on.
pub(super) async fn seated(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    placed(ctx).await.map(drop)
}

pub(super) async fn sending(ctx: &Ctx) -> Result<Option<(Routed, Authority)>, Error> {
    let me = node(ctx).await?;
    let route = match query(ctx, Query::Routed).await? {
        Reply::Routed(route) => route.and_then(|route| route.read()),
        _ => return Err(wrong_state("push answered Routed with another reply")),
    };
    let grant = match query(ctx, Query::Outbound).await? {
        Reply::Authority(grant) => grant.filter(|grant| grant.key == me),
        _ => return Err(wrong_state("push answered Outbound with another reply")),
    };
    Ok(route.zip(grant))
}

pub(super) async fn opened(ctx: &Ctx, sealed: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    let sealed = sealed.to_vec();
    offered(ctx, SecretAsk::Open { sealed }).await
}

async fn enrolled(ctx: &Ctx, account: u64, device: &Device) -> Result<Option<Enrolled>, Error> {
    let Some(opened) = opened(ctx, &device.registration.sealed).await? else {
        return Ok(None);
    };
    let holder = device.holder(&ctx.env().chain_id, account);
    Ok(Enrollment::of(
        &opened,
        &holder,
        &device.registration.sender,
    ))
}

/// The account's device enrolled last of those whose enrollment reads, and the later ones that do not.
async fn first(
    ctx: &Ctx,
    account: u64,
) -> Result<(Option<(Device, Enrolled)>, Vec<Retired>), Error> {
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
    let mut unread = Vec::new();
    for device in devices {
        if let Some(enrolled) = enrolled(ctx, account, &device).await? {
            return Ok((Some((device, enrolled)), unread));
        }
        unread.push(device.retired(ctx, account));
    }
    Ok((None, unread))
}

async fn name_of(ctx: &Ctx, actor: &Actor) -> Result<Option<String>, Error> {
    let Actor::Account(number) = actor else {
        return Ok(None);
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let get = Identity::Get { number: *number };
    match asked::<Answer>(ctx, &identity, &get).await? {
        Answer::Account(account) => Ok(account.map(|account| account.card.name)),
        other => Err(program::unexpected_reply(&identity, "Get", &other)),
    }
}

async fn what(ctx: &Ctx, due: &Due) -> Result<What, Error> {
    Ok(match due {
        Due::Notice => What::Notice,
        Due::Ring { by } => What::Ring {
            by: name_of(ctx, by).await?,
        },
        Due::Over { added, .. } => What::Over { added: *added },
    })
}

async fn wakes(
    ctx: &Ctx,
    account: u64,
    (device, enrolled): (&Device, &Enrolled),
    due: &[(u64, Due)],
) -> Result<Vec<Sent>, Error> {
    let origin = device.retired(ctx, account);
    let sealing = due.iter().map(|(change, due)| async move {
        let letter = Letter::Told(Told {
            holder: enrolled.holder.clone(),
            change: *change,
            what: what(ctx, due).await?,
        });
        let ask = SecretAsk::Seal {
            to: enrolled.letters.key.to_vec(),
            plain: letter.written(),
        };
        offered::<Vec<u8>>(ctx, ask).await
    });
    let mut sent = Vec::new();
    for (letter, (_, due)) in all(sealing).await.into_iter().zip(due) {
        let Some(letter) = letter? else {
            continue;
        };
        let wake = Wake {
            token: enrolled.token.bytes.clone(),
            class: due.class(),
            letter,
        };
        sent.push((origin.clone(), wake));
    }
    Ok(sent)
}

fn unreceived(before: &Handed, order: u64, received: u64) -> Option<(u64, u64)> {
    (before.order != order && received < before.through).then_some((received, before.through))
}

/// What one account is sent, the mark that it was handed it, and its devices whose enrollment does not read.
#[derive(Default)]
pub(super) struct Addressed {
    pub(super) sent: Vec<Sent>,
    pub(super) mark: Option<(u64, Handed)>,
    pub(super) unread: Vec<Retired>,
}

async fn addressed(
    ctx: &Ctx,
    source: &str,
    account: u64,
    fresh: Vec<(u64, Due)>,
) -> Result<Addressed, Error> {
    let (first, unread) = first(ctx, account).await?;
    let Some((device, enrolled)) = first else {
        return Ok(Addressed {
            unread,
            ..Addressed::default()
        });
    };
    let order = device.registration.order;
    let before: Option<Handed> = kept(ctx, &handed(account)).await?;
    let before = before.filter(|before| before.record == source);
    let mut due = Vec::new();
    if let Some(before) = &before {
        let received = RECEIVED.row_of(ctx, source, &account)?.unwrap_or_default();
        if let Some((after, through)) = unreceived(before, order, received) {
            due = owed(due_between(ctx, source, account, after, through)?, 0);
        }
    }
    let through = before.as_ref().map_or(0, |before| before.through);
    due.extend(owed(fresh, through));
    let through = due.iter().map(|(seq, _)| *seq).fold(through, u64::max);
    let sent = wakes(ctx, account, (&device, &enrolled), &due).await?;
    let marked = before.is_some() || !due.is_empty();
    let mark = marked.then(|| {
        let record = source.to_owned();
        let handed = Handed {
            record,
            order,
            through,
        };
        (account, handed)
    });
    Ok(Addressed { sent, mark, unread })
}

/// The place moved past `through`, with what `addressed` holds as its unanswered batch and its
/// marks, in one write.
pub(super) async fn build(
    ctx: &Ctx,
    route: &Routed,
    grant: &Authority,
    place: &mut Place,
    through: u64,
    addressed: Vec<Addressed>,
) -> Result<(), Error> {
    place.through = through;
    let mut sent = Vec::new();
    for one in addressed {
        sent.extend(one.sent);
        place.marks.extend(one.mark);
    }
    if !sent.is_empty() {
        place.batches = (place.batches.checked_add(1))
            .ok_or_else(|| wrong_state("push batch sequence exhausted"))?;
        let (wakes, letters): (Vec<Retired>, Vec<Wake>) = sent.into_iter().unzip();
        let batch = Batch {
            path: grant.path.clone(),
            destination: route.relay.key,
            sequence: place.batches,
            wakes: letters,
        };
        let (header, body) = batch.parts(ctx);
        let sign = SecretAsk::Sign {
            purpose: PURPOSE.into(),
            message: abi::encode(&header),
        };
        let signature: Vec<u8> = secret(ctx, sign).await?;
        let (bundle, body) = put(ctx, BODY, body).await?;
        place.unanswered = Some(Built {
            signed: Signed { header, signature },
            body,
            bundle,
            wakes,
        });
    }
    keep(ctx, PLACE, place).await?;
    mark(ctx, place).await
}

/// The unanswered batch handed over, unless the route it was built for is gone: then no one takes it.
pub(super) async fn hand(
    ctx: &Ctx,
    route: &Routed,
    grant: &Authority,
    place: &mut Place,
) -> Result<(), Error> {
    let Some(built) = place.unanswered.clone() else {
        return Ok(());
    };
    let header = &built.signed.header;
    let for_this_route = header.destination == route.relay.key && header.path == grant.path;
    if for_this_route {
        let op = Op::Send {
            signed: built.signed,
            body: built.body,
            wakes: built.wakes,
        };
        land(ctx, &ctx.env().program, abi::encode(&op)).await?;
    }
    place.unanswered = None;
    keep(ctx, PLACE, place).await?;
    release(ctx, built.bundle, BODY).await
}

async fn drop_unread(ctx: &Ctx, devices: Vec<Retired>) -> Result<(), Error> {
    if devices.is_empty() {
        return Ok(());
    }
    let op = Op::DropDevices { devices };
    land(ctx, &ctx.env().program, abi::encode(&op))
        .await
        .map(drop)
}

pub(super) async fn send(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let mut place = placed(ctx).await?;
    let source = place.record.clone();
    let through = head(ctx, &source)?;
    let Some((route, grant)) = sending(ctx).await? else {
        place.through = through;
        return keep(ctx, PLACE, &place).await;
    };
    hand(ctx, &route, &grant, &mut place).await?;
    while place.through < through {
        let noted = noted_after(ctx, &source, place.through, through)?;
        let page = Page::after(place.through, noted)?;
        let requests = (page.recipients.into_iter())
            .map(|(account, due)| addressed(ctx, &source, account, due));
        let mut addressed: Vec<Addressed> =
            all(requests).await.into_iter().collect::<Result<_, _>>()?;
        let unread = (addressed.iter_mut())
            .flat_map(|one| std::mem::take(&mut one.unread))
            .collect();
        build(ctx, &route, &grant, &mut place, page.through, addressed).await?;
        hand(ctx, &route, &grant, &mut place).await?;
        drop_unread(ctx, unread).await?;
    }
    Ok(())
}

pub(super) type Row = (Vec<u8>, Option<Vec<u8>>);

fn order_of((_, row): &Row) -> Option<u64> {
    let registration: Registration = abi::decode(row.as_deref()?).ok()?;
    Some(registration.order)
}

/// Every enrollment as a placement that starts to follow them is handed them: those it did not see
/// yet are taken as they are when they are written.
pub(super) async fn seeded(ctx: &Ctx, rows: Vec<(Vec<u8>, Vec<u8>)>) -> Result<(), Error> {
    let known = kept::<Place>(ctx, PLACE).await?;
    let known = known.map_or(0, |place| place.enrolled);
    let new: Vec<Row> = (rows.into_iter())
        .map(|(key, row)| (key, Some(row)))
        .filter(|row| order_of(row).is_some_and(|order| order > known))
        .collect();
    match new.is_empty() {
        true => Ok(()),
        false => moved(ctx, new).await,
    }
}

pub(super) async fn moved(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let mut place = placed(ctx).await?;
    let Some((route, grant)) = sending(ctx).await? else {
        return Ok(());
    };
    hand(ctx, &route, &grant, &mut place).await?;
    let source = place.record.clone();
    let accounts: BTreeSet<u64> = writes
        .iter()
        .filter_map(|(key, _)| DEVICES.key_of(key).ok())
        .map(|(account, _)| account)
        .collect();
    for account in accounts {
        let mut owed = addressed(ctx, &source, account, Vec::new()).await?;
        let unread = std::mem::take(&mut owed.unread);
        let through = place.through;
        build(ctx, &route, &grant, &mut place, through, vec![owed]).await?;
        hand(ctx, &route, &grant, &mut place).await?;
        drop_unread(ctx, unread).await?;
    }
    let newest = writes.iter().filter_map(order_of).max();
    place.enrolled = place.enrolled.max(newest.unwrap_or_default());
    keep(ctx, PLACE, &place).await
}

#[cfg(test)]
mod tests;
