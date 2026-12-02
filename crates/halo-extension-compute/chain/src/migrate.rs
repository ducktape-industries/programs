//! Recodes what compute kept before a want named labels alone and an offer the machine's facts
//! alone; deleted once the networks it runs on have run it.
use ::program::kernel::error_from;
use ::program::{Error, ExecCtx, Range};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Map, Shrunk};

use crate::{Migrating, OFFERS, Offer, OwnersOffer, Run, Want};

#[derive(BorshSerialize, BorshDeserialize)]
struct OldOffer {
    labels: Vec<String>,
    reserved: bool,
    read: Vec<String>,
    toolchains: Vec<(String, String)>,
    connect: Option<Vec<u16>>,
    cache_bound: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldOwnersOffer {
    owner: AccountNumber,
    offer: OldOffer,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldWant {
    labels: Vec<String>,
    owners: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldRun {
    account: AccountNumber,
    body: Vec<u8>,
    want: OldWant,
    every: u64,
    keep: String,
}

const OLD_OFFERS: Map<Vec<u8>, OldOwnersOffer> = Map::new("offered/");
const OFFERED_NODES: Map<Vec<u8>, Shrunk<AccountNumber>> = Map::new("offered/");

pub(crate) fn migrate(
    ctx: &ExecCtx,
    rows: Migrating,
    limit: u32,
    trusted: &[String],
) -> Result<Option<Migrating>, Error> {
    match rows {
        Migrating::Offers { after } => offers(ctx, after, limit),
        Migrating::Runs { after } => {
            let next = halo_queue::recode_asks(ctx, after, limit, |ask| recoded(ask, trusted))?;
            Ok(next.map(|after| Migrating::Runs { after: Some(after) }))
        }
    }
}

fn offers(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Option<Migrating>, Error> {
    let size = u64::from(limit.max(1));
    let mut range = Range::prefix(OFFERED_NODES.prefix());
    if let Some(after) = &after {
        range = range.after(OFFERED_NODES.key(after));
    }
    let nodes = OFFERED_NODES.scan(ctx, range.limit(size))?;
    let every_offer_read = (nodes.len() as u64) < size;
    let last = nodes.last().map(|(node, _)| node.clone());
    for (node, _) in nodes {
        if OFFERS.get(ctx, &node).is_ok() {
            continue;
        }
        let Some(old) = OLD_OFFERS.get(ctx, &node)? else {
            continue;
        };
        let offer = Offer {
            read: old.offer.read,
            toolchains: old.offer.toolchains,
            connect: old.offer.connect,
            cache_bound: old.offer.cache_bound,
        };
        let owner = old.owner;
        OFFERS.put(ctx, &node, &OwnersOffer { owner, offer });
    }
    let next = match (every_offer_read, last) {
        (false, Some(after)) => Migrating::Offers { after: Some(after) },
        _ => Migrating::Runs { after: None },
    };
    Ok(Some(next))
}

fn recoded(ask: &[u8], trusted: &[String]) -> Result<Option<Vec<u8>>, Error> {
    if abi::decode::<Run>(ask).is_ok() {
        return Ok(None);
    }
    let old: OldRun = abi::decode(ask).map_err(error_from)?;
    let mut labels = old.want.labels;
    let named_owners = old.want.owners.is_some();
    if named_owners {
        for label in trusted {
            if !labels.contains(label) {
                labels.push(label.clone());
            }
        }
    }
    let run = Run {
        account: old.account,
        body: old.body,
        want: Want { labels },
        every: old.every,
        keep: old.keep,
    };
    Ok(Some(abi::encode(&run)))
}
