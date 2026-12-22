use crate::MsgRow;
use crate::index::Place;
use crate::state::{REPLIES, ROOTS, newest_first};
use crate::text::search_terms;
use store::{KeyCodec, PageRequest};

pub fn roots_below(root_key: &str, seq: u64) -> Vec<u8> {
    let root_key = root_key.to_owned();
    abi::encode(&store::Cursor {
        height: 0,
        scope: ROOTS.key(&root_key),
        after: ROOTS.key(&(root_key.clone(), newest_first(seq))),
    })
}

pub fn replies_after(root_key: &str, root: u64, seq: u64) -> Vec<u8> {
    let root_key = crate::state::seq_key(root_key);
    abi::encode(&store::Cursor {
        height: 0,
        scope: REPLIES.key(&(root_key.clone(), root)),
        after: REPLIES.key(&(root_key, root, seq)),
    })
}

pub fn text_search_after(text: &str, root_key: Option<&str>, hit: &MsgRow) -> Vec<u8> {
    let terms = search_terms(text);
    let root_key = root_key.map(str::to_owned);
    let at: Place = (
        newest_first(hit.time),
        newest_first(hit.seq),
        hit.root_key.clone(),
    );
    abi::encode(&store::Cursor {
        height: 0,
        scope: PageRequest::scope_of(&(&terms, &root_key)),
        after: at.key_bytes(),
    })
}
