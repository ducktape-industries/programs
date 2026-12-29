use ::conversations::{Block, Mark, Span};

use super::heard_text;

const STATEMENT: &str = "https://www.cisa.gov/joint-statement";

fn linked(text: &str, url: &str) -> Span {
    Span {
        text: text.into(),
        marks: vec![Mark::Link(url.into())],
    }
}

#[test]
fn a_link_reads_as_markdown_and_the_rest_as_conversations_flattens_it() {
    let blocks = vec![
        Block::Paragraph(vec![
            Span::plain("let's talk about "),
            linked("this", STATEMENT),
            Span::plain(" today"),
        ]),
        Block::Code {
            lang: None,
            text: "cargo test".into(),
        },
    ];
    assert_eq!(
        heard_text(&blocks),
        format!("let's talk about [this]({STATEMENT}) today cargo test")
    );
    let unlinked = vec![
        Block::Paragraph(vec![Span::plain("no links")]),
        Block::Divider,
        Block::Quote(vec![Span::plain("quoted")]),
    ];
    assert_eq!(
        heard_text(&unlinked),
        ::conversations::plain_text(&unlinked)
    );
}

#[test]
fn a_bare_link_reads_as_its_address_and_one_link_over_marked_spans_as_one_link() {
    let bold = Span {
        text: "joint".into(),
        marks: vec![Mark::Bold, Mark::Link(STATEMENT.into())],
    };
    let blocks = vec![Block::Paragraph(vec![
        bold,
        linked(" statement", STATEMENT),
        Span::plain(" and "),
        linked("https://example.org", "https://example.org"),
        Span::plain(" or "),
        linked("mina@example.org", "mailto:mina@example.org"),
        Span::plain(", "),
        linked("me", "mailto:mina@example.org"),
    ])];
    assert_eq!(
        heard_text(&blocks),
        format!(
            "[joint statement]({STATEMENT}) and https://example.org or mina@example.org, \
             [me](mailto:mina@example.org)"
        )
    );
}

#[test]
fn links_in_quotes_and_folded_details_read_as_markdown() {
    let blocks = vec![
        Block::Quote(vec![linked("source", "https://a.example")]),
        Block::Details {
            summary: vec![linked("more", "https://b.example")],
            blocks: vec![Block::Paragraph(vec![linked("deep", "https://c.example")])],
        },
    ];
    assert_eq!(
        heard_text(&blocks),
        "[source](https://a.example) [more](https://b.example) [deep](https://c.example)"
    );
}
