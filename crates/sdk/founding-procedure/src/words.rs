//! The language the pack speaks: each sentence is written in both where it is said, and the languages
//! the founder reads choose between them once, as the founding starts. Words that came from elsewhere
//! (a refusal, a provider's error) stay as they came, under a Korean sentence for who reads Korean.

use std::fmt::Display;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tongue {
    #[default]
    English,
    Korean,
}

const ENGLISH: &str = "en";
const KOREAN: &str = "ko";

impl Tongue {
    pub fn among(languages: &[String]) -> Self {
        match abi::locale::pick(languages, ENGLISH, &[KOREAN]) {
            KOREAN => Self::Korean,
            _ => Self::English,
        }
    }

    pub fn languages(self) -> Vec<String> {
        let tag = match self {
            Self::English => ENGLISH,
            Self::Korean => KOREAN,
        };
        vec![tag.to_owned()]
    }

    pub fn say(self, english: impl Into<String>, korean: impl Into<String>) -> String {
        match self {
            Self::English => english.into(),
            Self::Korean => korean.into(),
        }
    }

    pub fn fault(self, korean: impl Display, why: impl Display) -> String {
        self.say(why.to_string(), format!("{korean}: {why}"))
    }
}

#[cfg(test)]
mod tests {
    use super::Tongue;

    fn reads(tags: &[&str]) -> Tongue {
        let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
        Tongue::among(&tags)
    }

    #[test]
    fn the_first_language_the_pack_speaks_is_its_founders() {
        assert_eq!(reads(&["ko-KR", "en-US"]), Tongue::Korean);
        assert_eq!(reads(&["ja", "ko"]), Tongue::Korean);
        assert_eq!(reads(&["en-GB", "ko"]), Tongue::English);
        assert_eq!(reads(&["ja"]), Tongue::English);
        assert_eq!(reads(&[]), Tongue::English);
        for tongue in [Tongue::English, Tongue::Korean] {
            assert_eq!(Tongue::among(&tongue.languages()), tongue);
        }
    }
}
