//! What a spec asks, judged beside what it draws and by the schema of the program it asks: a
//! question that would draw blanks is refused where it is written.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use serde_json::{Value, json};

use super::messages;
use crate::{Question, judge, misfit, read_whole};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
enum Op {
    Nothing,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
enum Query {
    Tasks { status: String },
    Owned { account: u64 },
    Counts,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Owner {
    account: u64,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Task {
    title: String,
    owner: Option<Owner>,
    tags: Vec<String>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Listed {
    items: Vec<Task>,
    next: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
enum Reply {
    Tasks(Listed),
    Counts(Vec<(String, u64)>),
}

fn board() -> Interface {
    let schema = abi::section::schema::interface::<Op, Query, Reply>("board", &[], &[]);
    Interface::read(&borsh::to_vec(&schema).unwrap()).unwrap()
}

fn asking(question: &Value, elements: &Value) -> String {
    let screen = json!({
        "root": "root",
        "elements": elements,
        "queries": {"/rows": question},
    });
    screen.to_string()
}

fn unfit(question: Value, elements: Value) -> Option<String> {
    let spec = read_whole(&asking(&question, &elements)).unwrap();
    let (path, question) = spec.queries.first_key_value().unwrap();
    misfit(&spec, path, question.as_ref().unwrap(), &board(), Some(7))
}

fn drawn(prop: Value) -> Value {
    json!({"root": {"type": "Text", "props": {"text": prop}}})
}

fn tasks(fields: Value) -> Value {
    let mut question = json!({
        "program": "board",
        "query": {"tasks": {"status": "active"}},
        "at": "/tasks/items",
    });
    let more = fields.as_object().unwrap().clone();
    question.as_object_mut().unwrap().extend(more);
    question
}

fn refused(said: Option<String>, why: &str) {
    assert!(
        said.as_ref().is_some_and(|said| said.contains(why)),
        "{why}: {said:?}"
    );
}

#[test]
fn a_question_its_program_takes_fits_as_its_reader_asks_it() {
    let table = json!({"root": {
        "type": "Table",
        "props": {"columns": ["Task", "Whose"], "rows": {"$state": "/rows"}},
    }});
    let row = json!([{"$item": "title"}, {"$template": "#${owner/account} of ${tags/0}"}]);
    assert_eq!(unfit(tasks(json!({"each": row})), table), None);
    let mine = json!({
        "program": "board",
        "query": {"owned": {"account": "$me"}},
        "at": "/tasks/items/0/title",
    });
    assert_eq!(unfit(mine, drawn(json!({"$state": "/rows"}))), None);
    let counted = json!({"program": "board", "query": "counts", "at": "/counts/1/1"});
    assert_eq!(unfit(counted, drawn(json!({"$state": "/rows"}))), None);
}

#[test]
fn a_query_an_at_or_an_each_the_program_has_not_is_said() {
    let shown = || drawn(json!({"$state": "/rows"}));
    let unknown = tasks(json!({"query": {"task": {"status": "active"}}}));
    refused(unfit(unknown, shown()), "there is no variant named task");
    let unnamed = tasks(json!({"query": {"tasks": {"stage": "active"}}}));
    refused(unfit(unnamed, shown()), "at query");
    refused(
        unfit(tasks(json!({"at": "/tasks/itmes"})), shown()),
        "there is no field itmes",
    );
    let not_a_list = tasks(json!({"at": "/tasks", "each": {"$item": "title"}}));
    refused(unfit(not_a_list, shown()), "each takes a list");
    let misspelt = tasks(json!({"each": [{"$item": "titel"}]}));
    refused(unfit(misspelt, shown()), "there is no field titel");
    let in_a_template = tasks(json!({"each": {"$template": "${title} (${owner/acount})"}}));
    refused(unfit(in_a_template, shown()), "there is no field acount");
}

#[test]
fn what_an_element_reads_of_an_answer_is_what_the_answer_holds() {
    let whole = || tasks(json!({}));
    let deeper = |field: &str| drawn(json!({"$state": format!("/rows/0/{field}")}));
    assert_eq!(unfit(whole(), deeper("title")), None);
    refused(
        unfit(whole(), deeper("titel")),
        "an element reads 0/titel of it",
    );
    let named = || tasks(json!({"each": {"name": {"$item": "title"}, "tag": "task"}}));
    assert_eq!(unfit(named(), deeper("name")), None);
    refused(
        unfit(named(), deeper("title")),
        "which each makes no part of",
    );
}

#[test]
fn what_a_row_reads_of_its_item_is_what_the_answer_holds() {
    let rows = |field: &str, inner: &str| {
        json!({
            "root": {
                "type": "Stack",
                "props": {},
                "repeat": {"statePath": "/rows"},
                "children": ["row", "tags"],
            },
            "row": {"type": "Text", "props": {"text": {"$item": field}}},
            "tags": {
                "type": "Stack",
                "props": {},
                "repeat": {"statePath": {"$item": inner}},
                "children": ["tag"],
            },
            "tag": {"type": "Badge", "props": {"text": {"$item": ""}}},
        })
    };
    assert_eq!(unfit(tasks(json!({})), rows("title", "tags")), None);
    refused(
        unfit(tasks(json!({})), rows("titel", "tags")),
        "there is no field titel",
    );
    refused(
        unfit(tasks(json!({})), rows("title", "tgas")),
        "there is no field tgas",
    );
}

#[test]
fn a_question_that_does_not_read_is_said_by_its_path() {
    let shown = json!({"root": {"type": "Text", "props": {"text": "."}}});
    for (question, why) in [
        (json!("tasks"), "it is an object with a program and a query"),
        (json!({"query": "counts"}), "it names no program"),
        (json!({"program": "board"}), "it asks no query"),
        (tasks(json!({"ech": []})), "it has no field ech"),
        (
            tasks(json!({"at": "tasks"})),
            "its at is a path into the answer",
        ),
        (
            tasks(json!({"each": [{"$state": "/title"}]})),
            "its each reads the item alone",
        ),
        (
            tasks(json!({"each": {"$template": "${/title}"}})),
            "its each reads the item alone",
        ),
    ] {
        let said = messages(&asking(&question, &shown));
        let named = format!("queries /rows: {why}");
        assert!(
            said.iter().any(|said| said.contains(&named)),
            "{named}: {said:?}"
        );
    }
}

#[test]
fn a_question_stands_at_a_place_of_its_own() {
    let counted = json!({"program": "board", "query": "counts"});
    let screen = json!({
        "root": "root",
        "elements": {"root": {"type": "Text", "props": {"text": "."}}},
        "queries": {"rows": counted, "/list/-": counted, "/a": counted, "/a/b": counted},
    });
    let said = messages(&screen.to_string());
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said.contains(&"queries rows: its key is a state path, like /rows".to_owned()));
    let list = "queries /list/-: its key is a state path, like /rows";
    assert!(said.contains(&list.to_owned()), "{said:?}");
    let within = "queries /a/b: it stands within /a, which is answered whole";
    assert!(said.contains(&within.to_owned()), "{said:?}");
}

#[test]
fn what_state_holds_for_an_answer_is_shaped_as_the_answer_and_never_one_readers_own() {
    let said = |question: Value, written: Value| {
        let screen = json!({
            "root": "root",
            "elements": {"root": {"type": "Text", "props": {"text": "."}}},
            "state": {"rows": written},
            "queries": {"/rows": question},
        });
        messages(&screen.to_string())
    };
    let row = || tasks(json!({"each": [{"$item": "title"}, "·"]}));
    assert!(said(row(), json!([["Cut the release", "·"]])).is_empty());
    assert!(said(row(), Value::Null).is_empty());
    for wrong in [
        json!("Cut the release"),
        json!([["Cut the release"]]),
        json!([{"title": 1}]),
    ] {
        let refused = said(row(), wrong.clone());
        let named = "what state holds at its path is not a list of what its each makes";
        assert!(
            refused.iter().any(|said| said.contains(named)),
            "{wrong}: {refused:?}"
        );
    }
    let mine = json!({"program": "board", "query": {"owned": {"account": "$me"}}});
    assert!(said(mine.clone(), Value::Null).is_empty());
    let refused = said(mine, json!({"items": []}));
    let named = "it asks for its reader by $me";
    assert!(
        refused.iter().any(|said| said.contains(named)),
        "{refused:?}"
    );
}

#[test]
fn the_part_an_at_names_is_taken_from_the_reply() {
    let elements = json!({"root": {"type": "Text", "props": {"text": "."}}});
    let counted = json!({"program": "board", "query": "counts", "at": "/counts/1/1"});
    let spec = read_whole(&asking(&counted, &elements)).unwrap();
    let question: &Question = spec.queries["/rows"].as_ref().unwrap();
    let reply = json!({"counts": [["todo", 5], ["active", 37]]});
    assert_eq!(question.part(&reply), Ok(&json!(37)));
    let short = json!({"counts": [["todo", 5]]});
    assert_eq!(
        question.part(&short),
        Err("board answers nothing at /counts/1/1".to_owned())
    );
}

#[test]
fn a_question_names_its_reader_and_the_day_it_is_there_only_as_it_is_asked() {
    let by_the_day = tasks(json!({"query": {"tasks": {"status": "$today"}}}));
    assert_eq!(unfit(by_the_day.clone(), drawn(json!("."))), None);
    let spec = read_whole(&asking(&by_the_day, &drawn(json!(".")))).unwrap();
    let question = spec.queries["/rows"].as_ref().unwrap();
    assert!(question.asks_for_the_day());
    assert!(!question.asks_for_its_reader());
    let asked = question.asked(Some(7), Some("2026-12-31"));
    assert_eq!(asked, json!({"tasks": {"status": "2026-12-31"}}));
}

#[test]
fn a_whole_spec_is_judged_by_its_words_and_by_every_program_it_asks() {
    let judged = |question: Value, elements: Value| {
        let interface_of = |program: &str| match program {
            "board" => Ok(board()),
            _ => Err(format!("no program named {program} runs")),
        };
        let issues = judge(&asking(&question, &elements), Some(7), interface_of).into_iter();
        let said = issues.map(|issue| format!("{}: {}", issue.element, issue.message));
        said.collect::<Vec<_>>()
    };
    assert!(judged(tasks(json!({})), drawn(json!("."))).is_empty());
    let marquee = json!({"root": {"type": "Marquee", "props": {}}});
    let named = judged(tasks(json!({"at": "/tasks/itmes"})), marquee);
    assert_eq!(named.len(), 2, "{named:?}");
    assert!(named[0].starts_with("root: Marquee"), "{named:?}");
    assert!(named[1].starts_with(": queries /rows: "), "{named:?}");
    let nobodys = judged(tasks(json!({"program": "shed"})), drawn(json!(".")));
    assert_eq!(nobodys, [": queries /rows: no program named shed runs"]);
}
