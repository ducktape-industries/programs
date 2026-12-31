//! What one network proves to another: rows of the writer's crosspond, each as the bytes it stands
//! in there. A row may gain fields at its end and a kind of row may be added: a reader built before
//! reads the fields it knows and passes over a row it has no name for.
use abi::open::Open;
use abi::{AccountNumber, NetworkId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::Crossing;

use crate::{
    BORSH_LENGTH, BORSH_TAG, BORSH_U64, Cards, Header, HomeCard, Letters, LinkId, PROVEN_FIELDS,
    StateProof, Version,
};

/// One row of the writer's: its key, its bytes as they stand there and their proof.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Row {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
    pub proof: StateProof,
}

/// Rows proven under the writer's crosspond root at height, by the header carried or the one the
/// link holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rows {
    pub height: u64,
    pub header: Option<Header>,
    pub rows: Vec<Row>,
}

/// The accounts a packet carries, each with its card as identity made it.
pub type People = Vec<(AccountNumber, Open<Crossing>)>;

pub const BEFORE_ROWS: [Version; 5] = [
    [
        0x5c, 0x2f, 0xbe, 0xd0, 0x46, 0x13, 0x95, 0x42, 0x33, 0xdf, 0xd6, 0xf2, 0xb1, 0xc5, 0xce,
        0xbb, 0x42, 0xd1, 0x5e, 0xe4, 0xc8, 0x5c, 0xf5, 0x76, 0x0c, 0xb6, 0xef, 0x65, 0xa8, 0x7b,
        0x17, 0x04,
    ],
    [
        0x96, 0xd1, 0x7e, 0xd8, 0x89, 0x36, 0x50, 0x55, 0x0c, 0xe6, 0xdc, 0x72, 0xd5, 0xc3, 0xcb,
        0x48, 0xb8, 0x1e, 0x4e, 0xfc, 0x25, 0x70, 0x2a, 0x72, 0x86, 0x01, 0x55, 0x33, 0x39, 0x80,
        0x4c, 0x5c,
    ],
    [
        0xd5, 0x48, 0xb7, 0x5f, 0xa8, 0xfc, 0x66, 0x65, 0x18, 0x56, 0x58, 0x2f, 0x36, 0x09, 0xac,
        0xa0, 0xb4, 0x16, 0xea, 0x67, 0xaa, 0xde, 0x39, 0x01, 0x08, 0xc7, 0xc0, 0x9e, 0x97, 0x7b,
        0x7c, 0x41,
    ],
    [
        0x15, 0x87, 0x9d, 0x51, 0x14, 0xcc, 0x65, 0xc5, 0x2a, 0x88, 0x09, 0x16, 0x69, 0x3b, 0xeb,
        0x83, 0x6f, 0x5e, 0x28, 0xff, 0x62, 0x22, 0xf4, 0xe8, 0x8a, 0x05, 0x6f, 0x0e, 0xe6, 0x28,
        0x2e, 0xdc,
    ],
    [
        0x3a, 0x62, 0x75, 0x56, 0xd5, 0xd9, 0x53, 0x17, 0xc8, 0x24, 0xa6, 0x92, 0x0d, 0x71, 0xbd,
        0x0f, 0x4f, 0xd8, 0x50, 0xec, 0xa1, 0xb5, 0x25, 0x48, 0x18, 0xdd, 0x27, 0xa9, 0x23, 0x11,
        0xce, 0x3d,
    ],
];

impl Letters {
    pub fn carries_rows(&self) -> bool {
        self.met.is_some_and(|met| !BEFORE_ROWS.contains(&met))
    }
}

pub fn cards(people: People) -> Cards {
    let card = |(account, card): (AccountNumber, Open<Crossing>)| {
        Some((account, HomeCard::of(card.read()?)?))
    };
    people.into_iter().filter_map(card).collect()
}

const LONGEST_KEY: usize = b"people/".len() + BORSH_U64 + BORSH_U64;
pub const ROWS_HEAD: usize = BORSH_TAG + BORSH_U64 + BORSH_U64 + BORSH_TAG + BORSH_LENGTH;
pub const ROW_FIELDS: usize = BORSH_LENGTH + LONGEST_KEY + BORSH_LENGTH + PROVEN_FIELDS;

pub fn people_key(link: LinkId, seq: u64) -> Vec<u8> {
    [
        b"people/".as_slice(),
        &link.to_be_bytes(),
        &seq.to_be_bytes(),
    ]
    .concat()
}

/// Which row a key names, its links and numbers the writer's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Packet {
        link: LinkId,
        seq: u64,
    },
    Cards {
        link: LinkId,
        seq: u64,
    },
    People {
        link: LinkId,
        seq: u64,
    },
    Settled {
        link: LinkId,
        seq: u64,
    },
    Low {
        link: LinkId,
        n: u64,
    },
    Taken {
        link: LinkId,
    },
    Reads,
    Meeting,
    Halos,
    Closed {
        link: LinkId,
    },
    Spoken {
        role: String,
    },
    Carriage {
        request: u64,
    },
    /// What the writer lets `network` use there.
    Allows {
        network: NetworkId,
    },
}

impl Place {
    pub fn of(key: &[u8]) -> Option<Place> {
        let pair = |prefix: &str| numbers::<2>(key, prefix);
        let one = |prefix: &str| numbers::<1>(key, prefix);
        let named = match key {
            b"reads" => Some(Place::Reads),
            b"meeting" => Some(Place::Meeting),
            b"halos" => Some(Place::Halos),
            _ => None,
        };
        named
            .or_else(|| pair("out/").map(|[link, seq]| Place::Packet { link, seq }))
            .or_else(|| pair("cards/").map(|[link, seq]| Place::Cards { link, seq }))
            .or_else(|| pair("people/").map(|[link, seq]| Place::People { link, seq }))
            .or_else(|| pair("settled/").map(|[link, seq]| Place::Settled { link, seq }))
            .or_else(|| pair("low/").map(|[link, n]| Place::Low { link, n }))
            .or_else(|| one("taken/").map(|[link]| Place::Taken { link }))
            .or_else(|| one("closed/").map(|[link]| Place::Closed { link }))
            .or_else(|| one("carriages/").map(|[request]| Place::Carriage { request }))
            .or_else(|| role(key).map(|role| Place::Spoken { role }))
            .or_else(|| network(key).map(|network| Place::Allows { network }))
    }

    /// Whether the row says how a network stands or that its end closed: an end closed here takes
    /// these until the other end closed too.
    pub fn of_an_end(&self) -> bool {
        matches!(
            self,
            Place::Reads
                | Place::Meeting
                | Place::Halos
                | Place::Closed { .. }
                | Place::Allows { .. }
        )
    }

    pub fn link(&self) -> Option<LinkId> {
        match self {
            Place::Packet { link, .. }
            | Place::Cards { link, .. }
            | Place::People { link, .. }
            | Place::Settled { link, .. }
            | Place::Low { link, .. }
            | Place::Taken { link }
            | Place::Closed { link } => Some(*link),
            Place::Reads
            | Place::Meeting
            | Place::Halos
            | Place::Spoken { .. }
            | Place::Carriage { .. }
            | Place::Allows { .. } => None,
        }
    }
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Place::Packet { seq, .. } => write!(f, "packet {seq}"),
            Place::Cards { seq, .. } => write!(f, "the cards of packet {seq}"),
            Place::People { seq, .. } => write!(f, "the people of packet {seq}"),
            Place::Settled { seq, .. } => write!(f, "the ack of packet {seq}"),
            Place::Low { n, .. } => write!(f, "the low-water mark {n}"),
            Place::Taken { .. } => write!(f, "where the other end stands"),
            Place::Reads => write!(f, "what the other network reads"),
            Place::Meeting => write!(f, "where the other network meets"),
            Place::Halos => write!(f, "which halos relay for the other network"),
            Place::Closed { .. } => write!(f, "that the other end closed the link"),
            Place::Spoken { role } => write!(f, "the versions of {role} the other network speaks"),
            Place::Carriage { request } => write!(f, "request {request}"),
            Place::Allows { .. } => write!(f, "what may be used at the other network"),
        }
    }
}

fn numbers<const N: usize>(key: &[u8], prefix: &str) -> Option<[u64; N]> {
    let (numbers, rest) = key.strip_prefix(prefix.as_bytes())?.as_chunks::<8>();
    if !rest.is_empty() {
        return None;
    }
    let numbers = <[[u8; 8]; N]>::try_from(numbers).ok()?;
    Some(numbers.map(u64::from_be_bytes))
}

fn role(key: &[u8]) -> Option<String> {
    let role = key.strip_prefix(b"spoken/")?.strip_suffix(&[0, 0])?;
    String::from_utf8(role.to_vec()).ok()
}

fn network(key: &[u8]) -> Option<NetworkId> {
    key.strip_prefix(b"allows/")?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        allows_key, cards_key, carriage_key, closed_key, commitment_key, halos_key, low_key,
        meeting_key, reads_key, settled_key, spoken_key, taken_key,
    };

    #[test]
    fn each_key_names_its_row_and_a_key_added_later_names_none() {
        let (link, seq, role) = (3, 4, "crosspond/release".to_owned());
        let named = [
            (commitment_key(link, seq), Place::Packet { link, seq }),
            (cards_key(link, seq), Place::Cards { link, seq }),
            (people_key(link, seq), Place::People { link, seq }),
            (settled_key(link, seq), Place::Settled { link, seq }),
            (low_key(link, seq), Place::Low { link, n: seq }),
            (taken_key(link), Place::Taken { link }),
            (reads_key(), Place::Reads),
            (meeting_key(), Place::Meeting),
            (halos_key(), Place::Halos),
            (closed_key(link), Place::Closed { link }),
            (spoken_key(&role), Place::Spoken { role }),
            (carriage_key(9), Place::Carriage { request: 9 }),
            (allows_key(&[8; 32]), Place::Allows { network: [8; 32] }),
        ];
        for (key, place) in named {
            assert_eq!(Place::of(&key), Some(place));
        }
        assert_eq!(Place::of(b"tomorrow/"), None);
        assert_eq!(Place::of(b"out/12345678"), None);
    }
}
