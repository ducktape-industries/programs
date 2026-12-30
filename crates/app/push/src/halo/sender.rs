//! The sender: it follows the notices record and wakes the first device of each account it is to,
//! one page of what is due to a batch (`round`). One write keeps its place in the record, the batch the
//! relay is not done with and what becomes of each account's alerts by it.
mod older;
mod round;

use std::cmp::Reverse;

use abi::role::halo::{FOLLOW, FollowAsk, HOLD, MAX_PAGE, SecretAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::{Query as Identity, Reply as Answer};
use notifications_contract::tables::{CHANGES, ENDS, NOTICES, RECEIVED, RECEIVED_ON, SEQ};
use notifications_contract::{Actor, ROLE, Strength};
use program::{Ctx, Error, ProgramId, Range, all, wrong_state};
use programs_contract::tables::ROLES;
use push_contract::{
    Authority, Enrolled, Enrollment, Handed, Letter, Routed, Says, Signed, Stands, Told, Waiting,
    Wake, What,
};
use round::{Left, forward};
use store::PageRequest;

use super::cards;
use super::hosted::{asked, decode, keep, kept, kept_bytes, node, offered, query};
use super::mark::Mark;
use super::stream::{Due, Noted};
use crate::cards::MOVED;
use crate::devices::{DEVICES, Device, Registration, Retired};
use crate::seen::{SEEN, WAITED};
use crate::send::HANDED;
use crate::{Query, Reply};

const PLACE: &str = "place";
const FROM: &str = "followed";
/// Where the sender of a route set before relays named a web key stood: through which change, and how many batches it built.
/// A relay sends no batch of a key whose number it took already, so the count goes on from there.
const COUNTED: &str = "sender";
pub(super) const FOLLOWED: u32 = 0;
pub(super) const ENROLLED: u32 = 1;
pub(super) const SEATED: u32 = 2;
pub(super) const CARDED: u32 = 3;
pub(super) const SAW: u32 = 4;
pub(super) const OVERDUE: u32 = 5;
pub(super) const ANSWERED: u32 = 6;

pub(super) type Sent = (Retired, Wake);

/// Where the sender stands: in which program's record, through which change, through which
/// enrollment, how many batches it built, the last of them until the relay is done with it, and what
/// that one makes of each account's alerts, until that is kept under the account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Place {
    record: ProgramId,
    through: u64,
    enrolled: u64,
    batches: u64,
    unanswered: Option<Built>,
    marks: Vec<(u64, Mark)>,
}

/// The change of `record` the sender passed on to without reading the ones before it. It read every one
/// since, so a mark that ends before it knows neither what is over nor what was seen.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Followed {
    record: ProgramId,
    from: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
struct Built {
    signed: Signed,
    body: Vec<u8>,
    wakes: Vec<Retired>,
}

fn handed(account: u64) -> String {
    format!("handed.{account}")
}

async fn stood(ctx: &Ctx) -> Result<Option<Place>, Error> {
    let Some(kept) = kept_bytes(ctx, PLACE).await? else {
        return Ok(None);
    };
    match decode(&kept) {
        Ok(place) => Ok(Some(place)),
        Err(_) => older::place(ctx, &kept).await.map(Some),
    }
}

async fn mark(ctx: &Ctx, place: &mut Place) -> Result<(), Error> {
    if place.marks.is_empty() {
        return Ok(());
    }
    for (account, mark) in std::mem::take(&mut place.marks) {
        keep(ctx, &handed(account), &mark).await?;
    }
    keep(ctx, PLACE, place).await
}

async fn marked(ctx: &Ctx, followed: &Followed, account: u64) -> Result<Option<Mark>, Error> {
    let mark = match older::mark(ctx, account).await? {
        Some(mark) => Some(mark),
        None => kept(ctx, &handed(account)).await?,
    };
    let of_it = mark.filter(|mark: &Mark| mark.record == followed.record);
    Ok(of_it.map(|mark| mark.emptied_through(followed.from)))
}

async fn passed_on(ctx: &Ctx, place: &Place) -> Result<(), Error> {
    let followed = Followed {
        record: place.record.clone(),
        from: place.through,
    };
    keep(ctx, FROM, &followed).await?;
    keep(ctx, PLACE, place).await
}

async fn followed(ctx: &Ctx, place: &Place) -> Result<Followed, Error> {
    let kept: Option<Followed> = kept(ctx, FROM).await?;
    let of_it = kept.filter(|followed| followed.record == place.record);
    Ok(of_it.unwrap_or_else(|| Followed {
        record: place.record.clone(),
        from: 0,
    }))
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

fn noted_after(ctx: &Ctx, source: &str, after: u64, through: u64) -> Result<Vec<Noted>, Error> {
    let Some(count) = through.checked_sub(after).filter(|count| *count > 0) else {
        return Ok(Vec::new());
    };
    let scan = Range::prefix(CHANGES.prefix())
        .after(CHANGES.key(&after))
        .limit(count.min(u64::from(MAX_PAGE)));
    let changes = CHANGES.rows_of(ctx, source, scan)?;
    (changes.into_iter())
        .map(|(_, change)| noted(ctx, source, change))
        .collect()
}

fn due_again(ctx: &Ctx, source: &str, changes: Vec<u64>) -> Result<Vec<(u64, Due)>, Error> {
    let mut due = Vec::new();
    for seq in changes {
        let Some(change) = CHANGES.row_of(ctx, source, &seq)? else {
            continue;
        };
        if let Some(owes) = noted(ctx, source, change)?.due() {
            due.push((seq, owes));
        }
    }
    Ok(due)
}

/// The sender's place in the record the network seats at the role now: a record it did not follow
/// yet is followed from its newest change on, and is its place only once it is followed.
async fn placed(ctx: &Ctx) -> Result<Place, Error> {
    let record = source(ctx)?;
    let mut before = stood(ctx).await?;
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
    follow_rows(ctx, FOLLOWED, &place.record, SEQ.key()).await?;
    passed_on(ctx, &place).await?;
    Ok(place)
}

async fn follow_rows(ctx: &Ctx, id: u32, program: &str, rows: Vec<u8>) -> Result<(), Error> {
    let ask = FollowAsk {
        id,
        program: program.to_owned(),
        prefixes: vec![rows],
    };
    ctx.call_raw(FOLLOW, abi::encode(&ask)).await.map(drop)
}

pub(super) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let place = placed(ctx).await?;
    follow_rows(ctx, FOLLOWED, &place.record, SEQ.key()).await?;
    let push = &ctx.env().program;
    for (id, rows) in [
        (ENROLLED, DEVICES.prefix().into()),
        (CARDED, MOVED.prefix().into()),
        (SAW, SEEN.prefix().into()),
        (OVERDUE, WAITED.prefix().into()),
        (ANSWERED, HANDED.key()),
    ] {
        follow_rows(ctx, id, push, rows).await?;
    }
    let role = ROLES.key(&ROLE.to_owned());
    follow_rows(ctx, SEATED, programs_contract::PROGRAM, role).await
}

/// The role's own row moved: the record of the program it names now is followed from here on.
pub(super) async fn seated(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    placed(ctx).await.map(drop)
}

async fn sending(ctx: &Ctx) -> Result<Option<(Routed, Authority)>, Error> {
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

/// The account's device enrolled last of those whose enrollment reads, and whether any was enrolled
/// before it.
struct Phone {
    device: Device,
    enrolled: Enrolled,
    has_one_before: bool,
}

async fn first(ctx: &Ctx, account: u64) -> Result<(Option<Phone>, Vec<Retired>), Error> {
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
    let mut devices = devices.into_iter();
    while let Some(device) = devices.next() {
        if let Some(enrolled) = enrolled(ctx, account, &device).await? {
            let phone = Phone {
                device,
                enrolled,
                has_one_before: !devices.as_slice().is_empty(),
            };
            return Ok((Some(phone), unread));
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
    let accounts = vec![*number];
    match asked::<Answer>(ctx, &identity, &Identity::Faces { accounts }).await? {
        Answer::Faces(faces) => {
            let mut faces = faces.into_iter().flatten().filter_map(|face| face.read());
            Ok(faces.next().map(|face| face.called()))
        }
        other => Err(program::unexpected_reply(&identity, "Faces", &other)),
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

/// One that is due and what it says; none where the program at the notifications role answers push that
/// there is nothing to show of it, as of one taken back meanwhile. Where that program does not answer it
/// leaves with nothing said, and the device asks.
async fn leaves(ctx: &Ctx, (change, due): (u64, Due)) -> Option<((u64, Due), Option<Says>)> {
    let says = match due {
        Due::Over { .. } => None,
        Due::Notice | Due::Ring { .. } => match query(ctx, Query::Says { change }).await {
            Ok(Reply::Says(says)) => says?.read(),
            _ => None,
        },
    };
    Some(((change, due), says))
}

async fn told(
    ctx: &Ctx,
    enrolled: &Enrolled,
    (change, due): &(u64, Due),
    says: Option<Says>,
) -> Result<Told, Error> {
    let told = enrolled.told(*change, what(ctx, due).await?);
    Ok(match says {
        Some(says) => told.saying(says),
        None => told,
    })
}

async fn wakes(
    ctx: &Ctx,
    account: u64,
    Phone {
        device, enrolled, ..
    }: &Phone,
    due: &[(u64, Due)],
    says: Vec<Option<Says>>,
) -> Result<Vec<Sent>, Error> {
    let origin = device.retired(ctx, account);
    let sealing = due.iter().zip(says).map(|(due, says)| async move {
        let letter = Letter::Told(told(ctx, enrolled, due, says).await?);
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

fn received_on_another(
    ctx: &Ctx,
    source: &str,
    account: u64,
    device: &Device,
) -> Result<Option<u64>, Error> {
    let on = RECEIVED_ON.row_of(ctx, source, &account)?;
    match on.is_some_and(|on| on != device.key) {
        true => RECEIVED.row_of(ctx, source, &account),
        false => Ok(None),
    }
}

/// What one account is sent, what becomes of its alerts by it, the ones that wait from now on, and
/// its devices whose enrollment does not read.
#[derive(Default)]
struct Addressed {
    sent: Vec<Sent>,
    mark: Option<(u64, Mark)>,
    waits: Option<Waiting>,
    unread: Vec<Retired>,
}

/// What there is of one account: what the record's next changes owe it, through which of its alerts a
/// wait ended, and what its devices said was seen, each beside its key.
#[derive(Default)]
struct News {
    due: Vec<(u64, Due)>,
    waited: Option<u64>,
    seen: Vec<(Vec<u8>, Vec<u64>)>,
}

fn changed(account: u64, before: Option<&Mark>, now: Mark) -> Option<(u64, Mark)> {
    let is_kept = now.through > 0 && before != Some(&now);
    is_kept.then_some((account, now))
}

/// Of what one batch would carry: an alert that was seen before it left stays, and one that went is
/// taken down, unless it was seen on the phone itself.
fn seen(
    ctx: &Ctx,
    source: &str,
    (account, phone): (u64, &Device),
    mark: &mut Mark,
    due: &mut Vec<(u64, Due)>,
    said: Vec<(Vec<u8>, Vec<u64>)>,
) -> Result<(), Error> {
    for (key, changes) in said {
        for added in changes {
            let strength = NOTICES.row_of(ctx, source, &(account, added))?;
            let went = strength == Some(Strength::Alert) && mark.seen(added);
            if !went {
                continue;
            }
            let before = due.len();
            due.retain(|leaves| *leaves != (added, Due::Notice));
            let leaves_now = due.len() < before;
            if !leaves_now && key != phone.key {
                due.push((added, Due::Over { added, rang: false }));
            }
        }
    }
    Ok(())
}

async fn addressed(
    ctx: &Ctx,
    followed: &Followed,
    account: u64,
    news: News,
) -> Result<Addressed, Error> {
    let source = &followed.record;
    let before = marked(ctx, followed, account).await?;
    let (first, unread) = first(ctx, account).await?;
    let Some(phone) = first else {
        let now = before.clone().map(Mark::emptied);
        return Ok(Addressed {
            mark: now.and_then(|now| changed(account, before.as_ref(), now)),
            unread,
            ..Addressed::default()
        });
    };
    let order = phone.device.registration.order;
    let mut mark = (before.clone()).unwrap_or_else(|| Mark::new(source));
    let another_received = received_on_another(ctx, source, account, &phone.device)?;
    let mut now = mark.noted(news.due, another_received);
    let its_phone = (account, &phone.device);
    seen(ctx, source, its_phone, &mut mark, &mut now, news.seen)?;
    if let Some(through) = news.waited {
        now.extend(mark.waited(through, another_received));
    }
    let mut due = due_again(ctx, source, mark.left_by_later_phones(order))?;
    due.extend(now);
    let leaving = all(due.into_iter().map(|due| leaves(ctx, due))).await;
    let (due, says): (Vec<_>, Vec<_>) = leaving.into_iter().flatten().unzip();
    match phone.has_one_before {
        true => mark.went_to(order, &due),
        false => mark.went.clear(),
    }
    let waits = mark.waits_since(before.as_ref());
    Ok(Addressed {
        sent: wakes(ctx, account, &phone, &due, says).await?,
        mark: changed(account, before.as_ref(), mark),
        waits: waits.map(|through| Waiting { account, through }),
        unread,
    })
}

pub(super) async fn send(ctx: &Ctx) -> Result<(), Error> {
    forward(ctx, Left::default()).await.map(drop)
}

pub(super) type Row = (Vec<u8>, Option<Vec<u8>>);

fn order_of((_, row): &Row) -> Option<u64> {
    let registration: Registration = abi::decode(row.as_deref()?).ok()?;
    Some(registration.order)
}

/// Every enrollment as a placement that starts to follow them is handed them: those it did not see
/// yet are taken as they are when they are written.
pub(super) async fn seeded(ctx: &Ctx, rows: Vec<(Vec<u8>, Vec<u8>)>) -> Result<(), Error> {
    let known = stood(ctx).await?.map_or(0, |place| place.enrolled);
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
    let devices = (writes.iter()).filter_map(|(key, _)| DEVICES.key_of(key).ok());
    let came = Left {
        accounts: devices.map(|(account, _)| (account, None)).collect(),
        ..Left::default()
    };
    let Some(mut place) = forward(ctx, came).await? else {
        return Ok(());
    };
    let newest = writes.iter().filter_map(order_of).max();
    place.enrolled = place.enrolled.max(newest.unwrap_or_default());
    keep(ctx, PLACE, &place).await
}

pub(super) async fn carded(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    let came = Left {
        cards: cards::moving(&writes),
        ..Left::default()
    };
    forward(ctx, came).await.map(drop)
}

pub(super) async fn said(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    let was_any_said = writes.iter().any(|(_, row)| row.is_some());
    match was_any_said {
        true => send(ctx).await,
        false => Ok(()),
    }
}

fn ended((key, row): &Row) -> Option<(u64, Option<u64>)> {
    let account = WAITED.key_of(key).ok()?;
    let through = abi::decode(row.as_deref()?).ok()?;
    Some((account, Some(through)))
}

pub(super) async fn waited(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    let came = Left {
        accounts: writes.iter().filter_map(ended).collect(),
        ..Left::default()
    };
    forward(ctx, came).await.map(drop)
}

fn is_out((_, row): &Row) -> bool {
    let handed = row.as_deref().map(abi::decode::<Handed>);
    matches!(handed, Some(Ok(handed)) if handed.stands == Stands::Out)
}

/// What became of the batch the relay had: its place is free, or it is handed again.
pub(super) async fn answered(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    match writes.iter().all(is_out) {
        true => Ok(()),
        false => send(ctx).await,
    }
}

#[cfg(test)]
mod tests;
