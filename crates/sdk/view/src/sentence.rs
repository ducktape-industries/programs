//! What a crate that draws says its sentences by: [`Words`] stand where a text does, and say themselves in the language
//! spoken as they are read (README, "The language a view speaks").
use std::borrow::Cow;

pub use crate::speech::{Lines, network_says};
pub use design::sentence::{
    Given, Line, Number, Pack, Sentence, Shown, Speech, Spoken, Written, carried, in_english,
    said_with, spoken,
};
use gpui::SharedString;

use crate::IntoElement;

/// The crate's pack as its build script read it (`sentences::build`): every name its code says its sentences by, for
/// [`say!`](crate::say).
#[macro_export]
macro_rules! sentences {
    () => {
        $crate::carried_sentences!(in $crate::sentence);
    };
}

/// A sentence held rather than said, or a name that is the same in every language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words(Text);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Sentence(Line),
    Name(&'static str),
}

impl Words {
    pub const fn of(line: Line) -> Self {
        Self(Text::Sentence(line))
    }

    pub const fn as_is(name: &'static str) -> Self {
        Self(Text::Name(name))
    }

    pub fn said(self) -> &'static str {
        match self.0 {
            Text::Sentence(line) => line.said(),
            Text::Name(name) => name,
        }
    }

    pub const fn english(self) -> &'static str {
        match self.0 {
            Text::Sentence(line) => line.english(),
            Text::Name(name) => name,
        }
    }

    /// How many languages its crate brings it in.
    pub(crate) const fn languages(self) -> usize {
        match self.0 {
            Text::Sentence(line) => line.lines.len(),
            Text::Name(_) => 1,
        }
    }

    /// The tag of the language at `at` of those its crate brings, English the first, and what it says there.
    pub(crate) const fn brought(self, at: usize) -> (&'static str, &'static str) {
        match self.0 {
            Text::Sentence(line) => (line.pack.languages[at].0, line.lines[at]),
            Text::Name(name) => ("en", name),
        }
    }

    /// What it says in each language its crate brings, by the language's tag.
    pub fn in_each(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        (0..self.languages()).map(move |at| self.brought(at))
    }

    pub fn to_owned(self) -> String {
        self.said().to_owned()
    }
}

impl std::ops::Deref for Words {
    type Target = str;

    fn deref(&self) -> &str {
        self.said()
    }
}

impl AsRef<str> for Words {
    fn as_ref(&self) -> &str {
        self.said()
    }
}

impl std::fmt::Display for Words {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.said())
    }
}

impl serde::Serialize for Words {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.said())
    }
}

impl From<Words> for SharedString {
    fn from(words: Words) -> Self {
        SharedString::new_static(words.said())
    }
}

impl From<Words> for String {
    fn from(words: Words) -> Self {
        words.to_owned()
    }
}

impl From<Words> for Cow<'static, str> {
    fn from(words: Words) -> Self {
        Cow::Borrowed(words.said())
    }
}

impl PartialEq<Words> for String {
    fn eq(&self, words: &Words) -> bool {
        self == words.said()
    }
}

impl IntoElement for Words {
    type Element = &'static str;

    fn into_element(self) -> Self::Element {
        self.said()
    }
}

#[cfg(test)]
mod tests {
    use super::{Speech, Words};
    use crate::sentences::send;

    #[test]
    fn words_read_in_the_language_spoken_as_they_are_read() {
        let said = || format!("{send}: {}", say!(searching));
        assert_eq!(said(), "Send: Searching");
        Speech::brought("ko").speak();
        assert_eq!(said(), "보내기: 찾는 중");
        assert_eq!(send.to_owned(), "보내기");
        assert_eq!(
            ["보내기".to_owned()],
            [send],
            "what a screen draws, beside its words"
        );
        assert_eq!(&*Words::as_is("Claude Code"), "Claude Code");
        Speech::default().speak();
        assert_eq!(&*send, "Send");
        let both = send.in_each();
        assert!(both.eq([("en", "Send"), ("ko", "보내기")]));
    }
}
