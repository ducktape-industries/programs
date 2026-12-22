//! What search and tags read out of a message, at read time: its flat
//! text and its `#tags`.
pub(crate) use conversations_contract::tag_ranges;
#[cfg(test)]
pub(crate) use conversations_contract::{around_matches, sentences_holding};

use crate::{Block, Mark};

pub(crate) use words::fold;
pub use words::search_terms;

pub fn tags(blocks: &[Block]) -> Vec<String> {
    let spans = crate::every_block(blocks).flat_map(Block::spans);
    let mut out: Vec<String> = Vec::new();
    for span in spans.filter(|span| {
        !span
            .marks
            .iter()
            .any(|m| matches!(m, Mark::Link(_) | Mark::Code))
    }) {
        for label in span_tags(&span.text) {
            if !out.contains(&label) {
                out.push(label);
            }
        }
    }
    out
}

pub(crate) fn tag_label(text: &str) -> String {
    fold(text.trim_start_matches('#'))
}

fn span_tags(text: &str) -> Vec<String> {
    tag_ranges(text)
        .into_iter()
        .map(|(_, body)| tag_label(body))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_message;

    #[test]
    fn tags_open_at_a_word_boundary_outside_code_and_links() {
        let blocks = parse_message("#Ship it, #ship ##no a#no /#no &#no #café\n```\n#code\n```");
        assert_eq!(tags(&blocks), ["ship", "café"]);
        let linked = parse_message("[#x](https://x) #y");
        assert_eq!(tags(&linked), ["y"]);
        assert_eq!(tag_ranges("é #Ship, a#no"), [(3..8, "Ship")]);
    }

    #[test]
    fn a_search_shows_the_sentences_holding_its_terms_or_the_bytes_around_each_match() {
        let text = "The ferry left. Nothing here! Is NOON late? noon again";
        let terms = search_terms("ferry noon");
        assert_eq!(
            sentences_holding(text, &terms),
            ["The ferry left.", "Is NOON late?", "noon again"]
        );
        assert_eq!(
            around_matches(text, &terms, 2),
            ["e ferry l", "s NOON l", "? noon a"]
        );
        assert_eq!(
            around_matches("ab ferry noon cd", &terms, 3),
            ["ab ferry noon cd"]
        );
        assert_eq!(
            around_matches("é ferry", &search_terms("ferry"), 2),
            ["é ferry"]
        );
        assert_eq!(
            sentences_holding("v1.2 is out. Ship it", &search_terms("ship")),
            ["Ship it"]
        );
        assert_eq!(around_matches("ΟΔΟΣ", &search_terms("οδος"), 3), ["ΟΔΟΣ"]);
        assert_eq!(sentences_holding("ΟΔΟΣ", &search_terms("οδος")), ["ΟΔΟΣ"]);
    }
}
