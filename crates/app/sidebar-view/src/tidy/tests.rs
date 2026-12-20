//! Tidy's model natively: what an agent's message says to it, the request it sends, and the
//! remove and order edits an answer makes of Desk's rows, with their Undo.
use conversations::{Block, MsgRow, Principal};

use super::{Answer, Heard, Tidying, Undo, first_sentence, heard, item_of, request};
use crate::model::{OpenItem, Rows, Writes, open_key};

fn row(item: &str, place: u64, favourite: bool) -> (String, OpenItem) {
    let row = OpenItem {
        program: "chat".into(),
        item: item.into(),
        title: format!("#{item}"),
        place,
        favourite,
        pushed: false,
    };
    (open_key("chat", item), row)
}

fn desk(rows: &[(&str, u64, bool)]) -> Rows {
    let mut desk = Rows::default();
    for (item, place, favourite) in rows {
        let (key, row) = row(item, *place, *favourite);
        desk.open.insert(key, row);
    }
    desk
}

fn shown(rows: &Rows) -> Vec<String> {
    (rows.shown().into_iter())
        .map(|(_, row)| row.item.clone())
        .collect()
}

fn applied(rows: &mut Rows, writes: &Writes) {
    rows.apply(writes);
}

fn sent(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| open_key("chat", item)).collect()
}

fn said_by(agent: u64, text: &str, blocks: Vec<Block>) -> MsgRow {
    MsgRow {
        text: text.into(),
        blocks,
        ..MsgRow::by(Principal::Account(agent))
    }
}

fn tidy_block(json: &str) -> Block {
    Block::Code {
        lang: Some("desk-tidy".into()),
        text: json.into(),
    }
}

#[test]
fn the_agents_desk_tidy_block_is_its_answer() {
    let message = said_by(
        17,
        "QA is done.",
        vec![tidy_block(r#"{"order": [2], "remove": [1]}"#)],
    );
    assert_eq!(
        heard(&message, 17),
        Some(Heard::Tidy(Answer {
            order: vec![2],
            remove: vec![1],
        }))
    );
}

#[test]
fn words_without_a_tidy_are_heard_as_their_first_sentence() {
    let message = said_by(
        17,
        "Which tasks count as done? I can keep them.",
        Vec::new(),
    );
    assert_eq!(
        heard(&message, 17),
        Some(Heard::Said("Which tasks count as done?".into()))
    );
    let broken = said_by(17, "Here.", vec![tidy_block("not json")]);
    assert_eq!(heard(&broken, 17), Some(Heard::Said("Here.".into())));
}

#[test]
fn only_the_asked_agents_standing_messages_are_heard() {
    let block = vec![tidy_block(r#"{"remove": [1]}"#)];
    let person = said_by(18, "Tidy my Desk.", block.clone());
    assert_eq!(heard(&person, 17), None, "the ask itself is the person's");
    let deleted = MsgRow {
        deleted: true,
        ..said_by(17, "", block)
    };
    assert_eq!(heard(&deleted, 17), None);
}

#[test]
fn the_request_numbers_each_link_from_one() {
    let text = request(&["duck://n/chat/qa".into(), "duck://n/task/9".into()]);
    assert!(text.contains("\n1. duck://n/chat/qa"));
    assert!(text.contains("\n2. duck://n/task/9"));
    assert!(text.contains("```desk-tidy"));
}

#[test]
fn a_row_key_reads_back_as_its_program_and_item() {
    let key = open_key("ducktape-industries/task", "1723");
    assert_eq!(
        item_of(&key),
        Some(("ducktape-industries/task".into(), "1723".into()))
    );
    assert_eq!(item_of("noticed"), None);
}

#[test]
fn the_record_reads_back_as_it_was_kept() {
    let tidying = Tidying {
        ask: "tidy-01".into(),
        agent: 17,
        quickchat: Some(9),
        sent: sent(&["a", "b"]),
    };
    let value = tidying.value().expect("a record encodes");
    let text: String = borsh::from_slice(&value).expect("a record is text");
    assert_eq!(Tidying::read(&text), Some(tidying));
}

#[test]
fn an_answer_removes_and_reorders_the_unstarred_rows() {
    let mut rows = desk(&[
        ("star", 0, true),
        ("a", 1, false),
        ("b", 2, false),
        ("c", 3, false),
    ]);
    let answer = Answer {
        order: vec![3, 1],
        remove: vec![2],
    };
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &answer);
    applied(&mut rows, &writes);
    assert_eq!(shown(&rows), ["star", "c", "a"]);
}

#[test]
fn rows_the_answer_leaves_out_follow_the_ordered_ones_as_they_were() {
    let mut rows = desk(&[
        ("a", 1, false),
        ("b", 2, false),
        ("c", 3, false),
        ("d", 4, false),
    ]);
    let answer = Answer {
        order: vec![4],
        remove: Vec::new(),
    };
    let writes = rows.tidied(&sent(&["a", "b", "c", "d"]), &answer);
    applied(&mut rows, &writes);
    assert_eq!(shown(&rows), ["d", "a", "b", "c"]);
}

#[test]
fn an_answer_never_touches_a_row_starred_removed_or_unsent_since_the_ask() {
    let mut rows = desk(&[("a", 1, true), ("c", 3, false), ("new", 4, false)]);
    let answer = Answer {
        order: vec![2, 5, 4, 1],
        remove: vec![1, 2, 9, 0],
    };
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &answer);
    assert_eq!(
        writes.dropped,
        Vec::<String>::new(),
        "a starred row, a row gone since and numbers past the list stay as they are"
    );
    applied(&mut rows, &writes);
    assert_eq!(shown(&rows), ["a", "c", "new"], "no removed row comes back");
}

#[test]
fn undo_puts_back_what_the_tidy_changed() {
    let mut rows = desk(&[("a", 1, false), ("b", 2, false), ("c", 3, false)]);
    let answer = Answer {
        order: vec![3],
        remove: vec![1],
    };
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &answer);
    let undo = Undo::before(&rows, &writes, 17);
    applied(&mut rows, &writes);
    let undo = undo.left(&rows);
    assert_eq!(undo.removed, 1);
    applied(&mut rows, &undo.writes());
    assert_eq!(shown(&rows), ["a", "b", "c"]);
}

#[test]
fn undo_outlives_retitles_and_its_own_echo_but_not_a_later_move() {
    let mut rows = desk(&[("a", 1, false), ("b", 2, false)]);
    let answer = Answer {
        order: vec![2, 1],
        remove: Vec::new(),
    };
    let writes = rows.tidied(&sent(&["a", "b"]), &answer);
    let undo = Undo::before(&rows, &writes, 17);
    applied(&mut rows, &writes);
    let undo = undo.left(&rows);
    let (a, b) = (open_key("chat", "a"), open_key("chat", "b"));
    let now_b = rows.open[&b].clone();
    assert!(
        undo.outlives(&b, None, Some(&now_b)),
        "its own edit read back"
    );
    let retitled = OpenItem {
        title: "renamed".into(),
        ..now_b.clone()
    };
    assert!(undo.outlives(&b, Some(&now_b), Some(&retitled)));
    let (other, other_row) = row("x", 9, false);
    assert!(
        !undo.outlives(&other, None, Some(&other_row)),
        "a row added after"
    );
    let moved = OpenItem {
        place: 7,
        ..rows.open[&a].clone()
    };
    assert!(!undo.outlives(&a, rows.open.get(&a), Some(&moved)));
}

#[test]
fn a_first_sentence_stops_at_its_mark_or_line() {
    assert_eq!(first_sentence("  Done. More."), "Done.");
    assert_eq!(first_sentence("first line\nsecond"), "first line");
    assert_eq!(first_sentence("no mark"), "no mark");
}
