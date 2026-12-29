//! A letter's fields and the pictures between them, over the edits a hand asks of them.
use super::*;
use crate::tests::{chart, pdf};
use email_contract::Goes;

fn body(words: &str) -> Body {
    let mut body = Body::default();
    body.last().words.holds(words, Vec::new());
    body
}

fn texts(body: &Body) -> Vec<String> {
    body.fields().map(|field| field.words.text()).collect()
}

/// `Look here:`, the chart, `What do you think?`.
fn pictured() -> Body {
    let mut body = body("Look here:");
    body.takes_in(vec![chart()]);
    body.last().words.holds("What do you think?", Vec::new());
    body
}

#[test]
fn pictures_stand_where_the_caret_is_and_what_is_none_is_given_back() {
    let mut body = body("Look here:");
    let (caret, others) = body.takes_in(vec![chart(), pdf(), chart()]);
    assert_eq!(others, [pdf()]);
    assert_eq!(texts(&body), ["Look here:", "", ""]);
    let last = body.last().number();
    assert_eq!(caret, Some(Caret { field: last, at: 0 }));
    assert_eq!(body.at().number(), last, "what is typed goes on under them");
}

#[test]
fn a_file_only_named_a_picture_hangs_under_the_letter() {
    let named = File {
        bytes: vec![1, 2, 3],
        ..chart()
    };
    let mut body = body("Look here:");
    assert_eq!(body.takes_in(vec![named.clone()]), (None, vec![named]));
    assert_eq!(texts(&body), ["Look here:"]);
}

#[test]
fn a_picture_left_out_leaves_one_text_with_the_caret_where_it_stood() {
    let mut body = pictured();
    let caret = body.leaves_out(0);
    assert_eq!(texts(&body), ["Look here:\nWhat do you think?"]);
    assert_eq!(caret, Some(Caret { field: 0, at: 11 }));
    assert_eq!(body.leaves_out(0), None);
}

#[test]
fn the_caret_goes_past_the_picture_beside_its_field_and_nowhere_else() {
    let body = pictured();
    let under = body.under()[0].1.number();
    let after = Caret {
        field: under,
        at: 0,
    };
    assert_eq!(body.past(0, Side::After), Some(after));
    assert_eq!(
        body.past(under, Side::Before),
        Some(Caret { field: 0, at: 10 })
    );
    assert_eq!(body.past(0, Side::Before), None);
    assert_eq!(body.past(under, Side::After), None);
}

#[test]
fn a_letter_written_over_stands_as_it_went() {
    let mut body = body("Hello **Mina**,\nlook:\n\n- the *first*\n- the second");
    body.takes_in(vec![chart()]);
    body.last().words.holds("Bye.", Vec::new());
    let went = body.goes_with(&[pdf()]);
    let goes: Vec<Goes> = went.files.iter().map(File::goes).collect();
    assert_eq!(
        goes,
        [Goes::Page, Goes::Picture("picture-1"), Goes::Attached]
    );
    let page = std::str::from_utf8(&went.files[0].bytes).unwrap();
    let read = Read {
        text: went.text.clone(),
        pictures: vec![mail::reading::Picture {
            id: "picture-1".to_owned(),
            file: chart(),
        }],
        files: vec![pdf()],
        ..Read::default()
    };
    let read = read.laid_out(mail::page::read([page]));
    assert_eq!(Body::over(&read).goes_with(&read.files), went);
}

#[test]
fn a_letter_weighs_its_pictures_too() {
    let (words, pictured) = (body("Look here:"), pictured());
    assert!(pictured.weight() > words.weight() + chart().weight());
}

#[test]
fn its_words_alone_are_kept_as_one_text() {
    let written = pictured();
    let keeps = || serde_json::to_string(&written).unwrap();
    let kept = keeps();
    assert_eq!(kept, keeps(), "what is kept moves only as the words do");
    let body: Body = serde_json::from_str(&kept).unwrap();
    assert_eq!(texts(&body), ["Look here:\n\nWhat do you think?"]);
    let whole = body.first().words.generation();
    let is_shown = |field: &Field| field.words.generation() == whole;
    assert!(!written.fields().any(is_shown), "the host takes it as new");
}
