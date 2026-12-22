//! What a view reads off quickchat: the quickchats one block wrote and those it listed for a
//! reader, from the keys `program.changes` carries; the number an open returned; and the
//! quickchat a message was posted in.
use crate::rules::newest_first;
use crate::state::{MINE, QUICKCHATS};
use crate::{AccountNumber, PROGRAM, QUICKCHAT, QuickchatId};
use std::collections::BTreeSet;
use store::KeyCodec;

/// The quickchats one block touched, as one reader sees them: every row it wrote, and the
/// quickchats it listed for the reader.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub rows: BTreeSet<QuickchatId>,
    pub listed: BTreeSet<QuickchatId>,
}

pub fn written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    reader: Option<AccountNumber>,
) -> Written {
    let rows = QUICKCHATS.key(&());
    let listed = reader.map(|reader| MINE.key(&reader));
    let mut written = Written::default();
    for key in keys {
        if let Some(id) = under::<QuickchatId>(key, &rows) {
            written.rows.insert(id);
        }
        let listed = (listed.as_deref()).and_then(|table| under::<QuickchatId>(key, table));
        if let Some(inverted) = listed {
            written.listed.insert(newest_first(inverted));
        }
    }
    written
}

fn under<K: KeyCodec>(key: &[u8], table: &[u8]) -> Option<K> {
    let mut rest = key.strip_prefix(table)?;
    K::decode_key(&mut rest).filter(|_| rest.is_empty())
}

pub fn opened(output: &[u8]) -> Option<QuickchatId> {
    abi::decode(output).ok()
}

pub fn of_conversation(root_key: &str) -> Option<QuickchatId> {
    let resource = conversations_contract::Resource::of_key(root_key)?;
    let ours = (resource.program == PROGRAM) & (resource.kind == QUICKCHAT);
    ours.then(|| resource.id.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_names_the_rows_it_wrote_and_what_it_listed_for_the_reader_alone() {
        let keys = vec![
            QUICKCHATS.key(&7u64),
            MINE.key(&(15u64, newest_first(7))),
            MINE.key(&(21u64, newest_first(7))),
            MINE.key(&(18u64, newest_first(8))),
            QUICKCHATS.key(&()),
            b"next".to_vec(),
        ];
        let written = written(&keys, Some(15));
        assert_eq!(written.rows, BTreeSet::from([7]));
        assert_eq!(written.listed, BTreeSet::from([7]));
        let unseated = super::written(&keys, None);
        assert_eq!(unseated.rows, BTreeSet::from([7]));
        assert!(unseated.listed.is_empty());
    }

    #[test]
    fn an_open_returns_its_number_and_a_message_names_its_quickchat() {
        assert_eq!(opened(&abi::encode(&9u64)), Some(9));
        assert_eq!(opened(b"x"), None);
        let key = crate::resource(PROGRAM, 7).key();
        assert_eq!(of_conversation(&key), Some(7));
        let room = conversations::Resource::new("chat", "room", "7").key();
        assert_eq!(of_conversation(&room), None);
    }
}
