//! Every table the workspace keeps: folders by number and the next number, entries by address, each
//! level's folders and entries in one order (LEVELS is the table that kept them apart, read only by
//! the move into ORDER), folders by name, and each filed entry's arrival both ways with the last one.
use ::program::Range;
use store::{Item, KeyCodec, Map, Set};

use crate::{Child, Entry, Folder, FolderId};

pub const NEXT: Item<FolderId> = Item::new("next");
pub const FOLDERS: Map<FolderId, Folder> = Map::new("f/");
pub const ENTRIES: Map<(String, String), Entry> = Map::new("e/");
pub const LEVELS: Set<(Holder, u8, Vec<u8>, Child)> = Set::new("l/");
pub const NAMED: Set<(Option<FolderId>, String, FolderId)> = Set::new("n/");
pub const LAST_ARRIVAL: Item<u64> = Item::new("arrived");
pub const ARRIVED: Map<u64, String> = Map::new("a/");
pub const ARRIVAL: Map<(String, String), u64> = Map::new("r/");
pub const ORDER: Set<(Holder, Vec<u8>, Child)> = Set::new("o/");

pub const FOLDER_ROW: u8 = 0;
pub const ENTRY_ROW: u8 = 1;

const TOP: u8 = 0;
const FOLDER: u8 = 1;
const ENTRY: u8 = 2;

pub(crate) const TABLES: &[::program::schema::Table] = &[
    NEXT.table(),
    FOLDERS.table(),
    ENTRIES.table(),
    LEVELS.table(),
    NAMED.table(),
    LAST_ARRIVAL.table(),
    ARRIVED.table(),
    ARRIVAL.table(),
    ORDER.table(),
];

/// What a level's rows sit under, as their key: an entry by its program and the rest of its address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The top of the hierarchy.
    Top,
    /// A folder, by number.
    Folder(FolderId),
    /// An entry, by its program and the rest of its address.
    Entry(String, String),
}

pub(crate) fn held_by_entries_of(program: &str) -> Range {
    ORDER.prefix_of(&(ENTRY, program.to_owned()))
}

pub(crate) fn kept_apart_under_entries_of(program: &str) -> Range {
    LEVELS.prefix_of(&(ENTRY, program.to_owned()))
}

impl KeyCodec for Holder {
    fn encode_key(&self, out: &mut Vec<u8>) {
        match self {
            Holder::Top => TOP.encode_key(out),
            Holder::Folder(folder) => {
                FOLDER.encode_key(out);
                folder.encode_key(out);
            }
            Holder::Entry(program, rest) => {
                ENTRY.encode_key(out);
                program.encode_key(out);
                rest.encode_key(out);
            }
        }
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Self> {
        match u8::decode_key(bytes)? {
            TOP => Some(Holder::Top),
            FOLDER => FolderId::decode_key(bytes).map(Holder::Folder),
            ENTRY => {
                let program = String::decode_key(bytes)?;
                let rest = String::decode_key(bytes)?;
                Some(Holder::Entry(program, rest))
            }
            _ => None,
        }
    }
}

impl KeyCodec for Child {
    fn encode_key(&self, out: &mut Vec<u8>) {
        match self {
            Child::Folder(folder) => {
                FOLDER_ROW.encode_key(out);
                folder.encode_key(out);
            }
            Child::Entry(address) => {
                ENTRY_ROW.encode_key(out);
                address.encode_key(out);
            }
        }
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Self> {
        match u8::decode_key(bytes)? {
            FOLDER_ROW => FolderId::decode_key(bytes).map(Child::Folder),
            ENTRY_ROW => String::decode_key(bytes).map(Child::Entry),
            _ => None,
        }
    }
}
