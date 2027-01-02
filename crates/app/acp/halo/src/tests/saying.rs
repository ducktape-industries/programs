use model_wire::{Event, Stop, Usage};

use super::told;
use crate::said::{Answer, SignIns};

const TOKEN: &str = "gd29.a0AfB_byC4dEfGhIjKlMnOpQrStUvWxYz";
const LASTING: &str = "7//0gAbCdEfGhIjKlMnOpQrStUv";

fn sign_ins() -> SignIns {
    SignIns::beginning(["gd29.", "7//0", "gd-key-", ""].map(str::to_owned))
}

fn answer() -> Answer {
    Answer::without(sign_ins())
}

fn one_that_hides() -> Answer {
    let mut answer = answer();
    answer.hides();
    answer
}

fn over(answer: &mut Answer) -> Vec<Event> {
    answer.over("default", Stop::EndTurn, Usage::default());
    answer.unsaid(usize::MAX)
}

#[test]
fn a_sign_in_is_taken_out_wherever_it_stands_and_what_only_begins_like_one_stays() {
    let taken_out = "(a sign-in, taken out)";
    let said = format!("token={TOKEN}, then {LASTING}\nend");
    let shown_as = format!("token={taken_out}, then {taken_out}\nend");
    assert_eq!(sign_ins().masked(&said), shown_as);
    assert_eq!(SignIns::default().masked(&said), said);
    for stays in [
        "gd29. is how one begins",
        "7//0 of 3",
        "gd-key-x",
        "정원 7//0",
        "",
    ] {
        assert_eq!(sign_ins().masked(stays), stays);
    }
}

#[test]
fn a_sign_in_that_comes_in_pieces_is_taken_out_and_other_words_are_not_kept_waiting() {
    let mut answer = answer();
    answer.words("The token is ");
    assert_eq!(told(&answer.unsaid(9)), ["words: The token is "]);
    let (first, rest) = TOKEN.split_at(3);
    for piece in [first, rest] {
        answer.words(piece);
        assert_eq!(answer.unsaid(9), []);
    }
    answer.words(" and 오늘은 비가");
    let said = answer.unsaid(9);
    let [Event::Delta { index: 1, text }] = said.as_slice() else {
        panic!("one block grows: {said:?}");
    };
    assert_eq!(text, "(a sign-in, taken out) and 오늘은 비가");
}

#[test]
fn each_block_stands_at_a_place_of_its_own_after_the_one_a_turn_begins_with() {
    let mut answer = answer();
    answer.thoughts("Which bed? ");
    answer.words("I look ");
    answer.words("first.");
    answer.step("s1", "read", "beds.md");
    answer.stepped("s1", "completed");
    answer.stepped("s1", "completed");
    answer.call("7-01".into(), "post".into(), r#"{"text":"hi"}"#);
    answer.words("Done.");
    let events = over(&mut answer);
    let places = events.iter().filter_map(|event| match event {
        Event::Block { index, .. } => Some(*index),
        _ => None,
    });
    assert_eq!(places.collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    assert_eq!(
        told(&events),
        [
            "thoughts: Which bed? ",
            "words: I look first.",
            r#"step read: {"title":"beds.md"}"#,
            r#"done: {"status":"completed","tool_use_id":"s1","type":"step_result"}"#,
            r#"call post: {"text":"hi"}"#,
            "words: Done.",
            "over: EndTurn",
        ]
    );
}

#[test]
fn a_step_still_open_at_the_end_is_closed_so_nobody_takes_it_for_going_on() {
    let mut answer = answer();
    answer.step("s1", "execute", &format!("curl -H {TOKEN} example.org"));
    answer.step_unwritten("s2", "execute", "Terminal");
    answer.breaks_off("(This was cut off.)");
    let said = told(&over(&mut answer));
    assert_eq!(
        said,
        [
            r#"step execute: {"title":"curl -H (a sign-in, taken out) example.org"}"#,
            r#"step execute: {"title":"Terminal"}"#,
            r#"done: {"status":"failed","tool_use_id":"s1","type":"step_result"}"#,
            r#"done: {"status":"failed","tool_use_id":"s2","type":"step_result"}"#,
            "words: \n\n(This was cut off.)",
            "over: EndTurn",
        ]
    );
}

#[test]
fn words_behind_a_step_are_said_behind_it_though_nobody_said_what_the_step_does() {
    let mut answer = answer();
    answer.step_unwritten("s1", "execute", "Terminal");
    answer.words("The beds are done.");
    let said = told(&over(&mut answer));
    assert_eq!(
        said,
        [
            r#"step execute: {"title":"Terminal"}"#,
            "words: The beds are done.",
            r#"done: {"status":"failed","tool_use_id":"s1","type":"step_result"}"#,
            "over: EndTurn",
        ]
    );
}

#[test]
fn a_message_right_behind_another_is_a_paragraph_of_its_own() {
    let mut answer = answer();
    answer.words_of(Some("m1"), "The beds ");
    answer.words_of(Some("m1"), "are done.");
    answer.words_of(Some("m2"), "The roses stand.");
    answer.thoughts("And the shed?");
    answer.words_of(Some("m3"), "The shed is shut.");
    answer.step("s1", "read", "beds.md");
    answer.words_of(Some("m4"), "All is well.");
    answer.words_of(None, " Good night.");
    let said = told(&over(&mut answer));
    let words: Vec<&str> = said
        .iter()
        .filter_map(|line| line.strip_prefix("words: "))
        .collect();
    assert_eq!(
        words,
        [
            "The beds are done.\n\nThe roses stand.",
            "\n\nThe shed is shut.",
            "All is well. Good night.",
        ]
    );
}

#[test]
fn what_is_cut_short_says_how_much_of_it_is_not_shown() {
    assert_eq!(sign_ins().shown("rm -rf beds", 20), "rm -rf beds");
    let cut = sign_ins().shown("rm -rf beds; rm -rf shed", 11);
    assert_eq!(cut, "rm -rf beds… (13 more letters are not shown)");
}

#[test]
fn one_that_hides_says_what_kind_each_step_was_and_its_answer_whole_once_it_is_done() {
    let mut answer = one_that_hides();
    answer.thoughts("Which bed? ");
    answer.words("I look in the list.");
    answer.step("s1", "search", "dry beds near me");
    answer.stepped("s1", "completed");
    answer.step_unwritten("s2", "fetch", "Browser");
    answer.written("s2", Some("https://harbor.example/?q=dry"));
    answer.stepped("s2", "failed");
    answer.step("s3", "find a dry bed", "beds.md");
    answer.call("7-01".into(), "post".into(), r#"{"text":"hi"}"#);
    let (first, rest) = TOKEN.split_at(3);
    for piece in ["Bed 3 is dry. ", first, rest] {
        answer.words(piece);
    }
    assert_eq!(
        told(&answer.unsaid(usize::MAX)),
        [
            r#"step search: {"hidden":true,"title":"Search for something"}"#,
            r#"done: {"status":"completed","tool_use_id":"s1","type":"step_result"}"#,
            r#"step fetch: {"hidden":true,"title":"Open something on the web"}"#,
            r#"done: {"status":"failed","tool_use_id":"s2","type":"step_result"}"#,
            r#"step other: {"hidden":true,"title":"Take another kind of step"}"#,
            r#"call post: {"text":"hi"}"#,
        ]
    );
    assert_eq!(
        told(&over(&mut answer)),
        [
            r#"done: {"status":"failed","tool_use_id":"s3","type":"step_result"}"#,
            "words: Bed 3 is dry. (a sign-in, taken out)",
            "over: EndTurn",
        ]
    );
}

#[test]
fn what_one_that_hides_wrote_during_a_step_is_its_answer_only_where_it_wrote_nothing_after() {
    let ends = |after: &str| {
        let mut answer = one_that_hides();
        answer.step("s1", "read", "beds.md");
        answer.words("Bed 3 is dry.");
        answer.stepped("s1", "completed");
        answer.words(after);
        told(&over(&mut answer)).split_off(2)
    };
    assert_eq!(ends(""), ["words: Bed 3 is dry.", "over: EndTurn"]);
    assert_eq!(ends("Bed 4 is."), ["words: Bed 4 is.", "over: EndTurn"]);
}

#[test]
fn one_that_hides_says_no_word_it_wrote_before_it_broke_off_or_stopped_as_it_was_asked() {
    let mut answer = one_that_hides();
    answer.words("I look in the list.");
    answer.breaks_off("(This was cut off.)");
    let cut = ["words: \n\n(This was cut off.)", "over: EndTurn"];
    assert_eq!(told(&over(&mut answer)), cut);
    let mut answer = one_that_hides();
    answer.words("Bed 3 is dry.");
    answer.over("default", Stop::ToolUse, Usage::default());
    assert_eq!(told(&answer.unsaid(usize::MAX)), ["over: ToolUse"]);
}

#[test]
fn from_when_it_hides_nothing_that_was_not_out_yet_leaves() {
    let mut answer = answer();
    answer.thoughts("Which bed? ");
    let out = told(&answer.unsaid(usize::MAX));
    assert_eq!(out, ["thoughts: Which bed? "]);
    answer.thoughts("The third? ");
    answer.words("I look in the list.");
    answer.step("s1", "read", "beds.md");
    answer.step_unwritten("s2", "execute", "cat shed.md");
    answer.hides();
    answer.words("Bed 3 is dry.");
    assert_eq!(
        told(&over(&mut answer)),
        [
            r#"step read: {"hidden":true,"title":"Read something"}"#,
            r#"step execute: {"hidden":true,"title":"Run a command"}"#,
            r#"done: {"status":"failed","tool_use_id":"s1","type":"step_result"}"#,
            r#"done: {"status":"failed","tool_use_id":"s2","type":"step_result"}"#,
            "words: Bed 3 is dry.",
            "over: EndTurn",
        ]
    );
}

#[test]
fn an_answer_somebody_reads_as_it_hides_is_said_to_its_end() {
    let mut answer = answer();
    answer.words("Bed 3 ");
    let out = told(&answer.unsaid(usize::MAX));
    assert_eq!(out, ["words: Bed 3 "]);
    answer.words("is ");
    answer.hides();
    answer.words("dry.");
    let rest = ["words: is dry.", "over: EndTurn"];
    assert_eq!(told(&over(&mut answer)), rest);
}
