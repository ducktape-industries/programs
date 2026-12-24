//! What Tidy asks under a pointer before it asks an agent: the line, what was said before and who
//! tidies, and what becomes of the words.
use super::*;
use view::methods::Submit;
use view::wire;

const LINE: &str = "desk-tidy-line";
const WORDS: &str = "Releases only";

fn desk_of_two(quickchat: &Quickchat) -> TestAppContext {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, quickchat);
    let openings = seated(&mut cx);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn say(cx: &mut TestAppContext, words: &str) {
    press(cx, "desk-tidy");
    cx.simulate_input(LINE, words);
    cx.simulate_submit(LINE);
    cx.run_until_parked();
}

fn stop(cx: &mut TestAppContext) {
    assert!(cx.has_text("Tidying…"), "{:?}", cx.texts());
    press(cx, "desk-tidy");
}

fn asked(cx: &TestAppContext) -> String {
    format!("{:?}", cx.host().requests::<Submit<quickchat::Quickchat>>())
}

fn focused(cx: &TestAppContext) -> Option<&str> {
    cx.focused().and_then(wire::Node::key)
}

#[test]
fn what_is_said_heads_the_ask_and_one_press_says_it_again() {
    let mut cx = desk_of_two(&Quickchat::default());
    tidy_with_chief(&mut cx);
    assert!(!asked(&cx).contains("Tidy my Desk: "), "{}", asked(&cx));
    stop(&mut cx);
    press(&mut cx, "desk-tidy");
    assert!(
        cx.find("desk-tidy-said-0").is_none(),
        "an empty line said nothing"
    );
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert!(cx.find(LINE).is_none());

    say(&mut cx, "  Releases  only ");
    assert!(asked(&cx).contains("Tidy my Desk: Releases only"));
    assert!(cx.find(LINE).is_none(), "the ask closes as it is sent");
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
    stop(&mut cx);
    assert!(!cx.has_text("· Releases only"), "{:?}", cx.texts());
    press(&mut cx, "desk-tidy");
    press(&mut cx, "desk-tidy-said-0");
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
}

#[test]
fn the_arrows_walk_what_was_said_and_typing_or_escape_leaves_it() {
    let mut cx = desk_of_two(&Quickchat::default());
    tidy_with_chief(&mut cx);
    stop(&mut cx);
    for words in [WORDS, "By person"] {
        say(&mut cx, words);
        stop(&mut cx);
    }
    press(&mut cx, "desk-tidy");
    assert_eq!(focused(&cx), Some(LINE));
    for _ in 0..2 {
        cx.simulate_field_key(LINE, "down");
    }
    cx.simulate_submit(LINE);
    cx.run_until_parked();
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());
    stop(&mut cx);

    press(&mut cx, "desk-tidy");
    cx.simulate_field_key(LINE, "down");
    cx.simulate_input(LINE, "Only mine");
    cx.simulate_submit(LINE);
    cx.run_until_parked();
    assert!(cx.has_text("· Only mine"), "{:?}", cx.texts());
    stop(&mut cx);

    press(&mut cx, "desk-tidy");
    cx.simulate_input(LINE, WORDS);
    press(&mut cx, "desk-tidy-who");
    assert_eq!(focused(&cx), Some("desk-tidiers"));
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert_eq!(cx.field_text(LINE).as_deref(), Some(WORDS));
    assert_eq!(focused(&cx), Some(LINE));
    cx.simulate_field_key(LINE, "escape");
    cx.run_until_parked();
    assert!(cx.find(LINE).is_none());
    assert_eq!(focused(&cx), Some("sidebar-desk"));
}

#[test]
fn the_words_wait_for_who_tidies_and_the_group_the_answer_folds_is_shut_until_undo() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk: Releases only", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<conversations::Conversations>();
    say(&mut cx, WORDS);
    press(&mut cx, &format!("desk-tidier-{TIDIER}"));
    assert!(cx.has_text("· Releases only"), "{:?}", cx.texts());

    let answer = conversations::Block::Code {
        lang: Some("desk-tidy".into()),
        text: r#"{"groups": [
            {"name": "Release", "rows": [1]},
            {"name": "Later", "rows": [2], "folded": true}
        ]}"#
        .into(),
    };
    (quickchat.borrow_mut()).push(posted(2, TIDIER, "One is a release.", vec![answer]));
    talk.moved();
    cx.run_until_parked();
    for says in ["Tidied by chief", "· Releases only", "Later"] {
        assert!(cx.has_text(says), "{says}: {:?}", cx.texts());
    }
    let counts = cx.texts().iter().any(|text| text.contains("removed"));
    assert!(!counts, "nothing left Desk, so nothing is counted");
    assert!(on_desk(&cx, "a") & !on_desk(&cx, "b"));
    press(&mut cx, "desk-tidy-undo");
    assert!(on_desk(&cx, "a") & on_desk(&cx, "b"));
    assert!(!cx.has_text("Later"), "{:?}", cx.texts());
}

#[test]
fn a_desk_with_nothing_left_to_tidy_closes_the_ask() {
    let mut cx = desk_of_two(&Quickchat::default());
    press(&mut cx, "desk-tidy");
    assert!(cx.find(LINE).is_some());
    press(&mut cx, "desk-clear");
    assert!(cx.find(LINE).is_none(), "{:?}", cx.texts());
}
