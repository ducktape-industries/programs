//! The device's search of a message. Match words across its whole text. A lone tag asks for that
//! tag, not a prefix of another, and links and code have no tags.
use messaging_trait::text::tag_ranges;
use messaging_trait::{Block, Mark, every_block, plain_text};
use words::{Budget, fold, search_terms, wanted};

pub(super) fn matching(text: &str) -> impl Fn(&[Block]) -> bool {
    let tag = text
        .trim()
        .strip_prefix('#')
        .filter(|tag| !tag.is_empty() && !tag.contains(char::is_whitespace))
        .map(|tag| fold(tag.trim_start_matches('#')));
    let terms = search_terms(text);
    let words = wanted(&terms).ok();
    move |blocks| {
        if let Some(tag) = &tag {
            let mut spans = every_block(blocks).flat_map(Block::spans);
            return spans.any(|span| {
                let skipped = span
                    .marks
                    .iter()
                    .any(|m| matches!(m, Mark::Link(_) | Mark::Code));
                !skipped
                    && tag_ranges(&span.text)
                        .into_iter()
                        .any(|(_, label)| fold(label) == *tag)
            });
        }
        let Some(words) = &words else { return false };
        let flat = fold(&plain_text(blocks));
        terms.iter().all(|term| flat.contains(term.as_str()))
            && words.held_by(&flat, &mut Budget::of_a_page())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use messaging_trait::parse_message;

    #[test]
    fn a_local_search_keeps_the_word_boundaries_and_tags_of_find() {
        let has = |asked: &str, said: &str| matching(asked)(&parse_message(said));
        assert!(has("CAFÉ op", "the **cafe\u{301}** opens"));
        assert!(!has("cafe op", "the café opens"));
        assert!(!has("car op", "the cart opens"));
        assert!(has("인덱스", "검색인덱스는 지웠다"));
        assert!(has("#CAT", "a #cat"));
        assert!(!has("#cat", "a #catalog, `#cat`"));
        assert!(!has("#cat", "[#cat](https://cats.test)"));
        assert!(has("boat noon", "The boat leaves.\n\nMeet at noon."));
    }
}
