//! Tidy's model natively: what an agent's message says to it, the request it sends, and the
//! remove and group edits an answer makes of Desk's rows, with their Undo.
use conversations::{Block, MsgRow, Principal};

use super::{Answer, Group, Heard, Tidying, Undo, first_sentence, heard, item_of, request};
use crate::model::{OpenItem, Rows, Writes, open_key};

fn row(item: &str, place: u64, favourite: bool) -> (String, OpenItem) {
    let row = OpenItem {
        program: "chat".into(),
        item: item.into(),
        title: format!("#{item}"),
        place,
        favourite,
        pushed: false,
        group: None,
    };
    (open_key("chat", item), row)
}

fn grouped(rows: &[(&str, u64, Option<&str>)]) -> Rows {
    let mut desk = Rows::default();
    for (item, place, group) in rows {
        let (key, row) = row(item, *place, false);
        let group = group.map(str::to_owned);
        desk.open.insert(key, OpenItem { group, ..row });
    }
    desk
}

fn groups_of(rows: &Rows) -> Vec<(String, Option<String>)> {
    (rows.shown().into_iter())
        .map(|(_, row)| (row.item.clone(), row.group.clone()))
        .collect()
}

fn answer(json: &str) -> Answer {
    serde_json::from_str(json).expect("an answer reads")
}

fn in_group(item: &str, group: Option<&str>) -> (String, Option<String>) {
    (item.to_owned(), group.map(str::to_owned))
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
        vec![tidy_block(
            r#"{"groups": [{"name": "Release", "rows": [2]}], "remove": [1]}"#,
        )],
    );
    assert_eq!(
        heard(&message, 17),
        Some(Heard::Tidy(Answer {
            groups: Some(vec![Group {
                name: "Release".into(),
                rows: vec![2],
            }]),
            remove: vec![1],
        }))
    );
}

#[test]
fn an_answer_in_the_shape_before_groups_still_reads_and_only_removes() {
    let message = said_by(
        17,
        "Done.",
        vec![tidy_block(r#"{"order": [2], "remove": [1]}"#)],
    );
    assert_eq!(
        heard(&message, 17),
        Some(Heard::Tidy(Answer {
            groups: None,
            remove: vec![1],
        }))
    );
    let mut rows = grouped(&[("a", 1, None), ("b", 2, Some("Release")), ("c", 3, None)]);
    let old = answer(r#"{"order": [3, 2], "remove": [1]}"#);
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &old);
    rows.apply(&writes);
    assert_eq!(
        groups_of(&rows),
        [in_group("b", Some("Release")), in_group("c", None)],
        "the order is not followed and the groups stay"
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
fn the_request_numbers_each_link_from_one_with_its_group() {
    let text = request(&[
        ("duck://n/chat/qa".into(), None),
        ("duck://n/task/9".into(), Some("Release".into())),
    ]);
    assert!(text.contains("\n1. duck://n/chat/qa\n"));
    assert!(text.contains("\n2. duck://n/task/9 (group: Release)"));
    assert!(text.contains("```desk-tidy"));
    assert!(!text.contains("\"order\""), "Tidy asks for no order");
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
fn an_answer_removes_rows_and_groups_the_rest_keeping_desks_order() {
    let mut rows = desk(&[
        ("star", 0, true),
        ("a", 1, false),
        ("b", 2, false),
        ("c", 3, false),
        ("d", 4, false),
    ]);
    let tidy = answer(
        r#"{"groups": [{"name": "Release", "rows": [4, 1]}, {"name": "Review", "rows": [2]}], "remove": [3]}"#,
    );
    let writes = rows.tidied(&sent(&["a", "b", "c", "d"]), &tidy);
    applied(&mut rows, &writes);
    assert_eq!(
        groups_of(&rows),
        [
            in_group("star", None),
            in_group("a", Some("Release")),
            in_group("d", Some("Release")),
            in_group("b", Some("Review")),
        ],
        "a group shows at its first row's place, its rows in Desk's order"
    );
}

#[test]
fn groups_are_the_whole_new_grouping_of_the_rows_sent() {
    let mut rows = grouped(&[
        ("a", 1, Some("Old")),
        ("b", 2, Some("Old")),
        ("new", 3, Some("Kept")),
    ]);
    let tidy = answer(r#"{"groups": [{"name": "Release", "rows": [2]}]}"#);
    let writes = rows.tidied(&sent(&["a", "b"]), &tidy);
    applied(&mut rows, &writes);
    assert_eq!(
        groups_of(&rows),
        [
            in_group("a", None),
            in_group("b", Some("Release")),
            in_group("new", Some("Kept")),
        ],
        "a sent row in no group leaves its group; a row not sent keeps its own"
    );
}

#[test]
fn a_group_whose_name_is_blank_or_runs_over_lines_is_ignored_whole() {
    let mut rows = grouped(&[("a", 1, Some("Old")), ("b", 2, None), ("c", 3, None)]);
    let tidy = answer(
        r#"{"groups": [{"name": "  ", "rows": [1]}, {"name": "two\nlines", "rows": [2]}, {"name": "  Release ", "rows": [3, 2]}]}"#,
    );
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &tidy);
    applied(&mut rows, &writes);
    assert_eq!(
        groups_of(&rows),
        [
            in_group("a", None),
            in_group("b", Some("Release")),
            in_group("c", Some("Release")),
        ],
        "names are trimmed, and a row of an ignored group joins a later group naming it, or none"
    );
}

#[test]
fn an_answer_never_touches_a_row_starred_removed_or_unsent_since_the_ask() {
    let mut rows = desk(&[("a", 1, true), ("c", 3, false), ("new", 4, false)]);
    let tidy = answer(
        r#"{"groups": [{"name": "Release", "rows": [2, 5, 4, 1]}], "remove": [1, 2, 9, 0]}"#,
    );
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &tidy);
    assert_eq!(
        writes.dropped,
        Vec::<String>::new(),
        "a starred row, a row gone since and numbers past the list stay as they are"
    );
    applied(&mut rows, &writes);
    assert_eq!(
        groups_of(&rows),
        [
            in_group("a", None),
            in_group("c", None),
            in_group("new", None)
        ],
        "no removed row comes back and the starred row joins no group"
    );
}

#[test]
fn undo_puts_back_what_the_tidy_changed() {
    let mut rows = grouped(&[("a", 1, None), ("b", 2, Some("Old")), ("c", 3, None)]);
    let before = groups_of(&rows);
    let tidy = answer(r#"{"groups": [{"name": "Release", "rows": [3]}], "remove": [1]}"#);
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &tidy);
    let undo = Undo::before(&rows, &writes, 17);
    applied(&mut rows, &writes);
    let undo = undo.left(&rows);
    assert_eq!(undo.removed, 1);
    applied(&mut rows, &undo.writes());
    assert_eq!(groups_of(&rows), before);
    assert_eq!(shown(&rows), ["a", "b", "c"]);
}

#[test]
fn undo_outlives_retitles_and_its_own_echo_but_not_a_later_move() {
    let mut rows = desk(&[("a", 1, false), ("b", 2, false)]);
    let tidy = answer(r#"{"groups": [{"name": "Release", "rows": [2, 1]}]}"#);
    let writes = rows.tidied(&sent(&["a", "b"]), &tidy);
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
    let regrouped = OpenItem {
        group: Some("Other".into()),
        ..rows.open[&a].clone()
    };
    assert!(
        !undo.outlives(&a, rows.open.get(&a), Some(&regrouped)),
        "a row moved to another group since"
    );
}

#[test]
fn a_first_sentence_stops_at_its_mark_or_line() {
    assert_eq!(first_sentence("  Done. More."), "Done.");
    assert_eq!(first_sentence("first line\nsecond"), "first line");
    assert_eq!(first_sentence("no mark"), "no mark");
}
