//! Forge in a pane too small for its page: on a phone in large letters what a row cuts goes on and the
//! page scrolls whole, at any size a caption has a second line, and on a desk a short pane scrolls its page
//! and a long title takes the lines it needs.
use super::*;
use view::testing::drawn_px;

const PHONE: f32 = 320.;
const TALL: f32 = 600.;

fn at(cx: &mut TestAppContext, width: f32, height: f32) {
    cx.simulate_resize(width, height);
    cx.run_until_parked();
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn cuts(cx: &TestAppContext, words: &str) -> bool {
    assert!(cx.has_text(words), "{words}: {:?}", cx.texts());
    cx.cut().iter().any(|cut| cut == words)
}

fn needs_words(cx: &TestAppContext, key: &str) -> bool {
    let Some(wire::Node::Field { options, .. }) = cx.find(key) else {
        panic!("no field {key}: {:?}", cx.texts());
    };
    options.required
}

#[test]
fn on_a_phone_a_row_is_read_whole_in_large_letters() {
    let mut cx = phone_tests::phone("default");
    for (width, is_cut) in [(PHONE, true), (PHONE - 1., false)] {
        at(&mut cx, width, TALL);
        assert_eq!(cuts(&cx, "project"), is_cut, "{width}");
    }
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-changes");
    for (width, is_cut) in [(PHONE, true), (PHONE - 1., false)] {
        at(&mut cx, width, TALL);
        assert_eq!(cuts(&cx, "Review this change #1"), is_cut, "{width}");
    }
}

#[test]
fn on_a_phone_a_row_with_a_caption_is_as_tall_as_its_words() {
    let mut cx = phone_tests::phone("default");
    press(&mut cx, "forge-repo-project");
    for (tab, rows) in [("commits", "forge-log"), ("refs", "forge-refs-list-rows")] {
        press(&mut cx, &format!("forge-tab-{tab}"));
        let rows = cx.node(rows);
        assert!(matches!(rows, wire::Node::List { .. }), "{tab}: {rows:?}");
    }
    press(&mut cx, "forge-tab-code");
    let files = cx.node("forge-tree-list-rows");
    assert!(matches!(files, wire::Node::UniformList { .. }), "{files:?}");
}

#[test]
fn on_a_phone_a_change_scrolls_whole_in_large_letters() {
    let mut cx = phone_tests::change("default");
    at(&mut cx, PHONE, TALL);
    assert!(cx.find("forge-change-whole").is_none());
    at(&mut cx, PHONE - 1., TALL);
    let whole = cx.interactivity("forge-change-whole");
    assert_eq!(whole.role, Some(view::Role::Group));

    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-file-src/lib.rs");
    let lines = |cx: &TestAppContext| drawn_px(cx.style("forge-diff").size.height);
    assert_eq!(lines(&cx), Some(TALL * 0.75), "room of its own");
    at(&mut cx, PHONE, TALL);
    assert_eq!(lines(&cx), None, "the room the others leave");
}

#[test]
fn on_a_desk_a_short_pane_scrolls_its_page() {
    let (mut cx, _) = change_screen("default", ChangeTab::Conversation);
    at(&mut cx, 1180., 420.);
    assert!(cx.find("forge-page").is_none());
    at(&mut cx, 1180., 275.);
    assert_eq!(drawn_px(cx.style("forge-page").size.height), Some(420.));
    let column = cx.interactivity("forge-main");
    assert_eq!(column.aria.label.as_deref(), Some("The page"));
}

#[test]
fn on_a_desk_a_long_title_takes_more_lines_and_leaves_the_buttons_in_the_pane() {
    let least = |cx: &TestAppContext, key: &str| drawn_px(cx.style(key).min_size.width);
    let (mut cx, _) = opened("wide");
    assert_eq!(least(&cx, "forge-repo-name"), Some(0.));
    press(&mut cx, "forge-tab-commits");
    press(
        &mut cx,
        "forge-commit-26607f522099476177a45a8058a93108fba5a84d",
    );
    assert_eq!(least(&cx, "forge-commit-title"), Some(0.));
    let (cx, _) = change_screen("default", ChangeTab::Conversation);
    assert_eq!(least(&cx, "forge-change-heading"), Some(0.));
}

#[test]
fn a_reviews_words_are_said_to_be_needed_until_its_verdict_needs_none() {
    let mut cx = phone_tests::change("default");
    press(&mut cx, "forge-start-review");
    press(&mut cx, "forge-change-tab-conversation");
    press(&mut cx, "forge-finish-review");
    press(&mut cx, "forge-verdict-comment");
    assert!(needs_words(&cx, "forge-review-body"));
    press(&mut cx, "forge-verdict-approve");
    assert!(!needs_words(&cx, "forge-review-body"));
}
