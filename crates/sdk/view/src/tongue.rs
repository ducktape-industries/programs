//! Which language a view speaks, and words written in each where they are said (README, "The language a view speaks").
use std::borrow::Cow;

use gpui::SharedString;

use crate::{IntoElement, Tongue, Window, says};

pub(crate) fn among(wanted: &[String], speaks: &[Tongue]) -> Tongue {
    let offered: Vec<&str> = speaks.iter().map(|tongue| tongue.tag()).collect();
    let picked = crate::locale::pick(wanted, Tongue::English.tag(), &offered);
    let spoken = speaks.iter().find(|tongue| tongue.tag() == picked);
    spoken.copied().unwrap_or_default()
}

pub fn read_in(window: &Window) -> Tongue {
    among(&window.locale(), &[Tongue::Korean])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    english: &'static str,
    korean: &'static str,
}

impl Words {
    pub const fn new(english: &'static str, korean: &'static str) -> Self {
        Self { english, korean }
    }

    pub const fn as_is(text: &'static str) -> Self {
        Self::new(text, text)
    }

    pub(crate) const fn each(self) -> [(Tongue, &'static str); 2] {
        [
            (Tongue::English, self.english),
            (Tongue::Korean, self.korean),
        ]
    }

    pub fn said(self) -> &'static str {
        says!(self.english, self.korean)
    }

    pub const fn in_each(self) -> [&'static str; 2] {
        [self.english, self.korean]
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
    use super::{Words, among};
    use crate::{Tongue, says};

    fn hears(wanted: &[&str], speaks: &[Tongue]) -> Tongue {
        let wanted: Vec<String> = wanted.iter().map(|tag| (*tag).to_owned()).collect();
        among(&wanted, speaks)
    }

    #[test]
    fn a_view_speaks_the_first_language_of_its_readers_that_it_is_written_in() {
        let both = &[Tongue::Korean];
        assert_eq!(hears(&["ko-KR", "en-US"], both), Tongue::Korean);
        assert_eq!(hears(&["ja", "ko"], both), Tongue::Korean);
        assert_eq!(hears(&["en-GB", "ko"], both), Tongue::English);
        assert_eq!(hears(&["ja"], both), Tongue::English);
        assert_eq!(hears(&[], both), Tongue::English);
        assert_eq!(hears(&["ko-KR"], &[]), Tongue::English);
    }

    #[test]
    fn words_read_in_the_language_spoken_as_they_are_read() {
        const SEARCH: Words = Words::new("Search", "검색");
        assert_eq!(
            format!("{SEARCH}: {}", says!("none", "없음")),
            "Search: none"
        );
        Tongue::Korean.speak();
        assert_eq!(format!("{SEARCH}: {}", says!("none", "없음")), "검색: 없음");
        assert_eq!(SEARCH.to_owned(), "검색");
        assert_eq!(
            ["검색".to_owned()],
            [SEARCH],
            "what a screen draws, beside its words"
        );
        Tongue::English.speak();
        assert_eq!(&*SEARCH, "Search");
    }
}
