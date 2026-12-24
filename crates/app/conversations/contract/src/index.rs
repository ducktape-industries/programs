//! Where a message stands among a text search's hits, and how a cursor says where a search goes on.
use program::{Error, invalid};
use store::{Cursor, KeyCodec, PageRequest};

pub type Place = (u64, u64, String);

/// Where a text search goes on: past `place`, among the words from `word` on that begin as its
/// text does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchAt {
    pub place: Place,
    pub word: String,
}

impl SearchAt {
    pub fn key_bytes(&self) -> Vec<u8> {
        [self.place.key_bytes().as_slice(), self.word.as_bytes()].concat()
    }

    pub fn asked(page: &PageRequest, scope: &[u8]) -> Result<SearchAt, Error> {
        let Some(Cursor { after, .. }) = page.open(scope)? else {
            return Ok(SearchAt::default());
        };
        SearchAt::read(&after).ok_or_else(|| {
            invalid("a search page cursor does not decode: search again without a cursor")
        })
    }

    fn read(mut after: &[u8]) -> Option<SearchAt> {
        let place = Place::decode_key(&mut after)?;
        let word = String::from_utf8(after.to_vec()).ok()?;
        Some(SearchAt { place, word })
    }
}
