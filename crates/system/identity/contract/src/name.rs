//! How a name is found: whatever its case and its composition, from the start of any of its words
//! or from any letter of a script written without spaces, and the order those found are listed in.
use crate::Face;

pub fn key(name: &str) -> String {
    ::words::fold(name)
}

pub fn words(key: &str) -> impl Iterator<Item = &str> {
    let later = ::words::starts(key).filter(|at| *at > 0);
    std::iter::once(0)
        .chain(later)
        .map(|at| &key[at..])
        .filter(|rest| !rest.is_empty())
}

pub fn has_a_word(name: &str, starts: &str) -> bool {
    words(name).any(|rest| rest.starts_with(starts))
}

pub fn found(
    faces: impl IntoIterator<Item = Face>,
    starts: &str,
    called: impl Fn(&Face) -> String,
) -> Vec<Face> {
    let starts = key(starts);
    let place = |face: &Face| {
        let name = key(&called(face));
        let mut words = words(&name).enumerate();
        let (at, rest) = words.find(|(_, rest)| rest.starts_with(&starts))?;
        Some((rest.to_owned(), at > 0, face.number))
    };
    let faces = faces.into_iter();
    let mut found: Vec<Face> = faces.filter(|face| place(face).is_some()).collect();
    found.sort_by_cached_key(place);
    found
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
        assert!(has_a_word("김철수", "철수"));
    }

    #[test]
    fn a_name_typed_composed_or_not_in_any_case_is_one_name() {
        assert_eq!(key("Re\u{301}mi"), key("r\u{e9}MI"));
    }
}
