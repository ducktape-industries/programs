use crate::{Child, Entry, Folder, FolderId};
use ::program::AccountNumber;
use store::{Item, KeyCodec, Map, Set};

pub const FOLDERS: Map<FolderId, Folder> = Map::new("f/");
pub const ENTRIES: Map<(String, String), Entry> = Map::new("e/");
pub const LAST_ARRIVAL: Item<u64> = Item::new("arrived");
pub const ARRIVED: Map<u64, String> = Map::new("a/");
pub const ORDER: Set<(Holder, Vec<u8>, Child)> = Set::new("o/");
pub const UNGROUPED: Set<(String, String)> = Set::new("u/");
pub const PERSONAL: Set<(AccountNumber, u64, String)> = Set::new("p/");
pub const KEPT_FOLDERS: Map<FolderId, AccountNumber> = Map::new("k/");
pub const ENDED_KEPT: Map<(String, String), AccountNumber> = Map::new("x/");

pub const FOLDER_ROW: u8 = 0;
pub const ENTRY_ROW: u8 = 1;

const TOP: u8 = 0;
const FOLDER: u8 = 1;
pub const ENTRY: u8 = 2;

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
