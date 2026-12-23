//! The files device a company's node places as files: it publishes its device entry and KeyPackages
//! as it is placed and as the rows they stand in change, and each search a reader opens on files'
//! search lane it answers on that stream with a sealed page of hits, or Failed with why.
mod hosted;
#[cfg(test)]
mod tests;

use abi::BLOCK_BYTES;
use abi::Scheme;
use abi::role::halo::{Arrived, Event, FollowAsk, Heads, LANE, LaneAsk, StreamId};
use error::Error;
use files_contract::Layout;
use files_sealed::asking::{self, Answer, Asking, HITS, PURPOSE, QUERY, Request, Sealed};
use files_sealed::{Slot, index, opened, readers, state};
use identity_contract::Account;
use identity_contract::tables::{DEVICES, OF_KEY};
use mls_groups::DEVICE_KEY_PACKAGES;
use program::kernel::error_from;
use program::view_sign::{VIEW_SIGN, statement};
use program::{
    Awaiting, Ctx, Placed, Program, QueryCtx, invalid, not_found, unauthorized, wrong_state,
};

pub use hosted::{Node, secret_name};

const REGISTERED: u32 = 0;
const OFFERED: u32 = 1;

pub struct FilesHalo;

impl Program for FilesHalo {
    const NAME: &'static str = files_contract::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

async fn account(node: &Node, key: &[u8]) -> Result<Option<u64>, Error> {
    let asked = identity_contract::ask::OfKey { key: key.to_vec() };
    mls_view::Device::query(node, asked).await
}

async fn own_account(node: &Node) -> Result<u64, Error> {
    account(node, &node.key).await?.ok_or_else(|| {
        not_found(format!(
            "node {} acts as no account: its files device is that account's",
            abi::hex(&node.key)
        ))
    })
}

fn unsigned() -> Error {
    unauthorized("this search is not signed by a key that acts as an account")
}

pub fn signer(
    node: &[u8],
    request: &Request,
    acting: Option<(u64, Account)>,
    verify: impl FnOnce(Scheme, Vec<u8>, Vec<u8>) -> Result<bool, Error>,
) -> Result<u64, Error> {
    let (number, held) = acting.ok_or_else(unsigned)?;
    let key = (held.keys().iter())
        .find(|held| held.key == request.key)
        .ok_or_else(unsigned)?;
    let message = asking::signed(node, &request.folder, &request.to, &request.query)?;
    let statement = statement(files_contract::PROGRAM, PURPOSE, &message);
    match verify(key.scheme, statement, request.signature.clone())? {
        true => Ok(number),
        false => Err(unsigned()),
    }
}

pub fn reading(asker: u64, readers: &[u64], folder: &str) -> Result<(), Error> {
    match readers.contains(&asker) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {asker} does not read {folder}"
        ))),
    }
}

async fn acting(node: &Node, key: &[u8]) -> Result<Option<(u64, Account)>, Error> {
    let Some(number) = account(node, key).await? else {
        return Ok(None);
    };
    let held = mls_view::Device::query(node, identity_contract::ask::Get { number }).await?;
    Ok(held.map(|held| (number, held)))
}

async fn searched(
    node: &Node,
    slot: &Slot<Node>,
    me: u64,
    request: &Request,
) -> Result<Sealed, Error> {
    let acting = acting(node, &request.key).await?;
    let verify = |scheme, statement, signature| {
        node.ctx
            .verify(scheme, request.key.clone(), VIEW_SIGN, statement, signature)
    };
    let asker = signer(&node.key, request, acting, verify)?;
    let folder = request.folder.as_str();
    reading(asker, &readers(node, folder).await?, folder)?;
    let sealed = state(node, folder).await?;
    let Some(sealed) = sealed.filter(|sealed| sealed.folder == folder) else {
        return Err(not_found(format!("{folder} is no sealed folder")));
    };
    if sealed.sealed.layout != Layout::Company {
        return Err(invalid(format!(
            "{folder} is no company folder: its readers search it on their own devices"
        )));
    }
    let held = mls_view::ready(node, slot, me).await?;
    let secret = held.kept.agreement.secret;
    let asking: Asking = asking::opened(&secret, QUERY, folder, asker, &request.query)?;
    let Some(opened) = opened(node, &held, &sealed).await? else {
        return Err(wrong_state(format!(
            "this node holds no leaf of {folder} yet: a reader's device adds it at its next commit"
        )));
    };
    let mut kept = index::load(node, &held, folder).await?;
    if kept.bring_up(node, &opened).await? {
        index::keep(node, &held, folder, &kept).await?;
    }
    let hits = kept.find(&asking.text);
    let found = asking::page(hits, asking.after.as_deref(), asking.limit);
    asking::sealed(&request.to, HITS, folder, asker, &found)
}

pub fn following(key: &[u8]) -> [FollowAsk; 2] {
    let key = key.to_vec();
    let registered = FollowAsk {
        id: REGISTERED,
        program: identity_contract::PROGRAM.to_owned(),
        prefixes: vec![OF_KEY.key(&key), DEVICES.key(&key)],
    };
    let offered = FollowAsk {
        id: OFFERED,
        program: files_contract::PROGRAM.to_owned(),
        prefixes: vec![DEVICE_KEY_PACKAGES.key(&key)],
    };
    [registered, offered]
}

async fn followed(node: &Node) -> Result<(), Error> {
    for ask in following(&node.key) {
        halo_queue::placed_follow(&node.ctx, &ask).await?;
    }
    Ok(())
}

async fn published(node: &Node) -> Result<(), Error> {
    node.hold().await?;
    let slot = Slot::<Node>::default();
    let Some(me) = account(node, &node.key).await? else {
        return Ok(());
    };
    if !mls_view::is_live(node, &slot, me, &node.key).await? {
        mls_view::publish(node, &slot, me, &node.key).await?;
    }
    Ok(())
}

async fn lane(node: &Node, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    node.ctx.call_raw(LANE, abi::encode(ask)).await
}

pub fn past_a_block(read: usize) -> Result<(), Error> {
    match read > BLOCK_BYTES {
        true => Err(invalid(format!(
            "a files search past {BLOCK_BYTES} bytes is past a block's"
        ))),
        false => Ok(()),
    }
}

async fn read(node: &Node, stream: StreamId) -> Result<Vec<u8>, Error> {
    let mut whole = Vec::new();
    loop {
        let bytes = lane(node, &LaneAsk::Read { stream }).await?;
        if bytes.is_empty() {
            return Ok(whole);
        }
        whole.extend(bytes);
        past_a_block(whole.len())?;
    }
}

pub fn answer(searched: Result<Sealed, Error>) -> Answer {
    match searched {
        Ok(hits) => Answer::Hits(hits),
        Err(why) => Answer::Failed(why.message),
    }
}

async fn answered(node: &Node, stream: StreamId) -> Result<Sealed, Error> {
    let asked = read(node, stream).await?;
    let request = abi::decode::<Request>(&asked)
        .map_err(error_from)
        .map_err(|why| invalid(format!("this is no files search: {}", why.message)))?;
    node.hold().await?;
    let me = own_account(node).await?;
    searched(node, &Slot::default(), me, &request).await
}

async fn search(node: &Node, stream: StreamId) -> Result<(), Error> {
    let bytes = abi::encode(&answer(answered(node, stream).await));
    lane(node, &LaneAsk::Write { stream, bytes }).await?;
    lane(node, &LaneAsk::Finish { stream }).await.map(drop)
}

impl Placed for FilesHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for FilesHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = hosted::placement(&ctx).await?;
        let node = Node {
            ctx,
            key: placement.node,
        };
        match event {
            Event::Placed { .. } => {
                let opens = &files_contract::Op::OpenLanes;
                let opened = halo_contract::placed_opens(&node.ctx, &[asking::LANE], opens).await;
                opened.and(followed(&node).await)
            }
            Event::Unfinished { .. } => followed(&node).await,
            Event::Seeded { .. } | Event::Changed { .. } | Event::Unanswered { .. } => {
                published(&node).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == asking::LANE => search(&node, stream).await,
            Event::Head { .. } | Event::Lane { .. } | Event::Cut { .. } => Ok(()),
        }
    }
}
