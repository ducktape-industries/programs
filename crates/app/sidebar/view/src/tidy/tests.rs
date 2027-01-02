//! Tidy's model natively: what an agent's message says to it, the request it sends, and the
//! remove and group edits an answer makes of Desk's rows, with their Undo.
use messaging_trait::{Block, Message, Principal, Resource};
use question_view::Opened;

use super::{
    Answer, End, Group, Heard, Sent, Tidied, Tidying, Undo, first_sentence, heard, item_of,
    request, said_first, sentence,
};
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

fn said_by(agent: u64, text: &str, blocks: Vec<Block>) -> Message {
    Message {
        blocks: std::iter::once(Block::paragraph(text))
            .chain(blocks)
            .collect(),
        ..Message::by(Principal::Account(agent))
    }
}

fn ninth() -> Opened {
    Opened {
        at: Resource::new("acme/talks", "talk", "9"),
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
                folded: None,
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
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &[], &old, &Default::default());
    rows.apply(&writes);
    assert_eq!(
        groups_of(&rows),
        [in_group("b", Some("Release")), in_group("c", None)],
        "the order is not followed and the groups stay"
    );
}

#[test]
fn words_without_a_tidy_are_heard_as_their_first_sentence_and_a_broken_block_as_unread() {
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
    assert!(
        matches!(heard(&broken, 17), Some(Heard::Unread(_))),
        "a block that does not read ends the ask as unread, not as words"
    );
}

#[test]
fn only_the_asked_agents_standing_messages_are_heard() {
    let block = vec![tidy_block(r#"{"remove": [1]}"#)];
    let person = said_by(18, "Tidy my Desk.", block.clone());
    assert_eq!(heard(&person, 17), None, "the ask itself is the person's");
    let deleted = Message {
        deleted: true,
        ..said_by(17, "", block)
    };
    assert_eq!(heard(&deleted, 17), None);
}

#[test]
fn the_request_numbers_each_link_from_one_with_its_group() {
    let row = |link: &str, called: Option<&str>, group: Option<&str>| Sent {
        link: link.into(),
        called: called.map(str::to_owned),
        group: group.map(str::to_owned),
    };
    let rows = [
        row("duck://n/chat/qa", None, None),
        row("duck://n/quickchat/5", Some("The [signup]\n form"), None),
        row("duck://n/quickchat/1", Some(" "), Some("Later")),
        row("duck://n/task/9", None, Some("Release")),
    ];
    let text = request(None, &rows);
    assert!(text.starts_with("Tidy my Desk. These are its unstarred rows"));
    assert!(
        !text.contains("folded"),
        "with nothing said nothing is folded"
    );
    assert!(text.contains("\n1. duck://n/chat/qa\n"));
    assert!(text.contains("\n2. [The (signup) form](duck://n/quickchat/5)\n"));
    assert!(text.contains("\n3. duck://n/quickchat/1 (group: Later)\n"));
    assert!(text.contains("\n4. duck://n/task/9 (group: Release)"));
    assert!(text.contains("```desk-tidy"));
    assert!(!text.contains("\"order\""), "Tidy asks for no order");
    assert!(
        text.contains("Your first message here is the answer"),
        "the agent is told its first message ends the ask"
    );
    let said = request(Some("Releases only"), &rows);
    assert_eq!(
        said.lines().next(),
        Some("Tidy my Desk: Releases only"),
        "the quickchat is named by what was said"
    );
    assert!(said.contains("```desk-tidy") & said.contains("\"folded\": true"));
    assert!(said.ends_with("\n4. duck://n/task/9 (group: Release)"));
}

#[test]
fn what_is_said_is_one_line_and_the_last_three_are_kept_newest_first() {
    assert_eq!(
        sentence("  Releases \n only "),
        Some("Releases only".into())
    );
    assert_eq!(sentence("  \n"), None, "blank says nothing");
    let before = ["b", "a", "c"].map(str::to_owned).to_vec();
    assert_eq!(said_first("a", before.clone()), ["a", "b", "c"]);
    assert_eq!(said_first("d", before), ["d", "b", "a"]);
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
        talk: Some(ninth()),
        sent: sent(&["a", "b"]),
        groups: vec![None, Some("Release".into())],
        open_when_asked: [open_key("chat", "a")].into(),
        said: Some("Releases only".into()),
    };
    let value = tidying.value().expect("a record encodes");
    let text: String = borsh::from_slice(&value).expect("a record is text");
    assert_eq!(Tidying::read(&text), Some(tidying));
    let tidied = Tidied {
        ask: Some("tidy-1".into()),
        agent: 17,
        talk: Some(ninth()),
        said: Some("Releases only".into()),
        end: End::Said("Which rows are done?".into()),
    };
    let value = tidied.value().expect("an end encodes");
    let text: String = borsh::from_slice(&value).expect("an end is text");
    assert_eq!(Tidied::read(&text), Some(tidied));
    let stopped = r#"{"ask": "tidy-1", "agent": 17, "end": "Stopped"}"#;
    assert_eq!(
        Tidied::read(stopped).map(|tidied| tidied.end),
        Some(End::Stopped)
    );
    let before_its_talk = r#"{"agent": 17, "end": {"Said": "Which rows are done?"}}"#;
    assert_eq!(
        Tidied::read(before_its_talk).map(|tidied| tidied.talk),
        Some(None),
        "an end kept before it named what its ask opened still reads, naming none"
    );
    assert_eq!(
        Tidied::read(before_its_talk).map(|tidied| tidied.ask),
        Some(None),
        "nor its ask, so it has nothing left to tell"
    );
    let undo = r#"{"removed": 0, "before": [], "left": {}}"#;
    let before_words = format!(r#"{{"agent": 17, "quickchat": 9, "end": {{"Applied": {undo}}}}}"#);
    assert_eq!(
        Tidied::read(&before_words).map(|tidied| tidied.said),
        Some(None),
        "a tidy kept before words and folds still reads"
    );
    let refused = r#"{"agent": 17, "end": {"Refused": "ducktape-industries/quickchat"}}"#;
    assert_eq!(
        Tidied::read(refused),
        None,
        "a refusal an earlier sidebar kept is let go"
    );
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
    let writes = rows.tidied(
        &sent(&["a", "b", "c", "d"]),
        &[],
        &tidy,
        &Default::default(),
    );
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
fn an_open_row_the_answer_removes_stays_in_its_group() {
    let mut rows = grouped(&[("a", 1, Some("Old")), ("b", 2, Some("Old"))]);
    let tidy = answer(r#"{"groups": [], "remove": [1, 2]}"#);
    let open = [rows.key("chat", "a")].into();
    let writes = rows.tidied(&sent(&["a", "b"]), &[], &tidy, &open);
    applied(&mut rows, &writes);
    assert_eq!(groups_of(&rows), [in_group("a", Some("Old"))]);
}

#[test]
fn a_row_the_person_grouped_after_asking_stays_as_they_left_it() {
    let mut rows = grouped(&[
        ("a", 1, None),
        ("b", 2, Some("Mine")),
        ("c", 3, Some("Mine")),
    ]);
    let tidy = answer(r#"{"groups": [{"name": "Release", "rows": [1, 2]}], "remove": [3]}"#);
    let as_asked = [None, None, None];
    let writes = rows.tidied(
        &sent(&["a", "b", "c"]),
        &as_asked,
        &tidy,
        &Default::default(),
    );
    applied(&mut rows, &writes);
    assert_eq!(
        groups_of(&rows),
        [
            in_group("a", Some("Release")),
            in_group("b", Some("Mine")),
            in_group("c", Some("Mine")),
        ]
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
    let writes = rows.tidied(&sent(&["a", "b"]), &[], &tidy, &Default::default());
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
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &[], &tidy, &Default::default());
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
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &[], &tidy, &Default::default());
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
    let writes = rows.tidied(&sent(&["a", "b", "c"]), &[], &tidy, &Default::default());
    let undo = Undo::of(&rows, &writes);
    applied(&mut rows, &writes);
    assert_eq!(undo.removed, 1);
    applied(&mut rows, &undo.writes());
    assert_eq!(groups_of(&rows), before);
    assert_eq!(shown(&rows), ["a", "b", "c"]);
}

#[test]
fn an_answer_folds_the_groups_it_names_and_undo_puts_every_fold_back() {
    let mut rows = grouped(&[
        ("a", 1, None),
        ("b", 2, Some("Old")),
        ("c", 3, Some("Shut")),
        ("d", 4, Some("Shut")),
    ]);
    rows.folded_groups = ["Old", "Shut"].map(str::to_owned).into();
    let folds_of = |rows: &Rows| rows.folded_groups.iter().cloned().collect::<Vec<_>>();
    let tidy = answer(
        r#"{"groups": [
            {"name": "Later", "rows": [1, 2], "folded": true},
            {"name": "Shut", "rows": [3], "folded": false},
            {"name": "Gone", "rows": [4], "folded": true}
        ], "remove": [4]}"#,
    );
    let writes = rows.tidied(
        &sent(&["a", "b", "c", "d"]),
        &[],
        &tidy,
        &Default::default(),
    );
    let undo = Undo::of(&rows, &writes);
    applied(&mut rows, &writes);
    assert_eq!(
        folds_of(&rows),
        ["Later"],
        "a group left without a row keeps no fold"
    );
    applied(&mut rows, &undo.writes());
    assert_eq!(folds_of(&rows), ["Old", "Shut"]);
}

#[test]
fn a_group_whose_fold_the_answer_leaves_out_stays_as_it_was() {
    let mut rows = grouped(&[("a", 1, Some("Shut")), ("b", 2, None)]);
    rows.folded_groups = ["Shut".to_owned()].into();
    let tidy = answer(r#"{"groups": [{"name": "Shut", "rows": [1, 2]}]}"#);
    let writes = rows.tidied(&sent(&["a", "b"]), &[], &tidy, &Default::default());
    applied(&mut rows, &writes);
    assert!(rows.folded_groups.contains("Shut"));
}

#[test]
fn undo_stands_through_retitles_but_not_a_row_added_moved_or_regrouped_since() {
    let mut rows = desk(&[("a", 1, false), ("b", 2, false)]);
    let tidy = answer(r#"{"groups": [{"name": "Release", "rows": [2, 1]}]}"#);
    let writes = rows.tidied(&sent(&["a", "b"]), &[], &tidy, &Default::default());
    let undo = Undo::of(&rows, &writes);
    applied(&mut rows, &writes);
    assert!(undo.stands(&rows), "Desk as the tidy left it");
    let (a, b) = (open_key("chat", "a"), open_key("chat", "b"));
    if let Some(row) = rows.open.get_mut(&b) {
        row.title = "renamed".into();
    }
    assert!(undo.stands(&rows), "a retitle moves nothing");
    let (other, other_row) = row("x", 9, false);
    rows.open.insert(other.clone(), other_row);
    assert!(!undo.stands(&rows), "a row added after");
    rows.open.remove(&other);
    if let Some(row) = rows.open.get_mut(&a) {
        row.group = Some("Other".into());
    }
    assert!(!undo.stands(&rows), "a row moved to another group after");
    if let Some(row) = rows.open.get_mut(&a) {
        row.group = Some("Release".into());
        row.place = 7;
    }
    assert!(!undo.stands(&rows), "a row moved after");
}

#[test]
fn a_first_sentence_stops_at_its_mark_or_line() {
    assert_eq!(first_sentence("  Done. More."), "Done.");
    assert_eq!(first_sentence("first line\nsecond"), "first line");
    assert_eq!(first_sentence("no mark"), "no mark");
}
