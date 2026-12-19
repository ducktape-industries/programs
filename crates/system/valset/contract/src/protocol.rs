//! The validators' protocol decisions. Only the first decision of an existing ledger carries its pre-version history.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map};

pub const START: Item<Start> = Item::new("protocol/start");
pub const CHANGES: Map<u64, Adoption> = Map::new("protocol/change/");
pub const LATEST: Item<u64> = Item::new("protocol/latest");
pub const CORES: Map<u64, Core> = Map::new("protocol/core/");

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Assignment {
    pub from: u64,
    pub key: [u8; 32],
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct History {
    pub layout: Option<u64>,
    pub reads: Option<u64>,
    pub measured_depth: Option<u64>,
    pub counted_depth: Option<u64>,
    pub renamed: Option<u64>,
    pub carrier: Option<u64>,
    pub kernel: Option<u64>,
    pub follows: Option<u64>,
    pub calls_follow: Option<u64>,
    pub preparation_responder: Option<Assignment>,
    pub read_responder: Option<Assignment>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Founding {
    pub genesis: [u8; 32],
    pub epoch_length: u64,
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Import {
    pub network: Vec<u8>,
    pub founding: Founding,
    pub history: History,
    pub requested: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Start {
    Created(Founding),
    Imported { at: u64, proposal: Box<Import> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Activation {
    pub version: u64,
    pub from: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Upgrade {
    pub previous: Activation,
    pub next: Activation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Adoption {
    pub at: u64,
    pub upgrade: Upgrade,
}

/// A blob by its sha256 id and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Binary {
    pub blob: abi::BlobId,
    pub len: u64,
}

/// One platform's node and halo binaries, such as linux-x86_64.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Platform {
    pub name: String,
    pub node: Binary,
    pub halo: Binary,
}

/// The binaries the vote adopted for a protocol version, one entry per platform.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Core {
    pub version: u64,
    pub platforms: Vec<Platform>,
}

pub fn after_opening(at: u64, epoch_length: u64) -> Option<u64> {
    at.checked_div(epoch_length)?
        .checked_add(1)?
        .checked_mul(epoch_length)?
        .checked_add(1)
}

impl Start {
    pub fn founding(&self) -> &Founding {
        match self {
            Self::Created(founding) => founding,
            Self::Imported { proposal, .. } => &proposal.founding,
        }
    }

    pub fn first(&self) -> Option<Activation> {
        let founding = self.founding();
        let from = match self {
            Self::Created(_) => 0,
            Self::Imported { at, proposal } => {
                after_opening(*at, founding.epoch_length)?.max(proposal.requested)
            }
        };
        Some(Activation {
            version: founding.version,
            from,
        })
    }
}

impl Import {
    pub fn terms(&self) -> String {
        fn hex(bytes: &[u8]) -> String {
            bytes
                .chunks(4)
                .map(|chunk| {
                    chunk
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        let height = |from: Option<u64>| {
            from.map_or_else(|| "not activated".to_owned(), |value| value.to_string())
        };
        let assigned = |pin: Option<Assignment>| {
            pin.map_or_else(
                || "none".to_owned(),
                |pin| format!("from {}: {}", pin.from, hex(&pin.key)),
            )
        };
        let history = &self.history;
        format!(
            "Network (hex): {}\nGenesis: {}\nEpoch length: {} blocks\nStorage: {} · Reads: {}\nMeasure depth: {} · Count depth: {}\nRename notice: {} · Carrier: {} · Kernel calls: {}\nFollow old names for lookups: {} · for calls: {}\nPreparation responder: {}\nRead responder: {}",
            hex(&self.network),
            hex(&self.founding.genesis),
            self.founding.epoch_length,
            height(history.layout),
            height(history.reads),
            height(history.measured_depth),
            height(history.counted_depth),
            height(history.renamed),
            height(history.carrier),
            height(history.kernel),
            height(history.follows),
            height(history.calls_follow),
            assigned(history.preparation_responder),
            assigned(history.read_responder)
        )
    }
}
