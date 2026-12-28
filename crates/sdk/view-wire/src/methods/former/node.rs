//! The eight methods that each read one thing the connected node tells, which `chain.ask` took over
//! ([`Tells`]). Their shapes stay as the last view that asked by them reads them; the present ones are
//! the node's own (`node_wire::tells`) and may grow.
use abi::BlobId;
use abi::open::{self, Open};
use borsh::{BorshDeserialize, BorshSerialize};
use node_wire::tells;
use serde::{Deserialize, Serialize};

use super::{
    Ask, ChainCatalog, ChainCore, ChainCoreSource, ChainNetwork, ChainPacked, ChainSlowBlocks,
    ChainStorage, ChainTraffic, Read, Told, Turned, Written, turned_before,
};
use super::{catalog, slow_blocks};
use crate::methods::{Tells, encode};

/// Every member of the epoch as the connected node sees it, in key order: `signed` is the newest
/// block that node applied that the member voted for.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct NetworkStatus {
    pub height: u64,
    pub members: Vec<Peer>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Peer {
    pub key: Vec<u8>,
    pub signed: Option<u64>,
}

type Before = fn(&[u8]) -> Option<Turned>;

/// The former name of what `chain.ask` asks by `name`. Each [`Tells`] picks its own as it is built,
/// so a view links the turning of what it asks and of nothing else.
pub(in crate::methods) const fn of_a_tell(name: &str) -> Before {
    match name.as_bytes() {
        b"network" => turned_before::<ChainNetwork>,
        b"slow_blocks" => turned_before::<ChainSlowBlocks>,
        b"storage" => turned_before::<ChainStorage>,
        b"traffic" => turned_before::<ChainTraffic>,
        b"catalog" => turned_before::<ChainCatalog>,
        b"pack" => turned_before::<ChainPacked>,
        b"core" => turned_before::<ChainCore>,
        b"core_source" => turned_before::<ChainCoreSource>,
        _ => never,
    }
}

fn never(_: &[u8]) -> Option<Turned> {
    None
}

/// `value` in the shape that begins with the same fields.
fn reshaped<From: BorshSerialize, To: BorshDeserialize>(value: From) -> Result<To, String> {
    let to = open::read(&encode(&value));
    to.ok_or_else(|| "the node's shape no longer begins as the former one does".into())
}

macro_rules! tells {
    ($($former:ty => $tell:ty: $told:expr, $answered:expr;)*) => {$(
        impl Read for $former {
            type Now = Tells<$tell>;
            fn now(asked: Self::Request) -> Result<Ask<Self::Now>, String> {
                reshaped(asked)
            }
            fn told(_: Self::Request, answer: Told<Self::Now>) -> Option<Self::Reply> {
                let told: fn(Told<Self::Now>) -> Option<Self::Reply> = $told;
                told(answer)
            }
        }

        impl Written for $former {
            fn before(ask: Ask<Self::Now>) -> Option<Self::Request> {
                reshaped(ask).ok()
            }
            fn answered(_: Ask<Self::Now>, told: Self::Reply) -> Result<Told<Self::Now>, String> {
                let answered: fn(Self::Reply) -> Result<Told<Self::Now>, String> = $answered;
                answered(told)
            }
        }
    )*};
}

tells! {
    ChainNetwork => tells::Network: |network| reshaped(network).ok(), reshaped;
    ChainStorage => tells::Storage: |page| reshaped(page).ok(), reshaped;
    ChainTraffic => tells::Traffic: |page| reshaped(page).ok(), reshaped;
    ChainSlowBlocks => tells::SlowBlocks: |page| Some(slow_told(page)), |page| Ok(slow_answered(page));
    ChainCatalog => tells::Catalog: |page| Some(catalog_told(page)), catalog_answered;
    ChainPacked => tells::Pack: |page| Some(pack_told(page)), pack_answered;
    ChainCore => tells::Core: |offer| Some(core_told(offer)), core_answered;
    ChainCoreSource => tells::CoreSource:
        |told| Some(told.source.map(Open::into_bytes)),
        |source| Ok(node_wire::CoreSource { source: source.map(Open::carried) });
}

fn slow_told(page: tells::SlowBlocksPage) -> slow_blocks::SlowBlocksPage {
    slow_blocks::SlowBlocksPage {
        observed_at_ms: page.observed_at_ms,
        node_started_at_ms: page.node_started_at_ms,
        node_started_at_height: page.node_started_at_height,
        tip_height: page.tip_height,
        block_time_ms: page.block_time_ms,
        oldest_remembered: page.oldest_remembered,
        blocks: page
            .blocks
            .iter()
            .filter_map(|block| open::read(block.bytes()))
            .collect(),
        next_before: page.next_before,
    }
}

fn slow_answered(page: slow_blocks::SlowBlocksPage) -> tells::SlowBlocksPage {
    tells::SlowBlocksPage {
        observed_at_ms: page.observed_at_ms,
        node_started_at_ms: page.node_started_at_ms,
        node_started_at_height: page.node_started_at_height,
        tip_height: page.tip_height,
        block_time_ms: page.block_time_ms,
        oldest_remembered: page.oldest_remembered,
        next_before: page.next_before,
        blocks: page
            .blocks
            .iter()
            .map(|block| Open::carried(encode(block)))
            .collect(),
    }
}

fn catalog_told(page: node_wire::CatalogPage) -> catalog::CatalogPage {
    let offered = |app: node_wire::Offered| catalog::Offered {
        id: app.id,
        title: app.title,
        summary: app.summary,
        roles: app.roles,
        view: app.view,
        founded: app.founded,
        required: app.required,
        needs: app.needs,
        needed_by: app.needed_by,
        code: named(&app.code),
        code_len: app.code_len,
        params: app.params,
    };
    catalog::CatalogPage {
        offered: page.offered.into_iter().map(offered).collect(),
        next: page.next,
    }
}

fn catalog_answered(page: catalog::CatalogPage) -> Result<node_wire::CatalogPage, String> {
    let offered = |app: catalog::Offered| {
        Ok(node_wire::Offered {
            id: app.id,
            title: app.title,
            summary: app.summary,
            roles: app.roles,
            view: app.view,
            founded: app.founded,
            required: app.required,
            needs: app.needs,
            needed_by: app.needed_by,
            code: blob_id(&app.code)?,
            code_len: app.code_len,
            params: app.params,
        })
    };
    Ok(node_wire::CatalogPage {
        offered: (page.offered.into_iter().map(offered)).collect::<Result<_, String>>()?,
        next: page.next,
    })
}

fn pack_told(page: node_wire::PackPage) -> catalog::PackPage {
    let packed = |packed: node_wire::Packed| catalog::Packed {
        name: packed.name,
        kind: packed.kind,
        blob: named(&packed.blob),
        len: packed.len,
    };
    catalog::PackPage {
        packed: (page.packed.iter().filter_map(Open::read))
            .map(packed)
            .collect(),
        next: page.next,
    }
}

fn pack_answered(page: catalog::PackPage) -> Result<node_wire::PackPage, String> {
    let packed = |packed: catalog::Packed| {
        Ok(Open::of(&node_wire::Packed {
            name: packed.name,
            kind: packed.kind,
            blob: blob_id(&packed.blob)?,
            len: packed.len,
        }))
    };
    Ok(node_wire::PackPage {
        packed: (page.packed.into_iter().map(packed)).collect::<Result<_, String>>()?,
        next: page.next,
    })
}

fn core_told(offer: node_wire::CoreOffer) -> catalog::CoreOffer {
    let binary = |binary: node_wire::CoreBinary| catalog::CoreBinary {
        blob: named(&binary.blob),
        len: binary.len,
    };
    let platform = |platform: node_wire::CorePlatform| catalog::CorePlatform {
        name: platform.name,
        node: binary(platform.node),
        halo: binary(platform.halo),
    };
    catalog::CoreOffer {
        node: offer.node,
        executes: offer.executes,
        commit: offer.commit.as_ref().map(named),
        platforms: offer.platforms.into_iter().map(platform).collect(),
    }
}

fn core_answered(offer: catalog::CoreOffer) -> Result<node_wire::CoreOffer, String> {
    let binary = |binary: catalog::CoreBinary| {
        Ok::<_, String>(node_wire::CoreBinary {
            blob: blob_id(&binary.blob)?,
            len: binary.len,
        })
    };
    let platform = |platform: catalog::CorePlatform| {
        Ok(node_wire::CorePlatform {
            name: platform.name,
            node: binary(platform.node)?,
            halo: binary(platform.halo)?,
        })
    };
    Ok(node_wire::CoreOffer {
        node: offer.node,
        executes: offer.executes,
        commit: offer.commit.as_deref().map(blob_id).transpose()?,
        platforms: (offer.platforms.into_iter().map(platform)).collect::<Result<_, String>>()?,
    })
}

/// A blob as those methods name one.
fn named(blob: &BlobId) -> String {
    let hash = match blob {
        BlobId::Sha256(_) => "sha256",
        BlobId::Sha1(_) => "sha1",
    };
    format!("{hash}:{}", abi::hex(blob.digest()))
}

pub(super) fn blob_id(name: &str) -> Result<BlobId, String> {
    let refused = || format!("`{name}` is no `sha256:<hex>` or `sha1:<hex>`");
    let (hash, hex) = name.split_once(':').ok_or_else(refused)?;
    let digest = abi::unhex(hex).ok_or_else(refused)?;
    let blob = match hash {
        "sha256" => digest.try_into().ok().map(BlobId::Sha256),
        "sha1" => digest.try_into().ok().map(BlobId::Sha1),
        _ => None,
    };
    blob.ok_or_else(refused)
}
