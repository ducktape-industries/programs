//! Every table the workspace keeps: folders, entries and each level's order (PUT_AWAY holds the rows of
//! it that show nothing, and LEVELS what earlier builds kept of it, read by levels.rs until its walk has
//! moved it), what is over, folders by name and by the words of it, what programs register (by address,
//! Ungrouped, per member, which register every resource), each kept folder's owner, whom what ended in
//! one is kept for, which End each ended address went with, the places Ends took each entry from, the
//! keep hooks of programs that tell by them, and which programs tell by trait.
use ::program::schema::{Table, joined};
use ::program::{AccountNumber, Range};

use store::{Item, KeyCodec, Map, Set};

use crate::{Child, Entry, Folder, FolderId, Hooks, Registered};

pub const NEXT: Item<FolderId> = Item::new("next");
pub const FOLDERS: Map<FolderId, Folder> = Map::new("f/");
pub const ENTRIES: Map<(String, String), Entry> = Map::new("e/");
pub const NAMED: Set<(Option<FolderId>, String, FolderId)> = Set::new("n/");
/// Each folder everyone reads, by its name from one of its words on.
pub const BY_NAME: Set<(String, FolderId)> = Set::new("by-name/");
pub const ORDER: Set<(Holder, Vec<u8>, Child)> = Set::new("o/");
/// The rows of ORDER's order that show nothing: each is over, and so is all it holds.
pub const PUT_AWAY: Set<(Holder, Vec<u8>, Child)> = Set::new("w/");
/// Each resource that is over, as its program says it stands.
pub const OVER: Set<(String, String)> = Set::new("v/");
pub const LEVELS: Set<(Holder, u8, Vec<u8>, Child)> = Set::new("l/");
pub const REGISTERED: Map<(String, String), Registered> = Map::new("g/");
pub const LAST_REGISTERED: Item<u64> = Item::new("registered");
pub const UNGROUPED: Set<(String, String)> = Set::new("u/");
pub const PERSONAL: Set<(AccountNumber, u64, String)> = Set::new("p/");
pub const REGISTERS: Set<String> = Set::new("s/");
pub const KEPT_FOLDERS: Map<FolderId, AccountNumber> = Map::new("k/");
pub const KEPT_BY: Set<(AccountNumber, FolderId)> = Set::new("y/");
pub const ENDED: Map<(String, String), String> = Map::new("d/");
pub const TAKEN: Map<(String, String), Vec<Entry>> = Map::new("c/");
pub const TAKEN_FROM: Set<(Holder, Vec<u8>, Child)> = Set::new("b/");
pub const ENDED_KEPT: Map<(String, String), AccountNumber> = Map::new("x/");
pub const KEEPING: Map<String, Hooks> = Map::new("h/");
/// The programs that tell by the `hierarchy` trait, so are asked and told by the `personal` one.
pub const TELL_BY_TRAIT: Set<String> = Set::new("t/");

const TOP: u8 = 0;
const FOLDER: u8 = 1;
const ENTRY: u8 = 2;

const OWN: &[Table] = &[
    NEXT.table(),
    FOLDERS.table(),
    ENTRIES.table(),
    NAMED.table(),
    BY_NAME.table(),
    crate::finding::NOTED.table(),
    ORDER.table(),
    PUT_AWAY.table(),
    OVER.table(),
    LEVELS.table(),
    REGISTERED.table(),
    LAST_REGISTERED.table(),
    UNGROUPED.table(),
    PERSONAL.table(),
    REGISTERS.table(),
    KEPT_FOLDERS.table(),
    KEEPING.table(),
    TELL_BY_TRAIT.table(),
    ENDED_KEPT.table(),
    KEPT_BY.table(),
    ENDED.table(),
    TAKEN.table(),
    TAKEN_FROM.table(),
    crate::names::NAMES.table(),
];

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);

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
