//! A `json-render` block: its screen, its source where it is edited, and why one does not
//! draw.
use super::*;

const SCREEN: &str = r#"{"root":"card","elements":{
    "card":{"type":"Card","props":{"title":"Greeter"},"children":["line","go"]},
    "line":{"type":"Text","props":{"text":{"$template":"Said: ${/said}"}}},
    "go":{"type":"Button","props":{"label":"Wave"},"on":{"press":{"action":"setState","params":{"statePath":"/said","value":"hi"}}}}
},"state":{"said":"nothing"}}"#;
const STREAMED: &str = r#"{"op":"add","path":"/root","value":"line"}
{"op":"add","path":"/elements/line","value":{"type":"Text","props":{"text":"Streamed"}}}"#;
const EARLIER: &str = r#"{"root":"line","elements":{
    "line":{"type":"Text","props":{"text":"Written before"}}
}}"#;
const UNFINISHED: &str = r#"{"root":"card","elements":{"card":{"type":"Card","props":{"title":"Gr"#;
const ROOTLESS: &str = r#"{"root":"card","elements":{}}"#;

fn opened(blocks: Vec<Block>) -> (TestAppContext, Entity<Document>) {
    let mut cx = TestAppContext::new();
    let document = cx.open::<Document>();
    shown(&mut cx, &document, blocks);
    (cx, document)
}

#[test]
fn a_screen_stands_bare_where_it_is_read_under_its_earlier_name_too() {
    let (cx, _) = opened(vec![
        read("json-render", SCREEN),
        read("json-render", STREAMED),
        read("spec", EARLIER),
    ]);
    for shown in ["Greeter", "Streamed", "Written before"] {
        assert!(cx.has_text(shown), "{shown}: {:?}", cx.texts());
    }
    for at in 0..3 {
        assert!(!stands(&cx, &format!("fence-{at}-code")));
        assert!(!stands(&cx, &format!("fence-{at}-switch")));
    }
}

#[test]
fn the_switch_shows_an_editable_screens_source_and_keeps_what_was_done_on_it() {
    let (mut cx, _) = opened(vec![editable("json-render", SCREEN)]);
    clicked(&mut cx, "fence-0-go");
    assert!(cx.has_text("Said: hi"), "{:?}", cx.texts());
    clicked(&mut cx, "fence-0-switch");
    assert!(stands(&cx, "fence-0-code") && !cx.has_text("Greeter"));
    clicked(&mut cx, "fence-0-switch");
    assert!(!stands(&cx, "fence-0-code"));
    assert!(cx.has_text("Said: hi"), "{:?}", cx.texts());
}

#[test]
fn a_screen_being_edited_stays_code_and_says_nothing_of_a_spec_half_written() {
    let (mut cx, document) = opened(vec![edited("json-render", UNFINISHED)]);
    assert!(stands(&cx, "fence-0-code") && !stands(&cx, "fence-0-failed"));
    shown(&mut cx, &document, vec![editable("json-render", SCREEN)]);
    assert!(cx.has_text("Greeter") && !stands(&cx, "fence-0-code"));
}

#[test]
fn a_spec_that_reads_as_no_screen_shows_its_code_and_why_wherever_it_stands() {
    let blocks = vec![
        read("json-render", UNFINISHED),
        editable("json-render", UNFINISHED),
        read("json-render", ROOTLESS),
        editable("json-render", ""),
    ];
    let count = blocks.len();
    let (cx, _) = opened(blocks);
    for at in 0..count {
        assert!(stands(&cx, &format!("fence-{at}-code")), "{at}");
        assert!(stands(&cx, &format!("fence-{at}-failed")), "{at}");
    }
}
