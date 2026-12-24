use crate::MsgRow;
use crate::index::SearchAt;
use crate::state::newest_first;
use crate::text::search_terms;
use program::Error;
use store::PageRequest;

pub fn text_search_after(
    text: &str,
    root_key: Option<&str>,
    asked: &PageRequest,
    hit: &MsgRow,
) -> Result<Vec<u8>, Error> {
    let terms = search_terms(text);
    let scope = PageRequest::scope_of(&(&terms, &root_key.map(str::to_owned)));
    let at = SearchAt {
        place: (
            newest_first(hit.time),
            newest_first(hit.seq),
            hit.root_key.clone(),
        ),
        ..SearchAt::asked(asked, &scope)?
    };
    Ok(abi::encode(&store::Cursor {
        pin: 0,
        scope,
        after: at.key_bytes(),
    }))
}
