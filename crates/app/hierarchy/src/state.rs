//! Every table the workspace keeps: folders, entries and each level's order, folders by name, each
//! filed entry's arrival, what programs register (by address, Ungrouped, per member, which register
//! every resource), each kept folder's owner and each program's keep hooks.
use ::program::{AccountNumber, Range};
use store::{Item, KeyCodec, Map, Set};

use crate::{Child, Entry, Folder, FolderId, Hooks, Registered};

pub const NEXT: Item<FolderId> = Item::new("next");
pub const FOLDERS: Map<FolderId, Folder> = Map::new("f/");
pub const ENTRIES: Map<(String, String), Entry> = Map::new("e/");
pub const NAMED: Set<(Option<FolderId>, String, FolderId)> = Set::new("n/");
pub const LAST_ARRIVAL: Item<u64> = Item::new("arrived");
pub const ARRIVED: Map<u64, String> = Map::new("a/");
pub const ARRIVAL: Map<(String, String), u64> = Map::new("r/");
pub const ORDER: Set<(Holder, Vec<u8>, Child)> = Set::new("o/");
pub const REGISTERED: Map<(String, String), Registered> = Map::new("g/");
pub const LAST_REGISTERED: Item<u64> = Item::new("registered");
pub const UNGROUPED: Set<(String, String)> = Set::new("u/");
pub const PERSONAL: Set<(AccountNumber, u64, String)> = Set::new("p/");
pub const REGISTERS: Set<String> = Set::new("s/");
pub const KEPT_FOLDERS: Map<FolderId, AccountNumber> = Map::new("k/");
pub const KEEPING: Map<String, Hooks> = Map::new("h/");

pub const FOLDER_ROW: u8 = 0;
pub const ENTRY_ROW: u8 = 1;

const TOP: u8 = 0;
const FOLDER: u8 = 1;
const ENTRY: u8 = 2;

pub(crate) const TABLES: &[::program::schema::Table] = &[
    NEXT.table(),
    FOLDERS.table(),
    ENTRIES.table(),
    NAMED.table(),
    LAST_ARRIVAL.table(),
    ARRIVED.table(),
    ARRIVAL.table(),
    ORDER.table(),
    REGISTERED.table(),
    LAST_REGISTERED.table(),
    UNGROUPED.table(),
    PERSONAL.table(),
    REGISTERS.table(),
    KEPT_FOLDERS.table(),
    KEEPING.table(),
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

pub(crate) fn beneath(mut key: Vec<u8>) -> Range {
    let terminator = 2;
    key.truncate(key.len() - terminator);
    Range::prefix(key)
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
