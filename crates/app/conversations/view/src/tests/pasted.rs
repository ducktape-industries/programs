//! What is pasted over a message being written: words stay words where a picture of them came along, a sheet's
//! cells as a table, and files are attached, also where the clipboard says no more than where they stand.
use super::staged_pictures::{chips, reads_the_device, under};
use super::*;
use view::methods::{ClipboardFiles, Pasted, Picked};

const CELLS: &str = "Item\tPrice\nTape\t3";
const TABLE: &str = "| Item | Price |\n| --- | --- |\n| Tape | 3 |\n";

/// How many files the draft holds and what is written in it, after a paste of `text` beside a file `name`.
fn pastes(text: &'static str, name: &'static str) -> (usize, String) {
    let (mut cx, view, _) = open_on(Talk::new(), reads_the_device);
    cx.host().handle::<ClipboardFiles>(move |()| {
        let file = Picked {
            file: 3,
            name: name.into(),
            size: 3,
        };
        Ok(Pasted {
            files: vec![file],
            text: text.into(),
        })
    });
    let draft = under(&view, None);
    let editor = format!("{}/editor", draft.key());
    cx.simulate_field_key(&editor, "ctrl-v");
    cx.run_until_parked();
    let written = cx.field_text(&editor).unwrap_or_default();
    (chips(&view, &draft).len(), written)
}

#[test]
fn words_win_over_a_picture_of_them_and_files_are_attached() {
    assert_eq!(pastes(CELLS, "image.png"), (0, TABLE.to_owned()));
    assert_eq!(pastes("", "image.png"), (1, String::new()));
    let named = pastes("/home/ada/notes.pdf", "notes.pdf");
    assert_eq!(named, (1, String::new()));
}
