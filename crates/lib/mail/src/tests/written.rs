//! A letter written as a page and as text, and the page read again.
use super::*;
use crate::page::read;

fn plain_words(words: &str) -> Text {
    let mut text = Text::default();
    text.push(words, Marks::default());
    text
}

fn paragraph(words: &str) -> Block {
    Block::Paragraph(plain_words(words))
}

fn item(marker: Marker, body: Vec<Block>) -> Block {
    Block::Item(marker, body)
}

fn letter() -> Vec<Piece> {
    let sign = |sign: &str| Marker::Sign(sign.into());
    let mut words = plain_words("The ");
    let bold = Marks {
        bold: true,
        italic: true,
        ..Marks::default()
    };
    let link = Marks {
        link: Some("https://example.com/7?a=1&b=2".into()),
        ..Marks::default()
    };
    words.push("build & <log>", bold);
    words.push("\nis ", Marks::default());
    words.push("here", link);
    let row = |row: [&str; 2]| row.map(plain_words).to_vec();
    let under = vec![paragraph("one"), item(sign("•"), vec![paragraph("under")])];
    let said = |block| Piece::Said(block);
    vec![
        said(Block::Heading(2, plain_words("Build 7"))),
        said(Block::Paragraph(words)),
        said(item(sign("3."), under)),
        said(item(sign("4."), vec![paragraph("two")])),
        Piece::Picture {
            id: "picture-1".into(),
            words: "The \"chart\"".into(),
        },
        said(item(Marker::Task { done: true }, vec![paragraph("sent")])),
        said(item(Marker::Task { done: false }, vec![paragraph("read")])),
        said(Block::Quote(vec![paragraph("Which?"), paragraph("This?")])),
        said(Block::Code("rust".into(), "if a < b {\n    1\n}".into())),
        said(Block::Rule),
        said(Block::Table(vec![
            row(["Build", "Size"]),
            row(["7", "12 MB"]),
        ])),
    ]
}

#[test]
fn a_letter_written_as_a_page_reads_as_it_was_said() {
    let page = read([written(&letter())]).unwrap();
    assert_eq!(page.own, letter());
    assert!(page.quoted.is_empty());
}

#[test]
fn a_letter_written_as_text_says_it_all() {
    let said = "Build 7\n\nThe build & <log>\nis here <https://example.com/7?a=1&b=2>\n\n\
        3. one\n   • under\n4. two\n\n[The \"chart\"]\n\n☑ sent\n☐ read\n\n> Which?\n>\n> This?\n\n\
        if a < b {\n    1\n}\n\n---\n\nBuild | Size\n7 | 12 MB";
    assert_eq!(plain(&letter()), said);
}

#[test]
fn a_link_that_opens_nothing_outside_is_words_alone() {
    let link = |to: &str| Marks {
        link: Some(to.into()),
        ..Marks::default()
    };
    let mut words = Text::default();
    words.push("the task", link("duck://here/task/7"));
    words.push(" by ", Marks::default());
    words.push("Dana", link("mailto:dana@example.com"));
    let said = [Piece::Said(Block::Paragraph(words))];
    assert_eq!(plain(&said), "the task by Dana <dana@example.com>");
    let page = written(&said);
    assert!(page.contains("<p>the task by <a href=\"mailto:dana@example.com\">Dana</a></p>"));
    assert!(!page.contains("duck:"));
}
