use super::*;
use crate::{CitationSource, parse_message};

fn source() -> Citation {
    Citation {
        reference: "turn1view1".into(),
        source: Some(CitationSource {
            title: "Documentation".into(),
            url: "https://docs.example/source".into(),
        }),
    }
}

#[test]
fn a_recorded_unresolved_reference_is_not_a_link() {
    let blocks = parse_message("Source correction. \u{e200}cite\u{e202}turn1view1\u{e201}");
    let Block::Citations(citations) = blocks.last().unwrap() else {
        panic!()
    };
    assert_eq!(
        citations,
        &[Citation {
            reference: "turn1view1".into(),
            source: None
        }]
    );
    assert_eq!(
        crate::plain_text(&blocks),
        "Source correction. [1] [1] Source unavailable"
    );
    assert_eq!(normalize(&blocks, &[]), blocks);
}

#[test]
fn supplied_sources_resolve_only_the_matching_reference() {
    let blocks = parse_message("First [^turn1view1], again [^turn1view1], other [^turn1search2].");
    let blocks = normalize(&blocks, &[source()]);
    let Block::Citations(citations) = blocks.last().unwrap() else {
        panic!()
    };
    assert_eq!(citations[0], source());
    assert_eq!(citations[1].reference, "turn1search2");
    assert_eq!(citations[1].source, None);
    assert_eq!(normalize(&blocks, &[]), blocks);
}

#[test]
fn code_keeps_its_literal_citation_syntax() {
    let text = "`[^turn1view1]`\n```text\n\u{e200}cite\u{e202}turn1view1\u{e201}\n```";
    let blocks = parse_message(text);
    assert!(
        !blocks
            .iter()
            .any(|block| matches!(block, Block::Citations(_)))
    );
}

#[test]
fn edits_keep_sources_for_retained_references_and_drop_removed_ones() {
    let before = normalize(
        &parse_message("One [^turn1view1] and [^gone]."),
        &[source()],
    );
    let edited = normalize(&parse_message("Still [^turn1view1]."), &sources(&before));
    assert_eq!(sources(&edited), vec![source()]);
    let removed = normalize(&parse_message("No references now."), &sources(&before));
    assert!(sources(&removed).is_empty());
}

#[test]
fn native_groups_number_each_distinct_reference_in_reading_order() {
    let blocks = parse_message(
        "Text \u{e200}cite\u{e202}first\u{e202}second\u{e201}, then \u{e200}cite\u{e202}first\u{e201}.",
    );
    let Block::Paragraph(spans) = &blocks[0] else {
        panic!()
    };
    assert_eq!(
        spans
            .iter()
            .map(|span| span.text.as_str())
            .collect::<String>(),
        "Text [1][2], then [1]."
    );
    assert_eq!(sources(&blocks).len(), 2);
}

#[test]
fn a_new_explicit_source_replaces_the_old_source_for_a_retained_reference() {
    let mut changed = source();
    changed.source.as_mut().unwrap().url = "https://docs.example/updated".into();
    let edited = normalize(&parse_message("Changed [^turn1view1]."), &[changed.clone()]);
    assert_eq!(sources(&normalize(&edited, &[source()])), vec![changed]);
}

#[test]
fn malformed_literal_footnotes_do_not_hide_later_provider_references() {
    for prefix in ["Literal [^] then ", "Literal [^ then "] {
        let text = format!("{prefix}a sourced statement. \u{e200}cite\u{e202}turn1view1\u{e201}");
        let blocks = normalize(&parse_message(&text), &[source()]);
        assert_eq!(sources(&blocks), vec![source()]);
        let plain = crate::plain_text(&blocks);
        assert!(plain.starts_with(prefix));
        assert!(!plain.contains('\u{e200}'));
    }
}
