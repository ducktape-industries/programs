//! The open file decoded once, for either design: its lines, its text as the
//! host colours it, its markdown blocks and its `.schema` record, so a frame
//! redraws a file without decoding it again.
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use markdown::{Block, parse};
use view::file_preview::{Preview, of_name};

use crate::sources::SourceText;

pub(crate) struct Lines {
    pub(crate) rows: Vec<String>,
    pub(crate) widest: usize,
}

impl Lines {
    pub(crate) fn of(rows: Vec<String>) -> Self {
        let widest = (rows.iter().enumerate()).max_by_key(|(_, row)| crate::list::cells(row));
        Self {
            widest: widest.map_or(0, |(at, _)| at),
            rows,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Symbols {
    pub(crate) items: Rc<Vec<symbols::Item>>,
    pub(crate) names: Rc<Vec<Vec<Range<usize>>>>,
}

#[derive(Default)]
pub(crate) struct BlobCache {
    lines: RefCell<Option<(String, String, Rc<Lines>)>>,
    source: RefCell<Option<Rc<SourceText>>>,
    doc: RefCell<Option<(String, Rc<Vec<Block>>)>>,
    symbols: RefCell<Option<(String, Symbols)>>,
    record: RefCell<Option<(String, Option<Rc<schema_view::Record>>)>>,
}

impl BlobCache {
    pub(crate) fn lines(&self, oid: &str, name: &str, bytes: &[u8]) -> Rc<Lines> {
        let mut slot = self.lines.borrow_mut();
        if let Some((o, n, lines)) = slot.as_ref()
            && o == oid
            && n == name
        {
            return lines.clone();
        }
        let text = String::from_utf8_lossy(bytes);
        let rows: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let lines = Rc::new(Lines::of(rows));
        *slot = Some((oid.to_owned(), name.to_owned(), lines.clone()));
        lines
    }

    pub(crate) fn source(&self, oid: &str, name: &str, bytes: &[u8]) -> Rc<SourceText> {
        let key = format!("{oid}:{name}");
        let mut slot = self.source.borrow_mut();
        if let Some(source) = slot.as_ref().filter(|source| source.key == key) {
            return source.clone();
        }
        let source = Rc::new(SourceText {
            key,
            language: name.to_owned(),
            text: String::from_utf8_lossy(bytes).into_owned(),
        });
        *slot = Some(source.clone());
        source
    }

    pub(crate) fn symbols(&self, oid: &str, name: &str, bytes: &[u8]) -> Symbols {
        let mut slot = self.symbols.borrow_mut();
        if let Some((o, symbols)) = slot.as_ref()
            && o == oid
        {
            return symbols.clone();
        }
        let text = String::from_utf8_lossy(bytes);
        let (items, names) = match name.ends_with(".rs") {
            true => (symbols::items(&text), symbols::names(&text)),
            false => (Vec::new(), Vec::new()),
        };
        let symbols = Symbols {
            items: Rc::new(items),
            names: Rc::new(names),
        };
        *slot = Some((oid.to_owned(), symbols.clone()));
        symbols
    }

    pub(crate) fn doc(&self, oid: &str, bytes: &[u8]) -> Rc<Vec<Block>> {
        let mut slot = self.doc.borrow_mut();
        if let Some((o, blocks)) = slot.as_ref()
            && o == oid
        {
            return blocks.clone();
        }
        let blocks = Rc::new(parse(&String::from_utf8_lossy(bytes)));
        *slot = Some((oid.to_owned(), blocks.clone()));
        blocks
    }

    pub(crate) fn record(
        &self,
        oid: &str,
        name: &str,
        bytes: &[u8],
    ) -> Option<Rc<schema_view::Record>> {
        if of_name(name) != Preview::Schema {
            return None;
        }
        let mut slot = self.record.borrow_mut();
        let kept = slot.as_ref().filter(|(kept_oid, _)| kept_oid == oid);
        if let Some((_, record)) = kept {
            return record.clone();
        }
        let record = schema_view::Record::read(bytes).map(Rc::new);
        *slot = Some((oid.to_owned(), record.clone()));
        record
    }
}

#[cfg(test)]
mod tests {
    use super::BlobCache;
    use std::rc::Rc;

    #[test]
    fn a_blob_is_decoded_once_per_id_and_name() {
        let cache = BlobCache::default();
        let first = cache.lines("a1", "x.rs", b"fn a() {}\n");
        assert!(Rc::ptr_eq(&first, &cache.lines("a1", "x.rs", b"")));
        assert!(!Rc::ptr_eq(&first, &cache.lines("a1", "x.toml", b"")));
        assert!(!Rc::ptr_eq(&first, &cache.lines("b2", "x.toml", b"")));
        let doc = cache.doc("a1", b"# Hi");
        assert!(Rc::ptr_eq(&doc, &cache.doc("a1", b"")));
        assert!(!Rc::ptr_eq(&doc, &cache.doc("b2", b"# Hi")));
    }

    #[test]
    fn a_files_widest_line_is_the_one_that_takes_the_most_columns() {
        let text = "a line of twenty-one\n가나다라마바사아자차카\n".as_bytes();
        assert_eq!(BlobCache::default().lines("a1", "x.rs", text).widest, 1);
        assert_eq!(BlobCache::default().lines("a1", "x.rs", b"").widest, 0);
    }

    #[test]
    fn a_schema_record_is_read_once_per_id_and_only_from_a_schema_file() {
        let cache = BlobCache::default();
        let bytes = br#"{"declaration": "u8", "definitions": [["u8", {"primitive": 1}]]}"#;
        let record = cache.record("c3", "versions/001.schema", bytes).unwrap();
        assert!(Rc::ptr_eq(
            &record,
            &cache.record("c3", "versions/001.schema", b"").unwrap()
        ));
        assert!(cache.record("c3", "notes.json", bytes).is_none());
        assert!(cache.record("d4", "broken.schema", b"{}").is_none());
    }
}
