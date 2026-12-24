//! How a name is found: whatever its case and its composition, from the start of any of its words.
use unicode_normalization::UnicodeNormalization;

pub fn key(name: &str) -> String {
    name.nfc().collect::<String>().to_lowercase()
}

pub fn words(key: &str) -> impl Iterator<Item = &str> {
    let after_break = key
        .char_indices()
        .filter(|(_, c)| matches!(c, ' ' | '-' | '_' | '.' | '/'))
        .map(|(at, c)| at + c.len_utf8());
    std::iter::once(0)
        .chain(after_break)
        .map(|at| &key[at..])
        .filter(|rest| !rest.is_empty())
}

pub fn has_a_word(name: &str, starts: &str) -> bool {
    words(name).any(|rest| rest.starts_with(starts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_by_the_start_of_each_of_its_words() {
        let words: Vec<&str> = words("ada lovelace-king.jr").collect();
        assert_eq!(
            words,
            ["ada lovelace-king.jr", "lovelace-king.jr", "king.jr", "jr"]
        );
        assert!(has_a_word("ada lovelace", "love"));
        assert!(!has_a_word("ada lovelace", "ace"));
    }

    #[test]
    fn a_name_typed_composed_or_not_in_any_case_is_one_name() {
        assert_eq!(key("Re\u{301}mi"), key("r\u{e9}MI"));
    }
}
