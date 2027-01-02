//! The archive an account's devices keep of each epoch of a room they enter: written on the device
//! as the epoch is entered, before anything is heard in it, sent under the device group's archive
//! key, let go once the chain has it, and opened by a later device of the account.
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::ops::RangeInclusive;

use conversations_contract::{ArchiveRow, MlsRow, Resource, place_at};
use devices_sealed::{Archives, KEY, archive_key, open, seal};
use error::Error;
use futures::future::join_all;
use mls_keys::{Ending, Keys, Store};
use mls_member::{Heard, Past, form};
use mls_view::{Program, fault, refused};

use crate::across::{Kept, kept_as, label};
use crate::{Client, Held, PAGE, Sealed, Sent, named_generation, shared_state, stored};

const PENDING: &str = "mls/archives";
const SENDING: &str = "mls/archives/sending";

type Pending = Vec<(String, u64)>;

fn item(named: &str, epoch: u64) -> String {
    format!("mls/archive/{epoch}/{named}")
}

fn kept_mark(named: &str) -> String {
    format!("archived/{named}")
}

pub fn row_label(resource: &Resource, room: u64, account: u64, epoch: u64) -> String {
    label(&resource.key(), room, account, epoch)
}

fn label_of(kept: &Kept, account: u64, epoch: u64) -> String {
    label(&kept.key(), kept.generation, account, epoch)
}

async fn pending<H: Store>(host: &H) -> Result<Pending, Error> {
    let kept = host.kept(PENDING).await?;
    let read = kept.map(|bytes| borsh::from_slice(&bytes).map_err(fault));
    Ok(read.transpose()?.unwrap_or_default())
}

async fn keep_pending<H: Store>(host: &H, pending: &Pending) -> Result<(), Error> {
    host.keep(PENDING, borsh::to_vec(pending).map_err(fault)?)
        .await
}

pub(crate) async fn keep<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
) -> Result<(), Error> {
    let keys = held.keys(host);
    let Some(epoch) = keys.epoch(named.to_owned()).await? else {
        return Ok(());
    };
    let mark = kept_mark(named);
    if keys.cursor(mark.clone()).await? > epoch {
        return Ok(());
    }
    let label = item(named, epoch);
    let snapshot = keys.snapshot(named.to_owned()).await?;
    let sealed = keys.seal(label.clone(), snapshot).await?;
    host.keep(&label, sealed).await?;
    let mut waiting = pending(host).await?;
    let row = (named.to_owned(), epoch);
    if !waiting.contains(&row) {
        waiting.push(row);
        keep_pending(host, &waiting).await?;
    }
    keys.read_to(mark, epoch + 1).await
}

async fn kept_here<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let label = item(named, epoch);
    match host.kept(&label).await? {
        Some(sealed) => held.keys(host).open(label, sealed).await,
        None => Ok(None),
    }
}

async fn let_go<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    epoch: u64,
) -> Result<(), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let gone = async {
        let mut waiting = pending(host).await?;
        waiting.retain(|(at, of)| at != named || *of != epoch);
        keep_pending(host, &waiting).await?;
        host.remove(&item(named, epoch)).await
    }
    .await;
    turn.end().await?;
    gone
}

pub async fn send_archives<C: Client>(host: &C::Host, held: &Held<C>) {
    let _sending = held.local.sending.lock().await;
    if let Err(fault) = send(host, held).await {
        host.log(&format!(
            "archive: the epochs kept here are not sent: {fault:?}"
        ));
    }
}

async fn send<C: Client>(host: &C::Host, held: &Held<C>) -> Result<(), Error> {
    if pending(host).await?.is_empty() {
        return Ok(());
    }
    let Some((devices, generation)) = held.local.shared.standing() else {
        return Ok(());
    };
    let _turn = match host.shares_turns().await {
        true => Some(host.turn(SENDING).await?),
        false => None,
    };
    let waiting = pending(host).await?;
    let Some(under) = under(host, held, &devices, generation).await? else {
        return Ok(());
    };
    let sends = (waiting.iter()).map(|(named, epoch)| send_one(host, held, &under, named, *epoch));
    join_all(sends).await.into_iter().collect()
}

/// What an archive is sealed with: the archive key of the account's device group, and where that
/// group stood as it was read.
struct Under {
    generation: u64,
    epoch: u64,
    key: [u8; KEY],
}

/// None on a device that holds no state of the group.
async fn under<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<Option<Under>, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let read = async {
        let Some(epoch) = keys.epoch(devices.to_owned()).await? else {
            return Ok(None);
        };
        let key = archive_key(&keys, devices).await?;
        Ok::<_, Error>(Some(Under {
            generation,
            epoch,
            key,
        }))
    }
    .await;
    turn.end().await?;
    read
}

async fn send_one<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    under: &Under,
    named: &str,
    epoch: u64,
) -> Result<(), Error> {
    match is_over(host, held, under, named, epoch).await? {
        true => let_go(host, held, named, epoch).await,
        false => Ok(()),
    }
}

/// Sends one, and answers whether it is never sent again: the chain has it, or takes it never.
async fn is_over<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    under: &Under,
    named: &str,
    epoch: u64,
) -> Result<bool, Error> {
    let Some(snapshot) = kept_here(host, held, named, epoch).await? else {
        host.log(&format!(
            "archive: {named} at epoch {epoch} does not open under this device's own key"
        ));
        return Ok(true);
    };
    let kept = kept_as::<C>(named);
    let row = label_of(&kept, held.account, epoch);
    let sealed = seal(&under.key, &row, &form::write(&snapshot))?;
    let op = kept.archive(epoch, (under.generation, under.epoch), sealed);
    let refusal = match C::submit(host, op).await {
        Sent::Taken => return Ok(true),
        Sent::Unknown(_) => return Ok(false),
        Sent::Refused(refusal) => refusal,
    };
    let never = never_takes(host, held, named).await?;
    host.log(&format!(
        "archive: {named} at epoch {epoch} is refused, {}: {refusal:?}",
        match never {
            true => "and let go, as the account has no leaf in that group",
            false => "and kept to send again",
        }
    ));
    Ok(never)
}

async fn never_takes<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
) -> Result<bool, Error> {
    let group = <Sealed<C> as Program>::group(host, named).await?;
    let leaves = group.map(|group| group.leaves).unwrap_or_default();
    Ok(!leaves
        .iter()
        .flatten()
        .any(|leaf| leaf.account == held.account))
}

async fn opened<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    named: &str,
    row: &ArchiveRow,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(key) = archives
        .key_at::<Sealed<C>>(host, held, row.generation, row.devices_epoch)
        .await?
    else {
        return Ok(None);
    };
    let kept = kept_as::<C>(named);
    let stored = stored::<C>(host, held).await?;
    let opened = (stored.every_program(&kept.resource.program)).find_map(|program| {
        let sealed_as = label_of(&kept.of_program(program), held.account, row.epoch);
        open(&key, &sealed_as, &row.sealed)
    });
    let Some(snapshot) = opened else {
        host.log(&format!(
            "archive: the row of {named} at epoch {} does not open",
            row.epoch
        ));
        return Ok(None);
    };
    form::read(&snapshot)
        .map(|content| Some(content.to_vec()))
        .map_err(refused)
}

async fn rows<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<ArchiveRow>, Error> {
    let kept = kept_as::<C>(named);
    kept.archived(host, held.account, from, limit).await
}

pub(crate) async fn adopt<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    to: u64,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let from = (keys.epoch(named.to_owned()).await?).map_or(0, |mine| mine + 1);
    let Some(row) = newest_row(host, held, named, from, to).await? else {
        return Ok(false);
    };
    let Some(snapshot) = opened(host, held, &mut Archives::default(), named, &row).await? else {
        return Ok(false);
    };
    keys.adopt(named.to_owned(), snapshot).await?;
    Ok(true)
}

async fn newest_row<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    from: u64,
    to: u64,
) -> Result<Option<ArchiveRow>, Error> {
    let mut newest = None;
    let mut at = from;
    while at <= to {
        let page = rows(host, held, named, at, PAGE).await?;
        let Some(last) = page.last().map(|row| row.epoch) else {
            break;
        };
        newest = page
            .into_iter()
            .rev()
            .find(|row| row.epoch <= to)
            .or(newest);
        at = last + 1;
    }
    Ok(newest)
}

/// The archive rows of one group that one reading has asked for.
#[derive(Default)]
struct Read {
    /// The last epoch the reading opens a post of.
    last: u64,
    /// The epochs `rows` answers for.
    answers: Option<RangeInclusive<u64>>,
    rows: Vec<ArchiveRow>,
}

impl Read {
    /// The row at `epoch`. One question takes every row from there to `last`, a page at most.
    async fn at<C: Client>(
        &mut self,
        host: &C::Host,
        held: &Held<C>,
        named: &str,
        epoch: u64,
    ) -> Result<Option<&ArchiveRow>, Error> {
        if !(self.answers.as_ref()).is_some_and(|answers| answers.contains(&epoch)) {
            let through = self.last.saturating_sub(epoch).saturating_add(1);
            let limit = u32::try_from(through).map_or(PAGE, |through| through.min(PAGE));
            self.rows = rows(host, held, named, epoch, limit).await?;
            let full = self.rows.len() == limit as usize;
            let cut = self.rows.last().filter(|_| full).map(|row| row.epoch);
            self.answers = Some(epoch..=cut.unwrap_or(u64::MAX));
        }
        Ok(self.rows.iter().find(|row| row.epoch == epoch))
    }
}

/// One reading of posts on one device: what it reads of the archive serves every post it opens.
#[derive(Default)]
pub struct History {
    archives: Archives,
    reads: BTreeMap<String, Read>,
    pasts: BTreeMap<(String, u64), Option<Past>>,
}

impl History {
    /// A reading of these posts, each with the place it stands at.
    pub(crate) fn of<'a>(posts: impl Iterator<Item = (String, &'a MlsRow)>) -> Self {
        let mut history = History::default();
        for (place, row) in posts {
            let named = place_at(&place, named_generation(row));
            let last = &mut history.reads.entry(named).or_default().last;
            *last = (*last).max(row.epoch);
        }
        history
    }

    pub async fn open<C: Client>(
        &mut self,
        host: &C::Host,
        held: &Held<C>,
        place: &str,
        row: &MlsRow,
    ) -> Result<Option<(Vec<u8>, Vec<u8>)>, Error> {
        let named = place_at(place, named_generation(row));
        let past = match self.pasts.entry((named.clone(), row.epoch)) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let read = self.reads.entry(named.clone()).or_default();
                slot.insert(
                    past::<C>(host, held, &mut self.archives, read, &named, row.epoch).await?,
                )
            }
        };
        let Some(past) = past else {
            return Ok(None);
        };
        match past.hear(&row.message).map_err(refused)? {
            Heard::Said(plain, sender) => Ok(Some((plain, sender))),
            Heard::Moved | Heard::Removed => Ok(None),
        }
    }
}

async fn state_at<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    read: &mut Read,
    named: &str,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let kept = kept_here(host, held, named, epoch).await?;
    if kept.is_some() {
        return Ok(kept);
    }
    match read.at::<C>(host, held, named, epoch).await? {
        Some(row) => opened(host, held, archives, named, row).await,
        None => Ok(None),
    }
}

async fn past<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    archives: &mut Archives,
    read: &mut Read,
    named: &str,
    epoch: u64,
) -> Result<Option<Past>, Error> {
    let Some(snapshot) = state_at(host, held, archives, read, named, epoch).await? else {
        return Ok(None);
    };
    let mut past = Past::open(&snapshot).map_err(refused)?;
    let Some(emulation) = past.binding() else {
        return Ok(Some(past));
    };
    if let Some(state) = shared_state::<C>(host, held, archives, &emulation).await? {
        past.hold_share(&emulation, &state).map_err(refused)?;
    }
    Ok(Some(past))
}
