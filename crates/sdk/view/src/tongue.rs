//! The language a view speaks, its reader's where the view is written in it, and words written in each language
//! where they are said (README, "The language a view speaks").
use std::borrow::Cow;
use std::cell::Cell;

use gpui::SharedString;

use crate::{IntoElement, Window};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tongue {
    #[default]
    English,
    Korean,
}

thread_local! {
    static SPOKEN: Cell<Tongue> = const { Cell::new(Tongue::English) };
}

impl Tongue {
    pub const fn tag(self) -> &'static str {
        match self {
            Tongue::English => "en",
            Tongue::Korean => "ko",
        }
    }

    pub(crate) fn among(wanted: &[String], speaks: &[Tongue]) -> Self {
        let offered: Vec<&str> = speaks.iter().map(|tongue| tongue.tag()).collect();
        let picked = crate::locale::pick(wanted, Tongue::English.tag(), &offered);
        let spoken = speaks.iter().find(|tongue| tongue.tag() == picked);
        spoken.copied().unwrap_or_default()
    }

    pub fn of(window: &Window) -> Self {
        Self::among(&window.locale(), &[Tongue::Korean])
    }

    pub fn spoken() -> Self {
        SPOKEN.get()
    }

    pub(crate) fn speak(self) {
        SPOKEN.set(self);
    }
}

#[macro_export]
macro_rules! says {
    ($english:expr, $korean:expr $(,)?) => {
        $crate::says!($crate::Tongue::spoken(); $english, $korean)
    };
    ($tongue:expr; $english:expr, $korean:expr $(,)?) => {
        match $tongue {
            $crate::Tongue::English => $english,
            $crate::Tongue::Korean => $korean,
        }
    };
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

impl IntoElement for Words {
    type Element = &'static str;

    fn into_element(self) -> Self::Element {
        self.said()
    }
}

pub mod particle {
    const SYLLABLES: std::ops::RangeInclusive<char> = '가'..='힣';
    const FINALS: u32 = 28;
    const RIEUL: u32 = 8;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Ends {
        Open,
        Closed,
        InRieul,
    }

    fn ends(word: &str) -> Ends {
        let mut heard = word.chars().rev().filter(|letter| letter.is_alphanumeric());
        let Some(last) = heard.next() else {
            return Ends::Open;
        };
        match last.to_ascii_lowercase() {
            syllable if SYLLABLES.contains(&syllable) => {
                match (syllable as u32 - *SYLLABLES.start() as u32) % FINALS {
                    0 => Ends::Open,
                    RIEUL => Ends::InRieul,
                    _ => Ends::Closed,
                }
            }
            '1' | '7' | '8' | 'l' => Ends::InRieul,
            '0' | '3' | '6' | 'm' | 'n' => Ends::Closed,
            'g' if heard
                .next()
                .is_some_and(|before| matches!(before, 'n' | 'N')) =>
            {
                Ends::Closed
            }
            _ => Ends::Open,
        }
    }

    fn after(word: &str, closed: &str, open: &str) -> String {
        match ends(word) {
            Ends::Open => format!("{word}{open}"),
            Ends::Closed | Ends::InRieul => format!("{word}{closed}"),
        }
    }

    pub fn subject(word: &str) -> String {
        after(word, "이", "가")
    }

    pub fn object(word: &str) -> String {
        after(word, "을", "를")
    }

    pub fn topic(word: &str) -> String {
        after(word, "은", "는")
    }

    pub fn with(word: &str) -> String {
        after(word, "과", "와")
    }

    pub fn toward(word: &str) -> String {
        match ends(word) {
            Ends::Closed => format!("{word}으로"),
            Ends::Open | Ends::InRieul => format!("{word}로"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Tongue, Words, particle};

    fn hears(wanted: &[&str], speaks: &[Tongue]) -> Tongue {
        let wanted: Vec<String> = wanted.iter().map(|tag| (*tag).to_owned()).collect();
        Tongue::among(&wanted, speaks)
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
        Tongue::English.speak();
        assert_eq!(&*SEARCH, "Search");
    }

    #[test]
    fn a_word_takes_the_particle_its_ending_asks_for() {
        let said = |word: &str| {
            [
                particle::subject(word),
                particle::object(word),
                particle::topic(word),
                particle::with(word),
                particle::toward(word),
            ]
            .join(" ")
        };
        assert_eq!(said("구름"), "구름이 구름을 구름은 구름과 구름으로");
        assert_eq!(said("오리"), "오리가 오리를 오리는 오리와 오리로");
        assert_eq!(said("서울"), "서울이 서울을 서울은 서울과 서울로");
        assert_eq!(said("tech"), "tech가 tech를 tech는 tech와 tech로");
        assert_eq!(said("Kevin"), "Kevin이 Kevin을 Kevin은 Kevin과 Kevin으로");
        assert_eq!(
            said("design"),
            "design이 design을 design은 design과 design으로"
        );
        assert_eq!(particle::subject("engineering"), "engineering이");
        assert_eq!(particle::subject("“구름”"), "“구름”이");
        assert_eq!(particle::toward("T-21"), "T-21로");
        assert_eq!(particle::object("v3"), "v3을");
        assert_eq!(particle::object(""), "를");
    }
}
