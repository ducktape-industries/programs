//! A line of the manifest that is JSON, written as the build evaluates the view's constants.
use crate::Words;
use crate::wire::shortcuts::is_one_line;

/// The line as far as it is written into `out` or, without one, only measured.
pub(crate) struct Line<'a> {
    pub(crate) out: Option<&'a mut [u8]>,
    pub(crate) at: usize,
}

impl Line<'_> {
    pub(crate) const fn put(&mut self, bytes: &[u8]) {
        if let Some(out) = &mut self.out {
            let mut i = 0;
            while i < bytes.len() {
                out[self.at + i] = bytes[i];
                i += 1;
            }
        }
        self.at += bytes.len();
    }

    pub(crate) const fn member(&mut self, name: &str) {
        self.quoted(name);
        self.put(b":");
    }

    pub(crate) const fn quoted(&mut self, text: &str) {
        assert!(
            is_one_line(text),
            "what a manifest says in any language is one line"
        );
        self.put(b"\"");
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if matches!(bytes[i], b'"' | b'\\') {
                self.put(b"\\");
            }
            self.put(&[bytes[i]]);
            i += 1;
        }
        self.put(b"\"");
    }

    /// What `words` say in each language their crate brings, each beside the language's tag.
    pub(crate) const fn in_each_language(&mut self, words: Words) {
        self.put(b"[");
        let mut i = 0;
        while i < words.languages() {
            let (language, says) = words.brought(i);
            if i > 0 {
                self.put(b",");
            }
            self.put(b"[");
            self.quoted(language);
            self.put(b",");
            self.quoted(says);
            self.put(b"]");
            i += 1;
        }
        self.put(b"]");
    }
}

pub(crate) const fn is_same(one: &[u8], another: &[u8]) -> bool {
    if one.len() != another.len() {
        return false;
    }
    let mut i = 0;
    while i < one.len() {
        if one[i] != another[i] {
            return false;
        }
        i += 1;
    }
    true
}
