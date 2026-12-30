//! What `mls` keeps beside the tables of its groups. No row of a version, of a group or of the words is
//! ever removed or written over: another device may be the only one that opens it.
use ::program::AccountNumber;
use ::program::schema::{Table, joined};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

/// What a device offers the others of its account.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Device {
    pub(crate) account: AccountNumber,
    pub(crate) mls_key: [u8; 32],
}

/// A version of an account's key, how many of the account's keys were gone as it was made, and the
/// highest version that was left behind by then: one of the account's keys had gone since it was made.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct KeyRow {
    pub(crate) scheme: String,
    pub(crate) public: Vec<u8>,
    pub(crate) gone: u64,
    pub(crate) left: Option<u32>,
}

pub(crate) type SigningKey = Vec<u8>;
/// The generation and the epoch of an account's group.
pub(crate) type Epoch = (u64, u64);

pub(crate) const DEVICES: Map<SigningKey, Device> = Map::new("device/");
pub(crate) const NEWEST: Map<AccountNumber, u32> = Map::new("newest/");
pub(crate) const KEYS: Map<(AccountNumber, u32), KeyRow> = Map::new("key/");
/// By account, epoch, version and the device that sealed it.
pub(crate) const AT_EPOCH: Map<(AccountNumber, Epoch, u32, SigningKey), Vec<u8>> =
    Map::new("at-epoch/");
/// By account, version, the later version it is sealed under and the device that sealed it.
pub(crate) const UNDER_LATER: Map<(AccountNumber, u32, u32, SigningKey), Vec<u8>> =
    Map::new("under-later/");
/// By account, the signing key the words hold, version and the device that sealed it.
pub(crate) const WORDS: Map<(AccountNumber, SigningKey, u32, SigningKey), Vec<u8>> =
    Map::new("words/");

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + mls_groups::TABLES.len() + moves::TABLES.len() },
>(&[OWN, mls_groups::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    DEVICES.table(),
    NEWEST.table(),
    KEYS.table(),
    AT_EPOCH.table(),
    UNDER_LATER.table(),
    WORDS.table(),
];
