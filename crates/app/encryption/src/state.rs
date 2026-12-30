//! Every table encryption keeps: who opens a thing, as its program said; the versions of its key and the
//! copies of each; and what each opener's devices are still to do. No row of a version, of a copy or of
//! a key that was brought is ever removed, since it may be the only one that opens what is kept.
use ::program::AccountNumber;
use ::program::schema::{Table, joined};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Renamed, Set};

use crate::{Public, Sealed, Work};

/// A thing of a program: the name encryption first knew the program by, the thing's kind and its id.
pub(crate) type Thing = (String, String, String);
/// One version of a thing's key.
pub(crate) type At = (Thing, u32);

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct ThingRow {
    pub(crate) newest: Option<u32>,
    pub(crate) over: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct VersionRow {
    pub(crate) public: Public,
    pub(crate) by: AccountNumber,
}

/// An account's copy of a version, whose bytes `SEALED` holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct CopyRow {
    pub(crate) under: u32,
    pub(crate) is_failed: bool,
}

/// The things of an account to be looked at again, after this row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Looked {
    pub(crate) after: Option<Vec<u8>>,
}

pub(crate) const THINGS: Map<Thing, ThingRow> = Map::new("thing/");
pub(crate) const OPENERS: Set<(Thing, AccountNumber)> = Set::new("opener/");
pub(crate) const OPENS: Set<(AccountNumber, Thing)> = Set::new("opens/");
pub(crate) const VERSIONS: Map<At, VersionRow> = Map::new("version/");
pub(crate) const COPIES: Map<(At, AccountNumber), CopyRow> = Map::new("copy/");
pub(crate) const SEALED: Map<(At, AccountNumber), Vec<u8>> = Map::new("sealed/");
pub(crate) const BACKS: Map<(At, AccountNumber), Vec<u8>> = Map::new("back/");
pub(crate) const GAPS: Set<At> = Set::new("gap/");
pub(crate) const BROUGHT: Map<(Thing, String, AccountNumber), Sealed> = Map::new("brought/");
pub(crate) const OWED: Map<(AccountNumber, Thing), Work> = Map::new("owed/");
pub(crate) const LOOKED: Map<AccountNumber, Looked> = Map::new("looked/");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);

const OWN: &[Table] = &[
    THINGS.table(),
    OPENERS.table(),
    OPENS.table(),
    VERSIONS.table(),
    COPIES.table(),
    SEALED.table(),
    BACKS.table(),
    GAPS.table(),
    BROUGHT.table(),
    OWED.table(),
    LOOKED.table(),
    NAMES.table(),
];
