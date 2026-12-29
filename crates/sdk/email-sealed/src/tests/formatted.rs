//! Letters as people type them, and what a mail carries of each.
use email_contract::{Goes, Letter, Person};

use super::*;
use crate::opening::written_here;

fn file(name: &str, content_type: &str) -> File {
    File {
        name: name.into(),
        content_type: content_type.into(),
        bytes: name.into(),
    }
}

fn says(typed: &str, files: Vec<File>) -> Says {
    formatted(&parts(typed, &files), files)
}

const TYPED: &str = "# Build 7\nHello **Dana**,\nit is [here](https://example.com/7).\n\n\
    1. one\n2. two\n\n![The chart](chart.png)\n\n> Which?\n> This?\n>\n> Or?\n\n\
    ```\na\n\n![b](chart.png)\n```\nBye";

#[test]
fn a_letter_goes_as_a_page_with_its_pictures_and_as_the_same_words() {
    let attached = file("notes.pdf", "application/pdf");
    let says = says(
        TYPED,
        vec![file("chart.png", "image/png"), attached.clone()],
    );
    let text = "Build 7\n\nHello Dana,\nit is here <https://example.com/7>.\n\n1. one\n2. two\n\n\
        [The chart]\n\n> Which?\n> This?\n>\n> Or?\n\na\n\n![b](chart.png)\n\nBye";
    assert_eq!(says.text, text);
    let goes: Vec<Goes> = says.files.iter().map(File::goes).collect();
    assert_eq!(
        goes,
        [Goes::Page, Goes::Picture("picture-1"), Goes::Attached]
    );

    let letter = Letter {
        from: Person::default(),
        to: Vec::new(),
        cc: Vec::new(),
        subject: String::new(),
        text: says.text,
        answers: None,
        refers: Vec::new(),
        files: says.files,
    };
    let page = letter.page().unwrap();
    assert!(page.contains("Hello <strong>Dana</strong>,<br>"), "{page}");
    let read = written_here(letter);
    assert_eq!(read.files, [attached]);
    assert_eq!(read.pictures.len(), 1);
    assert_eq!(read.pictures[0].file, file("chart.png", "image/png"));
    assert_eq!(read.page.pictures().collect::<Vec<_>>(), ["picture-1"]);
    let last = Piece::Said(Block::Paragraph(prose_of("Bye")));
    assert_eq!(read.page.own.last(), Some(&last));
}

fn prose_of(words: &str) -> Text {
    let mut text = Text::default();
    text.push(words, Marks::default());
    text
}

#[test]
fn a_line_that_names_no_picture_of_the_letter_is_words() {
    let notes = file("notes.pdf", "application/pdf");
    for typed in [
        "![The notes](notes.pdf)",
        "![The chart](chart.png)",
        "![](notes.pdf",
    ] {
        let says = says(typed, vec![notes.clone()]);
        assert_eq!(says.text, typed);
        assert_eq!(says.files[1..], *std::slice::from_ref(&notes));
    }
}

#[test]
fn files_alone_go_with_no_page() {
    let notes = vec![file("notes.pdf", "application/pdf")];
    let says = says(" \n", notes.clone());
    assert_eq!((says.text.as_str(), says.files), ("", notes));
}

#[test]
fn code_left_open_ends_where_a_picture_stands() {
    let chart = file("chart.png", "image/png");
    let parts = [
        Part::Words("```\nls"),
        Part::Picture(0, "The chart"),
        Part::Words("Bye **all**"),
    ];
    let says = formatted(&parts, vec![chart]);
    assert_eq!(says.text, "ls\n\n[The chart]\n\nBye all");
}

#[test]
fn a_letter_that_went_is_typed_again_as_its_writer_typed_it() {
    let typed = "# Build 7\n\nHello **Dana**,\nit is [here](https://example.com/7).\n\n\
        1. one\n  - under\n2. two\n\n> Which?\n> This?\n>\n> Or?\n\n```\na\n\nb\n```\n\nBye";
    let says = says(typed, Vec::new());
    let page = File::goes(&says.files[0]) == Goes::Page;
    assert!(page, "{:?}", says.files);
    let html = std::str::from_utf8(&says.files[0].bytes).unwrap();
    let page = mail::page::read([html]).unwrap();
    let blocks = page.own.iter().map(|piece| match piece {
        Piece::Said(block) => block.clone(),
        Piece::Picture { .. } => panic!("no picture stands in it"),
    });
    let again = conversations_contract::document::typed(&blocks.collect::<Vec<_>>());
    assert_eq!(again, typed);
}
