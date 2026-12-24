//! The words of an index that begin alike, a few at a time: what a search of a half typed word
//! walks, however many words begin so.
use program::{Entry, Error, Range, corrupt};

use crate::{KeyCodec, LISTED};

/// Some of the words that begin alike, in order, and the one after them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Starting {
    pub words: Vec<String>,
    pub next: Option<String>,
}

pub fn starting(
    rows: impl Fn(Range) -> Result<Vec<Entry>, Error>,
    within: &[u8],
    start: &str,
    from: &str,
) -> Result<Starting, Error> {
    let end = abi::prefix_end(&[within, start.as_bytes()].concat());
    let mut at = Some([within, from.max(start).as_bytes()].concat());
    let mut found = Starting::default();
    while let Some(from) = at {
        let range = Range::new(from, end.clone()).limit(1);
        let Some(entry) = rows(range)?.into_iter().next() else {
            break;
        };
        let mut rest = entry.key.get(within.len()..).unwrap_or_default();
        let table = String::from_utf8_lossy(within);
        let unread = || corrupt(&table, &entry.key, "a word does not decode");
        let word = String::decode_key(&mut rest).ok_or_else(unread)?;
        if found.words.len() as u64 == LISTED {
            found.next = Some(word);
            break;
        }
        found.words.push(word);
        let head = entry.key.len() - rest.len();
        at = abi::prefix_end(&entry.key[..head]);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Set;
    use program::MockHost;

    const WORDS: Set<(String, u64)> = Set::new("word/");

    #[test]
    fn the_words_that_begin_alike_are_read_a_few_at_a_time_however_many_places_each_is_at() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("m"));
        for word in 0..25 {
            for place in 0..40 {
                WORDS.insert(&ctx, &(format!("f{word:02}"), place));
            }
        }
        WORDS.insert(&ctx, &("g".into(), 1));
        host.borrow_mut().work = Default::default();
        let rows = |range| WORDS.entries(&ctx, range);
        let first = starting(rows, b"word/", "f", "").unwrap();
        assert_eq!(host.borrow().work.scanned, LISTED + 1);
        assert_eq!(first.words.len() as u64, LISTED);
        assert_eq!(first.next.as_deref(), Some("f20"));
        let rest = starting(rows, b"word/", "f", "f20").unwrap();
        assert_eq!(rest.words, ["f20", "f21", "f22", "f23", "f24"]);
        assert_eq!(rest.next, None);
    }
}
