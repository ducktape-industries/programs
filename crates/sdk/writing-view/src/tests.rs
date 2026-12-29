use super::*;

const EDITOR: &str = "letter/editor";

// The host's word that the writer selected `cursor`: the text stands.
fn selects(writing: &mut Writing, cursor: Range<usize>) {
    let heard = writing.changed(&wire::TextChange {
        generation: writing.generation(),
        revision: 1,
        edit: None,
        text: writing.text(),
        cursor: cursor.into(),
        preedit: None,
        tokens: writing.tokens(),
        marks: Some(writing.marks()),
        by: Some(wire::ChangedBy::Hand),
    });
    assert!(heard.is_some(), "a word on the field's own document");
}

fn written(text: &str, selection: Range<usize>) -> Writing {
    let mut writing = Writing::default();
    writing.holds(text, Vec::new());
    selects(&mut writing, selection);
    writing
}

/// What the host makes of `asked`: each edit names its place in the text the view knows, and is carried over the ones
/// put in before it.
fn made(text: &str, asked: &[wire::WidgetCommand]) -> (String, usize) {
    let mut whole = text.to_owned();
    let mut caret = 0;
    let mut put: Vec<(usize, isize)> = Vec::new();
    for ask in asked {
        let wire::WidgetCommand::Replace {
            range,
            text,
            cursor,
            ..
        } = ask
        else {
            panic!("not a replace: {ask:?}")
        };
        let range = range.range();
        let before = put.iter().filter(|(at, _)| *at <= range.start);
        let moved: isize = before.map(|(_, by)| by).sum();
        let to = |at: usize| at.checked_add_signed(moved).expect("a place in the text");
        whole.replace_range(to(range.start)..to(range.end), text);
        caret = to(cursor.start as usize);
        put.push((range.start, text.len() as isize - range.len() as isize));
    }
    (whole, caret)
}

#[test]
fn a_press_makes_the_lines_of_the_selection_a_list_and_the_same_press_words_again() {
    let writing = written("milk\n\n  tea\nbread", 2..13);
    let listed = made(&writing.text(), &writing.press(EDITOR, Format::List));
    assert_eq!(listed, ("- milk\n\n  - tea\n- bread".to_owned(), 19));
    let writing = written(&listed.0, 2..19);
    assert!(writing.formats().contains(&Format::List));
    let words = made(&listed.0, &writing.press(EDITOR, Format::List));
    assert_eq!(words, ("milk\n\n  tea\nbread".to_owned(), 13));
    let empty = written("", 0..0);
    let begun = made("", &empty.press(EDITOR, Format::List));
    assert_eq!(begun, ("- ".to_owned(), 2));
}

#[test]
fn a_press_names_the_words_a_link_and_leaves_the_caret_where_its_address_goes() {
    let writing = written("see the plan", 4..12);
    let linked = made(&writing.text(), &writing.press(EDITOR, Format::Link));
    assert_eq!(linked, ("see [the plan]()".to_owned(), 15));
}

#[test]
fn lines_picked_as_code_are_a_block_and_the_words_of_one_line_are_not() {
    let writing = written("run ls now", 4..6);
    let one = made(&writing.text(), &writing.press(EDITOR, Format::Code)).0;
    assert_eq!(one, "run `ls` now");
    let writing = written("ls\npwd", 0..6);
    let lines = made(&writing.text(), &writing.press(EDITOR, Format::Code)).0;
    assert_eq!(lines, "```\nls\npwd\n```");
}

#[test]
fn cells_pasted_stand_as_a_table_on_lines_of_their_own_and_in_code_as_they_are() {
    const CELLS: &str = "Item\tPrice\r\nTape\t3\r\n";
    const TABLE: &str = "| Item | Price |\n| --- | --- |\n| Tape | 3 |\n";
    let pastes = |text: &str, at: usize| {
        let writing = written(text, at..at);
        let asked = writing.paste(EDITOR, CELLS).expect("one edit");
        made(text, &[asked])
    };
    assert_eq!(pastes("", 0), (TABLE.to_owned(), TABLE.len()));
    assert_eq!(
        pastes("so:\n", 4),
        (format!("so:\n{TABLE}"), 4 + TABLE.len())
    );
    let beside = format!("so: \n{TABLE}this");
    assert_eq!(pastes("so: this", 4), (beside, 5 + TABLE.len()));
    let (in_code, _) = pastes("```\n\n```", 4);
    assert_eq!(in_code, "```\nItem\tPrice\nTape\t3\n\n```");
}

#[test]
fn a_frame_is_asked_for_only_where_more_than_the_text_moved() {
    let mut writing = written("a **b** c", 9..9);
    let before = writing.drawn();
    selects(&mut writing, 8..8);
    assert_eq!(writing.drawn(), before, "the caret among plain words");
    selects(&mut writing, 4..4);
    assert_ne!(writing.drawn(), before, "the caret in bold words");
}

#[test]
fn a_writing_is_kept_as_its_field_is_and_reads_what_was_kept_of_a_field() {
    let field = TextField::new("a **b**");
    let kept = serde_json::to_value(&field).unwrap();
    let writing: Writing = serde_json::from_value(kept.clone()).unwrap();
    assert_eq!(writing.text(), "a **b**");
    assert_eq!(serde_json::to_value(&writing).unwrap(), kept);
}

#[test]
fn words_part_at_the_caret_and_behind_the_markup_it_stands_within() {
    for (text, selection, parts) in [
        ("Hello there", 5..5, 5..5),
        ("Hello there", 5..11, 5..11),
        ("a **bold** word", 6..6, 10..10),
        ("a **bold** word", 2..10, 2..10),
        ("a **bold** word", 0..6, 10..10),
        ("> quoted\nnot", 4..4, 8..8),
        ("```\nlet a\nlet b\n```\nbye", 9..9, 19..19),
        ("```\nlet a", 9..9, 9..9),
    ] {
        assert_eq!(
            written(text, selection.clone()).parts_at(),
            parts,
            "{text:?} {selection:?}"
        );
    }
}
