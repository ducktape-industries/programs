//! What a node still placed as secrets does: each value a vault of an earlier version kept in its
//! folder, or was to take, is sealed to each reader as they come to keep a key (`Moved`), and its
//! file deleted once secrets lists it (`Deleted`). With nothing left it says so, and secrets gives
//! up the slot.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::{Bound, Event, Heads};
use borsh::BorshDeserialize as _;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, invalid};
use secret_copy::At;
use secrets::{
    AccountNumber, CopyState, MovedCopy, Op, PROGRAM, PageRequest, Query, Reply, SealingKey,
    Standing, UNNUMBERED, ValueRef, WaitingValue, bound_to,
};
use sha2::{Digest, Sha256};

use hosted::{follow, land, opened, ours, passes, placement, random, remove, value};

pub struct Mover;

impl Program for Mover {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

const STORED_FOLLOWED: u32 = 0;
const HELD_FOLLOWED: u32 = 1;
const KEYS_FOLLOWED: u32 = 2;
const READERS_FOLLOWED: u32 = 3;
const DELETING_FOLLOWED: u32 = 4;

/// Copies travel in the op that moves a value: as many as come to no more than this, or one.
const COPIES_IN_AN_OP: usize = 64 * 1024;

pub fn file_of(value: &ValueRef) -> String {
    let named = (value.owner, value.name.clone());
    let kept = match value.value {
        UNNUMBERED => abi::encode(&named),
        number => abi::encode(&(named, number)),
    };
    abi::hex(&Sha256::digest(kept))
}

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest { after, limit: None }
}

async fn waiting(
    ctx: &Ctx,
    node: &[u8],
    after: Option<Vec<u8>>,
) -> Result<(Vec<WaitingValue>, Option<Vec<u8>>), Error> {
    let asked = Query::Sealed {
        node: node.to_vec(),
        page: page(after),
    };
    match ours(ctx, &asked).await? {
        Reply::Waiting(page) => Ok((page.items, page.next)),
        _ => Err(invalid("secrets answered Sealed with another reply")),
    }
}

async fn values(ctx: &Ctx, asked: Query) -> Result<(Vec<ValueRef>, Option<Vec<u8>>), Error> {
    match ours(ctx, &asked).await? {
        Reply::Values(page) => Ok((page.items, page.next)),
        _ => Err(invalid(
            "secrets answered a page of values with another reply",
        )),
    }
}

fn held_page(node: &[u8], after: Option<Vec<u8>>) -> Query {
    Query::Values {
        node: node.to_vec(),
        page: page(after),
    }
}

fn deleting_page(node: &[u8], after: Option<Vec<u8>>) -> Query {
    Query::Deleting {
        node: node.to_vec(),
        page: page(after),
    }
}

async fn kept_as(ctx: &Ctx) -> Result<String, Error> {
    match ours(ctx, &Query::KeptAs).await? {
        Reply::KeptAs(name) => Ok(name.to_string()),
        _ => Err(invalid("secrets answered KeptAs with another reply")),
    }
}

async fn standing(
    ctx: &Ctx,
    of: &ValueRef,
    after: Option<Vec<u8>>,
) -> Result<Option<Standing>, Error> {
    let asked = Query::Standing {
        owner: of.owner,
        name: of.name.clone(),
        page: page(after),
    };
    match ours(ctx, &asked).await? {
        Reply::Standing(standing) => Ok(standing),
        _ => Err(invalid("secrets answered Standing with another reply")),
    }
}

/// Those of a page of readers who keep a key and have no copy of this value, the owner after the
/// last page, since the file goes once they have theirs; none where a newer value took its place.
fn lacking(standing: &Standing, of: &ValueRef) -> Vec<AccountNumber> {
    let value = standing.value.as_ref().map(|value| value.number);
    if value != Some(of.value) {
        return Vec::new();
    }
    let is_last = standing.readers.next.is_none();
    let owner = is_last.then_some(&standing.owner);
    let readers = standing.readers.items.iter().chain(owner);
    let lack = readers.filter(|reader| reader.state == CopyState::NoCopy);
    lack.map(|reader| reader.account).collect()
}

async fn keyed(
    ctx: &Ctx,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<(AccountNumber, SealingKey)>, Error> {
    let asked = Query::Keys {
        accounts: accounts.clone(),
    };
    let Reply::Keys(keys) = ours(ctx, &asked).await? else {
        return Err(invalid("secrets answered Keys with another reply"));
    };
    let keyed = accounts.into_iter().zip(keys);
    Ok(keyed
        .filter_map(|(account, key)| Some((account, key?)))
        .collect())
}

async fn sealed_to(
    ctx: &Ctx,
    of: &ValueRef,
    plain: &[u8],
    readers: &[(AccountNumber, SealingKey)],
) -> Result<Vec<MovedCopy>, Error> {
    let network = ctx.env().chain_id.clone();
    let program = kept_as(ctx).await?;
    let mut copies = Vec::new();
    for (reader, key) in readers {
        let at = At {
            network: &network,
            program: &program,
            owner: of.owner,
            name: &of.name,
            reader: *reader,
            account_key: key.account_key,
        };
        let sealed = secret_copy::seal(&key.public, plain, &at, random(ctx).await?);
        let sealed = sealed.map_err(|refused| {
            invalid(format!(
                "the value of {} does not seal to account {reader}: {refused:?}",
                bound_to(of.owner, &of.name)
            ))
        })?;
        copies.push(MovedCopy {
            reader: *reader,
            account_key: key.account_key,
            sealed,
        });
    }
    Ok(copies)
}

/// Seals a value to those readers. One refused for good stays where it is, for its owner to put
/// anew; one refused as things stand now ends the run refused, which the host hands back.
async fn moved(
    ctx: &Ctx,
    of: &ValueRef,
    plain: &[u8],
    readers: Vec<(AccountNumber, SealingKey)>,
) -> Result<(), Error> {
    let in_an_op = (COPIES_IN_AN_OP / secret_copy::len(plain.len())).max(1);
    for readers in readers.chunks(in_an_op) {
        let moved = Op::Moved {
            owner: of.owner,
            name: of.name.clone(),
            value: of.value,
            copies: sealed_to(ctx, of, plain, readers).await?,
        };
        match land(ctx, &moved).await {
            Err(refused) if passes(&refused) => return Err(refused),
            _ => {}
        }
    }
    Ok(())
}

/// Where a vault has a value.
enum Kept {
    InItsFolder,
    SealedToIt(Vec<u8>),
}

/// The value itself; none where it has no file, or opens to nothing meant for its secret.
async fn plain(ctx: &Ctx, of: &ValueRef, kept: &Kept) -> Result<Option<Vec<u8>>, Error> {
    let sealed = match kept {
        Kept::InItsFolder => return value(ctx, &file_of(of)).await,
        Kept::SealedToIt(sealed) => sealed.clone(),
    };
    let opened = match opened(ctx, sealed).await {
        Ok(opened) => opened,
        Err(refused) if passes(&refused) => return Err(refused),
        Err(_) => return Ok(None),
    };
    let bound = Bound::try_from_slice(&opened).ok();
    let its_own = bound_to(of.owner, &of.name);
    Ok(bound.and_then(|bound| bound.value_for(&its_own)))
}

/// Brings a value to each reader who lacks it, a page at a time.
async fn brought(ctx: &Ctx, of: &ValueRef, kept: &Kept) -> Result<(), Error> {
    let mut after = None;
    loop {
        let Some(standing) = standing(ctx, of, after).await? else {
            return Ok(());
        };
        let readers = keyed(ctx, lacking(&standing, of)).await?;
        if !readers.is_empty() {
            let Some(plain) = plain(ctx, of, kept).await? else {
                let values = vec![of.clone()];
                return land(ctx, &Op::LostValues { values }).await;
            };
            moved(ctx, of, &plain, readers).await?;
        }
        after = standing.readers.next;
        if after.is_none() {
            return Ok(());
        }
    }
}

/// Brings each value to its readers, first those sealed to this node, since each is newer than the
/// file kept for its secret. One that ends refused keeps none of the others back.
async fn moved_out(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let mut ended = Ok(());
    let mut after = None;
    loop {
        let (waits, next) = waiting(ctx, me, after).await?;
        for waits in waits {
            let of = ValueRef {
                owner: waits.owner,
                name: waits.name,
                value: waits.value,
            };
            let kept = Kept::SealedToIt(waits.sealed);
            ended = ended.and(brought(ctx, &of, &kept).await);
        }
        after = next;
        if after.is_none() {
            break;
        }
    }
    loop {
        let (held, next) = values(ctx, held_page(me, after)).await?;
        for of in held {
            ended = ended.and(brought(ctx, &of, &Kept::InItsFolder).await);
        }
        after = next;
        if after.is_none() {
            return ended;
        }
    }
}

async fn said_deleted(ctx: &Ctx, me: &[u8], values: Vec<ValueRef>) -> Result<(), Error> {
    let node = me.to_vec();
    land(ctx, &Op::Deleted { node, values }).await
}

async fn deleted(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let mut after = None;
    loop {
        let (values, next) = values(ctx, deleting_page(me, after)).await?;
        for value in &values {
            remove(ctx, &file_of(value)).await?;
        }
        if !values.is_empty() {
            said_deleted(ctx, me, values).await?;
        }
        after = next;
        if after.is_none() {
            return Ok(());
        }
    }
}

async fn has_nothing(ctx: &Ctx, me: &[u8]) -> Result<bool, Error> {
    let (waits, _) = waiting(ctx, me, None).await?;
    let (held, _) = values(ctx, held_page(me, None)).await?;
    let (deleting, _) = values(ctx, deleting_page(me, None)).await?;
    Ok(waits.is_empty() & held.is_empty() & deleting.is_empty())
}

async fn placed(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    if has_nothing(ctx, me).await? {
        return said_deleted(ctx, me, Vec::new()).await;
    }
    follow(ctx, STORED_FOLLOWED, secrets::stored_for_of(me)).await?;
    follow(ctx, HELD_FOLLOWED, secrets::held_by_of(me)).await?;
    follow(ctx, KEYS_FOLLOWED, secrets::keys_all()).await?;
    follow(ctx, READERS_FOLLOWED, secrets::readers_all()).await?;
    follow(ctx, DELETING_FOLLOWED, secrets::deleting_of(me)).await
}

impl Placed for Mover {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for Mover {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let me = placement(&ctx).await?.node;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => placed(&ctx, &me).await,
            Event::Seeded { id, .. } | Event::Changed { id, .. } | Event::Unanswered { id, .. } => {
                match id {
                    STORED_FOLLOWED | HELD_FOLLOWED | KEYS_FOLLOWED | READERS_FOLLOWED => {
                        moved_out(&ctx, &me).await
                    }
                    DELETING_FOLLOWED => deleted(&ctx, &me).await,
                    _ => Ok(()),
                }
            }
            Event::Head { .. } | Event::Lane { .. } | Event::Cut { .. } => Ok(()),
        }
    }
}
