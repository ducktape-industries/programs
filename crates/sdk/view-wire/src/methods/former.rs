//! What an ask was named before one name took it over (README, "Names that went"): a host turns an
//! older view's ask into the present one and its answer back ([`now`]), and the SDK asks an older
//! host by the former name ([`Method::former`]). A host lists [`ALL`] here beside [`super::ALL`].
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSerialize};
use node_wire::CORE_KIND;
use serde::{Deserialize, Serialize};

use super::{
    BlobBody, FrameLayout, Framing, FramingGiven, HostRandom, ID_BYTES, LinkPlace, LinkVisit,
    Method, NewBlob, OpPut, PutBlobs, Putting, SaveFile, SlotShowing, SlotShowingFrom, Visit,
    WatchSlotShowingFrom, id_from, older, sealed,
};

pub mod catalog;
pub mod node;
pub mod slow_blocks;
pub mod storage;
pub mod traffic;

/// What `link.open_from` asked: a link, and the opener's own number for it.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct LinkFrom {
    pub link: String,
    pub origin: u64,
}

/// What `host.framed` handed: a [`Framing`] that knew no more of its layout than whether it flows.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Framed {
    #[serde(with = "crate::codec::bin")]
    pub given: Vec<u8>,
    pub hears: bool,
    #[serde(default)]
    pub flows: bool,
}

/// What `op.catalog_put` asked: the blobs of the node's pack to put.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogPut {
    pub codes: Vec<CatalogCode>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct CatalogCode {
    pub code: String,
    pub len: u64,
    /// The kind the pack listed it under, empty for a program's code.
    #[serde(default)]
    #[borsh(skip)]
    pub kind: String,
}

methods! {
    also: [];
    LinkOpen, "link.open", 1, String, ();
    LinkOpenFrom, "link.open_from", 76, LinkFrom, ();
    LinkWindow, "link.window", 1, String, ();
    LinkPane, "link.pane", 18, String, ();
    OpCatalogPut, "op.catalog_put", 28, CatalogPut, ();
    OpCorePut, "op.core_put", 96, String, ();
    HostId, "host.id", 1, String, String;
    FrameGiven, "host.framed", 50, (), Framed;
    WatchSlotShowing, "slot.showing", 54, (), SlotShowing;
    SoundPlay, "sound.play", 12, SaveFile, ();
    ChainNetwork, "chain.network", 1, (), node::NetworkStatus;
    ChainSlowBlocks, "chain.slow_blocks", 8, slow_blocks::SlowBlocksAsk, slow_blocks::SlowBlocksPage;
    ChainStorage, "chain.storage", 11, storage::StorageAsk, storage::StoragePage;
    ChainTraffic, "chain.traffic", 11, traffic::Ask, traffic::Page;
    ChainCatalog, "chain.catalog", 28, catalog::CatalogAsk, catalog::CatalogPage;
    ChainPacked, "chain.packed", 101, catalog::CatalogAsk, catalog::PackPage;
    ChainCore, "chain.core", 96, (), catalog::CoreOffer;
    ChainCoreSource, "chain.core_source", 102, (), Option<Vec<u8>>;
}

/// An ask turned into the name the other side knows it by.
pub struct Turned {
    pub kind: &'static str,
    pub since: u32,
    pub payload: Vec<u8>,
    asked: Vec<u8>,
    answer: fn(&[u8], &[u8]) -> Answer,
}

/// An answer in the asker's own words, or `None` for one the asker has no word for.
pub type Answer = Result<Option<Vec<u8>>, String>;

impl Turned {
    pub fn answer(&self, body: &[u8]) -> Answer {
        (self.answer)(&self.asked, body)
    }
}

type Ask<M> = <M as Method>::Request;
type Told<M> = <M as Method>::Reply;

trait Read: Method {
    type Now: Method;
    fn now(asked: Self::Request) -> Result<Ask<Self::Now>, String>;
    fn told(asked: Self::Request, answer: Told<Self::Now>) -> Option<Self::Reply>;
}

trait Written: Read {
    fn before(ask: Ask<Self::Now>) -> Option<Self::Request>;
    fn answered(ask: Ask<Self::Now>, told: Self::Reply) -> Result<Told<Self::Now>, String>;
}

/// The ask `kind` and `payload` of an older view as it is now, `None` where the name is no former one.
pub fn now(kind: &str, payload: &[u8]) -> Option<Result<Turned, String>> {
    let turn = match kind {
        LinkOpen::KIND => turned_now::<LinkOpen>,
        LinkOpenFrom::KIND => turned_now::<LinkOpenFrom>,
        LinkWindow::KIND => turned_now::<LinkWindow>,
        LinkPane::KIND => turned_now::<LinkPane>,
        OpCatalogPut::KIND => turned_now::<OpCatalogPut>,
        OpCorePut::KIND => turned_now::<OpCorePut>,
        HostId::KIND => turned_now::<HostId>,
        FrameGiven::KIND => turned_now::<FrameGiven>,
        WatchSlotShowing::KIND => turned_now::<WatchSlotShowing>,
        ChainNetwork::KIND => turned_now::<ChainNetwork>,
        ChainSlowBlocks::KIND => turned_now::<ChainSlowBlocks>,
        ChainStorage::KIND => turned_now::<ChainStorage>,
        ChainTraffic::KIND => turned_now::<ChainTraffic>,
        ChainCatalog::KIND => turned_now::<ChainCatalog>,
        ChainPacked::KIND => turned_now::<ChainPacked>,
        ChainCore::KIND => turned_now::<ChainCore>,
        ChainCoreSource::KIND => turned_now::<ChainCoreSource>,
        _ => return None,
    };
    Some(turn(payload))
}

/// The ask `kind` and `payload` as a host too old for the name knows it, `None` where it had none.
pub(super) fn before(kind: &str, payload: &[u8]) -> Option<Turned> {
    match kind {
        LinkVisit::KIND => turned_before::<LinkOpen>(payload)
            .or_else(|| turned_before::<LinkOpenFrom>(payload))
            .or_else(|| turned_before::<LinkWindow>(payload))
            .or_else(|| turned_before::<LinkPane>(payload)),
        FramingGiven::KIND => turned_before::<FrameGiven>(payload),
        WatchSlotShowingFrom::KIND => turned_before::<WatchSlotShowing>(payload),
        _ => None,
    }
}

/// A put of what the node offers ([`BlobBody::Offered`]) as a host without [`super::PUTS_OFFERED`]
/// knows it. Such a host answers `op.put` itself and refuses the body, so the asker looks before it asks.
pub fn before_offered(put: &PutBlobs) -> Option<Turned> {
    let payload = OpPut::encode_request(put);
    turned_before::<OpCatalogPut>(&payload).or_else(|| turned_before::<OpCorePut>(&payload))
}

fn turned_now<M: Read>(payload: &[u8]) -> Result<Turned, String> {
    fn told<M: Read>(asked: &[u8], answer: &[u8]) -> Answer {
        let told = M::told(M::decode_request(asked)?, M::Now::decode_reply(answer)?);
        Ok(told.map(|told| M::encode_reply(&told)))
    }
    let now = M::now(M::decode_request(payload)?)?;
    Ok(Turned {
        kind: M::Now::KIND,
        since: M::Now::SINCE,
        payload: M::Now::encode_request(&now),
        asked: payload.to_vec(),
        answer: told::<M>,
    })
}

fn turned_before<M: Written>(payload: &[u8]) -> Option<Turned> {
    fn answered<M: Written>(asked: &[u8], answer: &[u8]) -> Answer {
        let answer = M::answered(M::Now::decode_request(asked)?, M::decode_reply(answer)?)?;
        Ok(Some(M::Now::encode_reply(&answer)))
    }
    let before = M::before(M::Now::decode_request(payload).ok()?)?;
    Some(Turned {
        kind: M::KIND,
        since: M::SINCE,
        payload: M::encode_request(&before),
        asked: payload.to_vec(),
        answer: answered::<M>,
    })
}

macro_rules! visits {
    ($($former:ty: $now:expr, $before:expr;)*) => {$(
        impl Read for $former {
            type Now = LinkVisit;
            fn now(asked: Self::Request) -> Result<Visit, String> {
                let now: fn(Self::Request) -> Visit = $now;
                Ok(now(asked))
            }
            fn told(_: Self::Request, (): ()) -> Option<()> {
                Some(())
            }
        }
        impl Written for $former {
            fn before(ask: Visit) -> Option<Self::Request> {
                let before: fn(Visit) -> Option<Self::Request> = $before;
                before(ask)
            }
            fn answered(_: Visit, (): ()) -> Result<(), String> {
                Ok(())
            }
        }
    )*};
}

visits! {
    LinkOpen:
        |link| Visit::to(link, LinkPlace::Here),
        |ask| (ask.place == LinkPlace::Here && ask.origin.is_none()).then_some(ask.link);
    LinkOpenFrom:
        |LinkFrom { link, origin }| Visit { origin: Some(origin), ..Visit::to(link, LinkPlace::Here) },
        |ask| match (ask.place, ask.origin) {
            (LinkPlace::Here, Some(origin)) => Some(LinkFrom { link: ask.link, origin }),
            _ => None,
        };
    LinkWindow:
        |link| Visit::to(link, LinkPlace::Window),
        |ask| (ask.place == LinkPlace::Window).then_some(ask.link);
    LinkPane:
        |link| Visit::to(link, LinkPlace::Beside),
        |ask| (ask.place == LinkPlace::Beside).then_some(ask.link);
}

fn held(answer: Putting) -> Option<()> {
    matches!(answer, Putting::Held(_)).then_some(())
}

fn named(put: PutBlobs) -> Result<Putting, String> {
    let digest = |blob: NewBlob| match blob.body {
        BlobBody::Offered { blob, .. } => digest(&blob),
        BlobBody::Bytes(_) | BlobBody::Picked { .. } | BlobBody::Sealed { .. } => {
            Err("a former put names what a node offers".into())
        }
    };
    let digests: Result<Vec<_>, String> = put.blobs.into_iter().map(digest).collect();
    Ok(Putting::Held(digests?))
}

fn digest(blob: &str) -> Result<[u8; 32], String> {
    match node::blob_id(blob)? {
        BlobId::Sha256(digest) => Ok(digest),
        BlobId::Sha1(_) => Err(format!("`{blob}` is no `sha256:<hex>`")),
    }
}

impl Read for OpCatalogPut {
    type Now = OpPut;
    fn now(asked: CatalogPut) -> Result<PutBlobs, String> {
        let blobs = asked
            .codes
            .into_iter()
            .map(|CatalogCode { code, len, kind }| NewBlob {
                kind: match kind.is_empty() {
                    true => "program".into(),
                    false => kind,
                },
                body: BlobBody::Offered { blob: code, len },
            });
        Ok(PutBlobs {
            blobs: blobs.collect(),
        })
    }
    fn told(_: CatalogPut, answer: Putting) -> Option<()> {
        held(answer)
    }
}

impl Written for OpCatalogPut {
    fn before(ask: PutBlobs) -> Option<CatalogPut> {
        let code = |NewBlob { kind, body }: NewBlob| match body {
            BlobBody::Offered { blob: code, len } if kind != CORE_KIND => {
                Some(CatalogCode { code, len, kind })
            }
            _ => None,
        };
        let codes: Option<Vec<_>> = ask.blobs.into_iter().map(code).collect();
        Some(CatalogPut { codes: codes? })
    }
    fn answered(ask: PutBlobs, (): ()) -> Result<Putting, String> {
        named(ask)
    }
}

impl Read for OpCorePut {
    type Now = OpPut;
    fn now(blob: String) -> Result<PutBlobs, String> {
        Ok(PutBlobs {
            blobs: vec![NewBlob {
                kind: CORE_KIND.into(),
                body: BlobBody::Offered { blob, len: 0 },
            }],
        })
    }
    fn told(_: String, answer: Putting) -> Option<()> {
        held(answer)
    }
}

impl Written for OpCorePut {
    fn before(ask: PutBlobs) -> Option<String> {
        let [NewBlob { kind, body }]: [NewBlob; 1] = ask.blobs.try_into().ok()?;
        match body {
            BlobBody::Offered { blob, .. } if kind == CORE_KIND => Some(blob),
            _ => None,
        }
    }
    fn answered(ask: PutBlobs, (): ()) -> Result<Putting, String> {
        named(ask)
    }
}

impl Read for HostId {
    type Now = HostRandom;
    fn now(prefix: String) -> Result<u32, String> {
        let prefix = prefix.trim();
        let names = !prefix.is_empty() && prefix.bytes().all(|byte| byte.is_ascii_alphanumeric());
        match names {
            true => Ok(ID_BYTES),
            false => Err("`host.id` names no prefix".into()),
        }
    }
    fn told(prefix: String, drawn: Vec<u8>) -> Option<String> {
        Some(id_from(prefix.trim(), &drawn))
    }
}

impl Read for FrameGiven {
    type Now = FramingGiven;
    fn now((): ()) -> Result<(), String> {
        Ok(())
    }
    fn told((): (), framing: Framing) -> Option<Framed> {
        Some(Framed {
            given: framing.given,
            hears: framing.hears,
            flows: framing.layout == FrameLayout::Flow,
        })
    }
}

impl Written for FrameGiven {
    fn before((): ()) -> Option<()> {
        Some(())
    }
    fn answered((): (), framed: Framed) -> Result<Framing, String> {
        Ok(Framing {
            given: framed.given,
            hears: framed.hears,
            layout: FrameLayout::of(framed.flows, false),
        })
    }
}

impl Read for WatchSlotShowing {
    type Now = WatchSlotShowingFrom;
    fn now((): ()) -> Result<(), String> {
        Ok(())
    }
    fn told((): (), from: SlotShowingFrom) -> Option<SlotShowing> {
        Some(from.showing)
    }
}

impl Written for WatchSlotShowing {
    fn before((): ()) -> Option<()> {
        Some(())
    }
    fn answered((): (), showing: SlotShowing) -> Result<SlotShowingFrom, String> {
        Ok(SlotShowingFrom {
            showing,
            origin: None,
        })
    }
}

#[cfg(test)]
mod tests;
