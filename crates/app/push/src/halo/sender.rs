//! The sender: it follows the notices record and wakes the first device of each account it is to,
//! one page of the record to a batch. One write keeps its place in the record, the batch the relay
//! has not answered and what becomes of each account's alerts by it; the same batch is handed, under
//! its number, before the next is built.
mod older;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use abi::role::halo::{FOLLOW, FollowAsk, HOLD, MAX_PAGE, SecretAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::{Query as Identity, Reply as Answer};
use notifications_contract::tables::{CHANGES, ENDS, NOTICES, RECEIVED, RECEIVED_ON, SEQ};
use notifications_contract::{Actor, ROLE, Strength};
use program::{Ctx, Error, ProgramId, Range, all, wrong_state};
use programs_contract::tables::ROLES;
use push_contract::{
    Authority, Enrolled, Enrollment, Letter, PURPOSE, Routed, Saw, Says, SeenAt, Signed, Told,
    Waiting, Wake, What,
};
use store::PageRequest;

use super::hosted::{asked, decode, keep, kept, kept_bytes, land, node, offered, query, secret};
use super::mark::Mark;
use super::stream::{Due, Noted, Page};
use crate::batch::Batch;
use crate::cards::MOVED;
use crate::devices::{DEVICES, Device, Registration, Retired};
use crate::seen::{SEEN, Said, WAITED};
use crate::{Op, Query, Reply};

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

pub(super) type Sent = (Retired, Wake);

/// Where the sender stands: in which program's record, through which change, through which
/// enrollment, how many batches it built, the last of them until the relay answers it, and what that
/// one makes of each account's alerts, until that is kept under the account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(super) struct Place {
    record: ProgramId,
    pub(super) through: u64,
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
pub(super) async fn placed(ctx: &Ctx) -> Result<Place, Error> {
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
    for (id, table) in [
        (ENROLLED, DEVICES.prefix()),
        (CARDED, MOVED.prefix()),
        (SAW, SEEN.prefix()),
        (OVERDUE, WAITED.prefix()),
    ] {
        follow_rows(ctx, id, push, table.as_bytes().to_vec()).await?;
    }
    let role = ROLES.key(&ROLE.to_owned());
    follow_rows(ctx, SEATED, programs_contract::PROGRAM, role).await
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

/// None too where the program at the notifications role does not answer push: the device asks it then.
async fn says(ctx: &Ctx, change: u64) -> Option<Says> {
    match query(ctx, Query::Says { change }).await {
        Ok(Reply::Says(says)) => says?.read(),
        _ => None,
    }
}

async fn told(ctx: &Ctx, enrolled: &Enrolled, change: u64, due: &Due) -> Result<Told, Error> {
    let told = Told::new(enrolled.holder.clone(), change, what(ctx, due).await?);
    let says = match due {
        Due::Notice | Due::Ring { .. } => says(ctx, change).await,
        Due::Over { .. } => None,
    };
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
) -> Result<Vec<Sent>, Error> {
    let origin = device.retired(ctx, account);
    let sealing = due.iter().map(|(change, due)| async move {
        let letter = Letter::Told(told(ctx, enrolled, *change, due).await?);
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
pub(super) struct Addressed {
    pub(super) sent: Vec<Sent>,
    pub(super) mark: Option<(u64, Mark)>,
    pub(super) waits: Option<Waiting>,
    pub(super) unread: Vec<Retired>,
}

fn changed(account: u64, before: Option<&Mark>, now: Mark) -> Option<(u64, Mark)> {
    let is_kept = now.through > 0 && before != Some(&now);
    is_kept.then_some((account, now))
}

async fn addressed(
    ctx: &Ctx,
    followed: &Followed,
    account: u64,
    fresh: Vec<(u64, Due)>,
    waited_through: Option<u64>,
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
    let mut now = mark.noted(fresh, another_received);
    if let Some(through) = waited_through {
        now.extend(mark.waited(through, another_received));
    }
    let mut due = due_again(ctx, source, mark.left_by_later_phones(order))?;
    due.extend(now);
    match phone.has_one_before {
        true => mark.went_to(order, &due),
        false => mark.went.clear(),
    }
    let waits = mark.waits_since(before.as_ref());
    Ok(Addressed {
        sent: wakes(ctx, account, &phone, &due).await?,
        mark: changed(account, before.as_ref(), mark),
        waits: waits.map(|through| Waiting { account, through }),
        unread,
    })
}

async fn waited_out(
    ctx: &Ctx,
    followed: &Followed,
    Waiting { account, through }: Waiting,
) -> Result<Addressed, Error> {
    let mark = marked(ctx, followed, account).await?;
    match mark.is_some_and(|mark| !mark.waiting.is_empty()) {
        true => addressed(ctx, followed, account, Vec::new(), Some(through)).await,
        false => Ok(Addressed::default()),
    }
}

async fn seen_on(
    ctx: &Ctx,
    followed: &Followed,
    account: u64,
    key: &[u8],
    changes: Vec<u64>,
) -> Result<Addressed, Error> {
    let source = &followed.record;
    let Some(before) = marked(ctx, followed, account).await? else {
        return Ok(Addressed::default());
    };
    let mut mark = before.clone();
    let mut over = Vec::new();
    for added in changes {
        let is_an_alert = NOTICES.row_of(ctx, source, &(account, added))? == Some(Strength::Alert);
        let went = is_an_alert && mark.seen(added);
        if went {
            over.push((added, Due::Over { added, rang: false }));
        }
    }
    let mark = changed(account, Some(&before), mark);
    if over.is_empty() {
        return Ok(Addressed {
            mark,
            ..Addressed::default()
        });
    }
    let (first, unread) = first(ctx, account).await?;
    let sent = match first.filter(|phone| phone.device.key != key) {
        Some(phone) => wakes(ctx, account, &phone, &over).await?,
        None => Vec::new(),
    };
    Ok(Addressed {
        sent,
        mark,
        unread,
        ..Addressed::default()
    })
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
        place.unanswered = Some(Built {
            signed: Signed { header, signature },
            body,
            wakes,
        });
    }
    keep(ctx, PLACE, place).await
}

/// The unanswered batch handed over, unless the route it was built for is gone: then no one takes it.
/// What it made of each account's alerts is kept under the account behind it, so the batch waits for
/// no write but the one that holds it.
pub(super) async fn hand(
    ctx: &Ctx,
    route: &Routed,
    grant: &Authority,
    place: &mut Place,
) -> Result<(), Error> {
    let Some(built) = place.unanswered.take() else {
        return mark(ctx, place).await;
    };
    let header = &built.signed.header;
    let for_this_route = header.destination == route.relay.key && header.path == grant.path;
    if for_this_route {
        let op = Op::SendBatch {
            signed: built.signed,
            body: built.body,
            wakes: built.wakes,
        };
        say(ctx, &op).await?;
    }
    match place.marks.is_empty() {
        true => keep(ctx, PLACE, place).await,
        false => mark(ctx, place).await,
    }
}

async fn say(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let push = &ctx.env().program;
    land(ctx, push, abi::encode(op)).await.map(drop)
}

/// The sender in one run: where it stands, and by what it sends.
struct Sender {
    place: Place,
    followed: Followed,
    route: Routed,
    grant: Authority,
}

impl Sender {
    async fn caught_up(ctx: &Ctx) -> Result<Option<Self>, Error> {
        ctx.call_raw(HOLD, []).await?;
        let mut place = placed(ctx).await?;
        let through = head(ctx, &place.record)?;
        let Some((route, grant)) = sending(ctx).await? else {
            place.through = through;
            passed_on(ctx, &place).await?;
            return Ok(None);
        };
        hand(ctx, &route, &grant, &mut place).await?;
        let mut sender = Self {
            followed: followed(ctx, &place).await?,
            place,
            route,
            grant,
        };
        while sender.place.through < through {
            let after = sender.place.through;
            let source = &sender.followed.record;
            let page = Page::after(after, noted_after(ctx, source, after, through)?)?;
            let requests = (page.recipients.into_iter())
                .map(|(account, due)| addressed(ctx, &sender.followed, account, due, None));
            let addressed = all(requests).await.into_iter().collect::<Result<_, _>>()?;
            sender.serve(ctx, page.through, addressed).await?;
        }
        sender.take_in_what_was_seen(ctx).await?;
        Ok(Some(sender))
    }

    async fn take_in_what_was_seen(&mut self, ctx: &Ctx) -> Result<(), Error> {
        let push = ctx.env().program.clone();
        let through = self.place.through;
        let said = SEEN.rows_of(ctx, &push, Range::prefix(SEEN.prefix()))?;
        for page in said.chunks(MAX_PAGE as usize) {
            let mut seen = Vec::new();
            for ((account, order), Said { key, sealed }) in page {
                let opened = opened(ctx, sealed).await?.unwrap_or_default();
                let saw = Saw::of(&opened);
                let taken = seen_on(ctx, &self.followed, *account, key, saw).await?;
                self.serve(ctx, through, vec![taken]).await?;
                seen.push(SeenAt {
                    account: *account,
                    order: *order,
                });
            }
            say(ctx, &Op::DropSeen { seen }).await?;
        }
        Ok(())
    }

    async fn serve(
        &mut self,
        ctx: &Ctx,
        through: u64,
        mut addressed: Vec<Addressed>,
    ) -> Result<(), Error> {
        let waits: Vec<Waiting> = addressed.iter().filter_map(|one| one.waits).collect();
        let devices: Vec<Retired> = (addressed.iter_mut())
            .flat_map(|one| std::mem::take(&mut one.unread))
            .collect();
        if !waits.is_empty() {
            say(ctx, &Op::Wait { waits }).await?;
        }
        let Self {
            place,
            route,
            grant,
            ..
        } = self;
        build(ctx, route, grant, place, through, addressed).await?;
        hand(ctx, route, grant, place).await?;
        match devices.is_empty() {
            true => Ok(()),
            false => say(ctx, &Op::DropDevices { devices }).await,
        }
    }
}

pub(super) async fn send(ctx: &Ctx) -> Result<(), Error> {
    Sender::caught_up(ctx).await.map(drop)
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
    let Some(mut sender) = Sender::caught_up(ctx).await? else {
        return Ok(());
    };
    let through = sender.place.through;
    let accounts: BTreeSet<u64> = writes
        .iter()
        .filter_map(|(key, _)| DEVICES.key_of(key).ok())
        .map(|(account, _)| account)
        .collect();
    for account in accounts {
        let owed = addressed(ctx, &sender.followed, account, Vec::new(), None).await?;
        sender.serve(ctx, through, vec![owed]).await?;
    }
    let newest = writes.iter().filter_map(order_of).max();
    let place = &mut sender.place;
    place.enrolled = place.enrolled.max(newest.unwrap_or_default());
    keep(ctx, PLACE, place).await
}

pub(super) async fn seen(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    let was_any_said = writes.iter().any(|(_, row)| row.is_some());
    match was_any_said {
        true => send(ctx).await,
        false => Ok(()),
    }
}

fn ended((key, row): &Row) -> Option<Waiting> {
    let account = WAITED.key_of(key).ok()?;
    let through = abi::decode(row.as_deref()?).ok()?;
    Some(Waiting { account, through })
}

pub(super) async fn waited(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    let Some(mut sender) = Sender::caught_up(ctx).await? else {
        return Ok(());
    };
    let through = sender.place.through;
    let ended: Vec<Waiting> = writes.iter().filter_map(ended).collect();
    for page in ended.chunks(MAX_PAGE as usize) {
        let requests = (page.iter()).map(|wait| waited_out(ctx, &sender.followed, *wait));
        let addressed = all(requests).await.into_iter().collect::<Result<_, _>>()?;
        sender.serve(ctx, through, addressed).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
