//! What Tidy asks under a pointer before it asks an agent: the line, what was said before and who
//! tidies, and what becomes of the words.
use super::*;
use view::methods::{LinkVisit, Submit, Submitted};
use view::wire;

const LINE: &str = "desk-tidy-line";
const WORDS: &str = "Releases only";
const CHAT: &str = "desk-tidy-chat";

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

fn walks(cx: &TestAppContext) -> Option<wire::ElementIdWire> {
    let wire::Node::Field { options, .. } = cx.node(LINE) else {
        panic!("the line is a field");
    };
    options.walks.clone()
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
    assert_eq!(walks(&cx), None, "the keys are on the line itself");
    for _ in 0..2 {
        cx.simulate_field_key(LINE, "down");
    }
    cx.run_until_parked();
    let said = wire::ElementIdWire::Name("desk-tidy-said".into());
    assert_eq!(walks(&cx), Some(said));
    assert!(cx.interactivity("desk-tidy-said-1").aria.active_descendant);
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

#[test]
fn the_quickchat_a_tidy_is_asked_in_opens_from_its_line_and_joins_no_desk() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<conversations::Conversations>();
    tidy_with_chief(&mut cx);
    assert!(cx.has_text("chief is tidying"), "{:?}", cx.texts());
    assert!(cx.has_text("See chat"), "{:?}", cx.texts());
    press(&mut cx, CHAT);

    let words = "Which of these are finished?";
    (quickchat.borrow_mut()).push(posted(2, TIDIER, words, Vec::new()));
    talk.moved();
    cx.run_until_parked();
    let says = format!("chief did not tidy: {words}");
    assert!(cx.has_text(&says), "{:?}", cx.texts());
    press(&mut cx, CHAT);

    let opened = cx.host().requests::<LinkVisit>();
    let links: Vec<&str> = opened.iter().map(|visit| visit.link.as_str()).collect();
    let link = "duck://testnet-0a1b2c3d/@ducktape-industries/quickchat/7";
    assert_eq!(links, [link, link]);
    assert!(
        opened.iter().all(|visit| visit.origin.is_some()),
        "it is a look, which puts no row on Desk"
    );
}

#[test]
fn a_tidied_desk_offers_its_quickchat_beside_undo_only_while_quickchat_runs() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = desk_of_two(&quickchat);
    let talk = cx.host().stand::<conversations::Conversations>();
    tidy_with_chief(&mut cx);
    let answer = conversations::Block::Code {
        lang: Some("desk-tidy".into()),
        text: r#"{"remove": [1]}"#.into(),
    };
    (quickchat.borrow_mut()).push(posted(2, TIDIER, "Roster is finished.", vec![answer]));
    talk.moved();
    cx.run_until_parked();
    assert!(is_tidied(&cx, 1), "{:?}", cx.texts());
    assert!(cx.find(CHAT).is_some() & cx.find("desk-tidy-undo").is_some());
    now_running(&mut cx, &[]);
    assert!(cx.find(CHAT).is_none(), "no program is there to open it");
    assert!(cx.find("desk-tidy-undo").is_some());
}

#[test]
fn an_ask_in_doubt_has_no_quickchat_to_open() {
    let mut cx = desk_of_two(&Quickchat::default());
    cx.host().handle::<Submit<quickchat::Quickchat>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 5,
        })
    });
    tidy_with_chief(&mut cx);
    let says = "chief: not yet known whether the ask went through";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert!(cx.find(CHAT).is_none(), "{:?}", cx.texts());
}
