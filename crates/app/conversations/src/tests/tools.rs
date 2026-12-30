//! What the agents' tools read of a conversation: a page of messages and a thread as the JSON they
//! show, and a search held to its bound of bytes with every hit still within reach.
use ::program::Error;
use serde_json::{Value, json};

use super::*;
use crate::tool::{MessagesArgs, SearchArgs, ThreadArgs, ToolQuery};

fn tool(talk: &Talk, tool: ToolQuery) -> Result<(Value, bool), Error> {
    match crate::Conversations::query(&talk.reads(), Query::Tool(tool))? {
        Reply::Tool {
            json,
            found_nothing,
        } => {
            assert!(json.len() <= 32_768, "returned {} bytes", json.len());
            Ok((serde_json::from_str(&json).unwrap(), found_nothing))
        }
        other => panic!("Tool answered {other:?}"),
    }
}

fn messages(limit: Option<u64>, cursor: &Value) -> ToolQuery {
    ToolQuery::Messages(MessagesArgs {
        resource: room(GENERAL),
        limit,
        cursor: cursor.as_str().map(str::to_owned),
    })
}

fn of(answer: &Value, list: &str, field: &str) -> Vec<Value> {
    let rows = answer[list].as_array().unwrap();
    rows.iter().map(|row| row[field].clone()).collect()
}

fn searching(text: &str) -> SearchArgs {
    let Resource { program, kind, .. } = room(GENERAL);
    SearchArgs {
        text: text.into(),
        program,
        kind,
        id: None,
        called: "room".into(),
        around: None,
        limit: None,
        cursor: None,
    }
}

fn found(talk: &Talk, args: SearchArgs) -> Value {
    tool(talk, ToolQuery::Search(args)).unwrap().0
}

fn snippets(answer: &Value) -> Value {
    json!(of(answer, "hits", "snippets"))
}

fn newest_first(newest: u64, oldest: u64) -> Vec<Value> {
    (oldest..=newest).rev().map(Value::from).collect()
}

#[test]
fn messages_read_the_newest_first_and_a_cursor_reads_on() {
    let mut talk = Talk::with_room(Posting::Anyone);
    for n in 1..=22 {
        talk.post(&ADA, &format!("p{n}"), &format!("post {n}"), None);
    }
    let (newest, _) = tool(&talk, messages(None, &Value::Null)).unwrap();
    assert_eq!(of(&newest, "messages", "seq"), newest_first(22, 3));
    assert_eq!(newest["messages"][0]["text"], "post 22");
    let (older, _) = tool(&talk, messages(None, &newest["next"])).unwrap();
    assert_eq!(of(&older, "messages", "seq"), newest_first(2, 1));
    assert_eq!(older["next"], Value::Null);
    let (two, _) = tool(&talk, messages(Some(2), &Value::Null)).unwrap();
    assert_eq!(of(&two, "messages", "seq"), newest_first(22, 21));
    let refused = tool(&talk, messages(Some(0), &Value::Null)).unwrap_err();
    assert!(refused.to_string().contains("from 1"), "{refused}");
}

#[test]
fn a_reaction_names_who_gave_it_and_a_message_shows_its_newest_reply() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "d1", "the badges are in the drawer", None);
    talk.post(&ADA, "d2", "nothing said here", None);
    talk.post(&BO, "r1", "thanks", Some(1));
    let asks = format!("which drawer? {}", "x".repeat(300));
    talk.post(&BO, "r2", &asks, Some(1));
    talk.ok(&BO, react(1, "👍", true));
    let (answer, _) = tool(&talk, messages(None, &Value::Null)).unwrap();
    let [quiet, asked] = answer["messages"].as_array().unwrap().as_slice() else {
        panic!("{answer}")
    };
    assert!(quiet.get("newest_reply").is_none(), "{quiet}");
    let newest = &asked["newest_reply"];
    let by_bo = json!([{ "emoji": "👍", "count": 1, "by": [newest["author"]] }]);
    assert_eq!(asked["reactions"], by_bo);
    assert_ne!(asked["author"], newest["author"]);
    let text = newest["text"].as_str().unwrap();
    assert!(
        text.starts_with("which drawer?") && text.ends_with('…'),
        "{text}"
    );
}

#[test]
fn a_thread_reads_its_root_with_a_linked_word_as_markdown_and_its_replies() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let said = "read [this](https://www.cisa.gov/joint-statement)";
    talk.post(&ADA, "root", said, None);
    talk.post(&BO, "reply", "done", Some(1));
    let thread = ThreadArgs {
        resource: room(GENERAL),
        root: 1,
        cursor: None,
    };
    let (answer, _) = tool(&talk, ToolQuery::Thread(thread)).unwrap();
    assert_eq!(answer["root"]["text"], said);
    assert_eq!(answer["replies"][0]["text"], "done");
    assert_eq!(answer["replies"][0]["reply_to"], 1);
}

#[test]
fn a_search_answers_the_sentences_holding_each_word_and_the_place_of_each_hit() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.open_room("random", Posting::Anyone);
    talk.post(&ADA, "s1", "the ferry leaves at noon", None);
    talk.post(&BO, "s2", "unrelated words", None);
    let long = "Long post first. Then a second Ferry at NOON. And more after.";
    talk.post(&ADA, "s3", long, None);
    talk.ok(&BO, post("random", "s4", "no ferry before noon", None));

    let everywhere = found(&talk, searching("ferry noon"));
    assert_eq!(
        of(&everywhere, "hits", "room"),
        ["random", GENERAL, GENERAL]
    );
    let in_general = SearchArgs {
        id: Some(GENERAL.into()),
        ..searching("ferry noon")
    };
    let sentences = json!([
        ["Then a second Ferry at NOON."],
        ["the ferry leaves at noon"]
    ]);
    assert_eq!(snippets(&found(&talk, in_general.clone())), sentences);
    let around = SearchArgs {
        text: "ferry".into(),
        around: Some(3),
        ..in_general
    };
    let bytes = json!([["nd Ferry at"], ["he ferry le"]]);
    assert_eq!(snippets(&found(&talk, around)), bytes);

    let another_kind = SearchArgs {
        kind: "page".into(),
        ..searching("ferry leaves")
    };
    let whole = &found(&talk, another_kind)["hits"][0]["room"];
    assert_eq!(*whole, format!("/{}", key(GENERAL)));

    let (none, found_nothing) = tool(&talk, ToolQuery::Search(searching("submarine"))).unwrap();
    assert!(found_nothing && none["hits"] == json!([]), "{none}");
}

#[test]
fn a_search_pages_through_every_hit_whatever_its_limit() {
    let mut talk = Talk::with_room(Posting::Anyone);
    for n in 1..=22 {
        talk.post(&ADA, &format!("f{n}"), &format!("ferry {n}"), None);
    }
    let limited = |limit| SearchArgs {
        limit,
        ..searching("ferry")
    };
    let twenty = newest_first(22, 3);
    for limit in [None, Some(20), Some(u64::MAX)] {
        let page = found(&talk, limited(limit));
        assert_eq!(of(&page, "hits", "seq"), twenty, "{limit:?}");
    }
    let two = found(&talk, limited(Some(2)));
    assert_eq!(of(&two, "hits", "seq"), newest_first(22, 21));
    let on = SearchArgs {
        cursor: two["next"].as_str().map(str::to_owned),
        ..searching("ferry")
    };
    let rest = found(&talk, on);
    assert_eq!(of(&rest, "hits", "seq"), newest_first(20, 1));
    assert_eq!(rest["next"], Value::Null);
    let none = tool(&talk, ToolQuery::Search(limited(Some(0)))).unwrap_err();
    assert!(none.to_string().contains("from 1"), "{none}");
}

#[test]
fn a_search_ends_its_page_before_its_bytes_do_and_skips_no_hit() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "small", "ferry oldest", None);
    let repeated = "ferry \"\\\t😀 ".repeat(3000);
    for n in 1..=24 {
        talk.post(
            &ADA,
            &format!("l{n}"),
            &format!("ferry {n} {repeated}"),
            None,
        );
    }
    let mut cursor = Value::Null;
    let mut seen = Vec::new();
    for page in 0..25 {
        let bytes = if page == 1 { 0 } else { u64::MAX };
        let answer = found(
            &talk,
            SearchArgs {
                around: Some(bytes),
                cursor: cursor.as_str().map(str::to_owned),
                ..searching("ferry")
            },
        );
        let hits = answer["hits"].as_array().unwrap();
        assert!(!hits.is_empty(), "a page goes on");
        assert!(page > 0 || hits.len() < 20, "the first page is cut");
        for hit in hits {
            let held = hit["snippets"].to_string();
            assert!(held.len() <= 4096 && held.contains("ferry"), "{held}");
            assert_eq!(hit["snippets_truncated"], hit["seq"] != 1);
        }
        seen.extend(of(&answer, "hits", "seq"));
        cursor = answer["next"].clone();
        if cursor.is_null() {
            break;
        }
    }
    assert_eq!(seen, newest_first(25, 1));
}

#[test]
fn a_huge_sentence_is_shown_around_its_late_match() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let text = format!("{}ferry 마지막", "unrelated 🦆 ".repeat(12_000));
    talk.post(&ADA, "late", &text, None);
    let hit = &found(&talk, searching("ferry"))["hits"][0];
    assert_eq!(hit["snippets_truncated"], true);
    let held = hit["snippets"].to_string();
    assert!(
        held.len() <= 4096 && held.contains("ferry 마지막"),
        "{held}"
    );
}

#[test]
fn a_search_whose_cursor_alone_is_too_long_is_refused() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let term = "x".repeat(20_000);
    for id in ["long1", "long2"] {
        talk.post(&ADA, id, &term, None);
    }
    let refused = tool(&talk, ToolQuery::Search(searching(&term))).unwrap_err();
    assert!(refused.to_string().contains("metadata"), "{refused}");
}
