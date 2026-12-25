//! Network settings for a person who holds no pointer, does not see the page or needs large letters:
//! what the keys reach, what each row and press says, and what is told as a vote is sent.
use valset::{Motion, Op, Setting as Voted};
use view::prelude::Role;
use view::testing::TestAppContext;

use super::host::*;

const LIST: &str = "network-list";
const BACK: &str = "network-setting-page-back";

fn seconds(millis: u64) -> Motion {
    Motion::Setting(Voted::BlockTime { millis })
}

fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused()?.key()
}

fn named(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

fn is_met(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.active_descendant
}

fn hears(cx: &TestAppContext, words: &str) -> bool {
    cx.heard().iter().any(|heard| heard.contains(words))
}

fn moves(cx: &mut TestAppContext, key: &str) {
    cx.simulate_key_down(LIST, key);
    cx.run_until_parked();
}

#[test]
fn the_list_is_one_stop_and_an_arrow_shows_the_next_setting_beside_it() {
    let mut cx = open(Net::default());
    assert_eq!(cx.interactivity(LIST).role, Some(Role::ListBox));
    cx.simulate_focus(LIST);
    assert!(is_met(&cx, "software"));
    moves(&mut cx, "down");
    assert!(is_met(&cx, "new-computers"));
    let row = cx.interactivity("new-computers");
    assert_eq!(row.aria.selected, Some(true));
    assert!(cx.find("network-door-open").is_some(), "{:?}", cx.texts());
    assert_eq!(holds_the_keys(&cx), Some(LIST));
}

#[test]
fn a_row_says_its_value_and_its_note_and_one_that_waits_how_many_agreed() {
    let cx = open(Net {
        waiting: vec![waits(&seconds(2000), vec![node_key(1)])],
        ..Net::default()
    });
    assert_eq!(
        named(&cx, "new-computers"),
        "New computers. By invite. How one joins this network"
    );
    assert_eq!(
        named(&cx, "block-time"),
        "Block time. 1 of 4 votes. 2 seconds instead of 1 second"
    );
}

#[test]
fn a_pane_and_its_parts_are_headings() {
    let mut cx = open(Net::default());
    press(&mut cx, "software");
    let title = cx.interactivity("network-setting-title");
    assert_eq!(
        (title.role, title.aria.level),
        (Some(Role::Heading), Some(2))
    );
    let part = cx.interactivity("network-head-Who decides");
    assert_eq!((part.role, part.aria.level), (Some(Role::Heading), Some(3)));
}

#[test]
fn what_a_press_sent_is_told_and_each_press_says_what_it_is_about() {
    let motion = seconds(2000);
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    press(&mut cx, "block-time");
    let agree = format!("network-agree-{}", id(&motion));
    assert_eq!(named(&cx, &agree), "Agree: 2 seconds instead of 1 second");
    press(&mut cx, &agree);
    assert!(
        hears(&cx, "Your vote is in: Block time"),
        "{:?}",
        cx.heard()
    );
    let take_back = format!("network-take-back-{}", id(&motion));
    let about = "Take back my vote: 2 seconds instead of 1 second";
    assert_eq!(named(&cx, &take_back), about);
    press(&mut cx, &take_back);
    let told = "Your vote is taken back: Block time";
    assert!(hears(&cx, told), "{:?}", cx.heard());
}

#[test]
fn proposing_something_else_gives_its_field_the_keys() {
    let mut cx = open(Net {
        waiting: vec![waits(&seconds(60_000), vec![node_key(1)])],
        ..Net::default()
    });
    press(&mut cx, "block-time");
    press(&mut cx, "network-another");
    assert_eq!(holds_the_keys(&cx), Some("network-seconds"));
}

#[test]
fn an_entry_that_is_no_value_cuts_in_and_gives_its_field_the_keys() {
    let mut cx = open(Net::alone());
    press(&mut cx, "work-limits");
    enter(&mut cx, "network-run-work", "900");
    enter(&mut cx, "network-run-memory", "some");
    press(&mut cx, "network-propose");
    let refused = cx.interactivity("network-problem-0");
    assert_eq!(refused.role, Some(Role::Alert));
    assert_eq!(holds_the_keys(&cx), Some("network-run-memory"));
    enter(&mut cx, "network-run-memory", "128");
    enter(&mut cx, "network-block-work", "1,000");
    press(&mut cx, "network-propose");
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn larger_letters_open_a_setting_on_its_page_and_back_gives_the_keys_to_its_row() {
    for width in [567., 353., 300.] {
        let mut cx = open(Net::alone());
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        cx.simulate_focus(LIST);
        moves(&mut cx, "down");
        has_none(&cx, &["network-setting"]);
        moves(&mut cx, "enter");
        has_none(&cx, &[LIST]);
        assert_eq!(holds_the_keys(&cx), Some(BACK), "{width} wide");
        press(&mut cx, "network-door-open");
        assert_eq!(sent(&cx), [Op::Vote(Motion::Door { open: true })]);
        press(&mut cx, BACK);
        assert_eq!(holds_the_keys(&cx), Some(LIST), "{width} wide");
        assert!(is_met(&cx, "new-computers"), "{width} wide");
    }
}

#[test]
fn a_row_is_read_whole_in_large_letters() {
    let title = "Preparing updates";
    let cuts = |width: f32| {
        let mut cx = open(Net::alone());
        cx.simulate_resize(width, 600.);
        cx.run_until_parked();
        reads(&cx, &[title]);
        cx.cut().iter().any(|cut| cut == title)
    };
    assert!(cuts(320.));
    assert!(!cuts(319.));
}
