//! What a terminal shows of another person's words and names.
use clap::CommandFactory as _;
use conversations_contract::message::Attachment;

use crate::cli::{Cli, entry, line};
use crate::folders::Entry;
use crate::rooms::{Line, Said};
use crate::stop::typed;

fn said(said: Said) -> Line {
    Line {
        seq: 7,
        time: 1_800_000_000_000,
        who: "Bo".into(),
        said,
        files: Vec::new(),
        replies: 0,
    }
}

#[test]
fn every_command_reads_its_arguments() {
    Cli::command().debug_assert();
}

#[test]
fn a_message_stands_under_who_said_it_and_when() {
    let shown = line(&said(Said::Words("See you\nat 9".into())));
    assert_eq!(shown, "7 2027-01-15T08:00Z Bo: See you\n    at 9\n");
    let shown = line(&Line {
        replies: 2,
        ..said(Said::Unopened)
    });
    let unopened = "7 2027-01-15T08:00Z Bo: (does not open on this computer)  [2 replies]\n";
    assert_eq!(shown, unopened);
}

#[test]
fn a_file_stands_under_the_words_it_came_with_by_its_number() {
    let file = |name: &str| Attachment {
        path: String::new(),
        snapshot: [0; 32],
        name: name.into(),
        size: 3,
        content_type: String::new(),
    };
    let with_files = |words: &str| Line {
        files: vec![file("map.png"), file("a\nb.txt")],
        ..said(Said::Words(words.into()))
    };
    let shown = line(&with_files("Look"));
    let files = "[file 1: map.png, 3 bytes]\n    [file 2: a\u{fffd}b.txt, 3 bytes]\n";
    assert_eq!(shown, format!("7 2027-01-15T08:00Z Bo: Look\n    {files}"));
    let shown = line(&with_files(""));
    assert_eq!(shown, format!("7 2027-01-15T08:00Z Bo: {files}"));
}

#[test]
fn no_name_or_word_of_another_person_moves_the_terminal() {
    let message = Line {
        who: "B\u{1b}[2Jo".into(),
        ..said(Said::Words("clear\u{1b}]0;x\u{7}".into()))
    };
    let file = Entry {
        path: "/home/1/a\nb\u{1b}[2J".into(),
        size: Some(3),
    };
    for shown in [line(&message), entry(&file)] {
        let moves = |c: char| c.is_control() && !['\n', '\t'].contains(&c);
        assert!(!shown.contains(moves), "{shown:?}");
        assert_eq!(shown.lines().count(), 1);
    }
}

#[test]
fn a_command_that_is_named_takes_a_path_with_spaces_whole() {
    assert_eq!(typed("/home/Ada/plan.md"), "/home/Ada/plan.md");
    let spaced = typed("/home/Ada Park/Bo's list.md");
    assert_eq!(spaced, r"'/home/Ada Park/Bo'\''s list.md'");
}
