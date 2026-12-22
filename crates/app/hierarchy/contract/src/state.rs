use crate::{Child, FolderId};
use store::KeyCodec;

pub const FOLDER_ROW: u8 = 0;
pub const ENTRY_ROW: u8 = 1;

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
