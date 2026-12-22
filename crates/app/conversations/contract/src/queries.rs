use crate::MsgRow;
use crate::index::Place;
use crate::state::newest_first;
use crate::text::search_terms;
use store::{KeyCodec, PageRequest};

pub fn text_search_after(text: &str, root_key: Option<&str>, hit: &MsgRow) -> Vec<u8> {
    let terms = search_terms(text);
    let root_key = root_key.map(str::to_owned);
    let at: Place = (
        newest_first(hit.time),
        newest_first(hit.seq),
        hit.root_key.clone(),
    );
    abi::encode(&store::Cursor {
        pin: 0,
        scope: PageRequest::scope_of(&(&terms, &root_key)),
        after: at.key_bytes(),
    })
}
