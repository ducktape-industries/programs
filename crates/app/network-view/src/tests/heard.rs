//! Both screens for a person who holds no pointer, does not see the page or needs large letters: what
//! the keys reach, what each row and press says, and what is told as a vote is started.
use valset::{Motion, Setting as Voted};
use view::prelude::Role;
use view::testing::TestAppContext;

use super::host::*;

const LIST: &str = "network-list";
const BACK: &str = "network-pane-page-back";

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
fn the_list_is_one_stop_arrows_point_and_enter_opens_the_setting() {
    let mut cx = settings(Net::default());
    assert_eq!(cx.interactivity(LIST).role, Some(Role::ListBox));
    assert_eq!(named(&cx, LIST), "Settings");
    cx.simulate_focus(LIST);
    assert!(is_met(&cx, "new-computers"));
    moves(&mut cx, "down");
    assert!(is_met(&cx, "computer-limit"));
    let row = cx.interactivity("computer-limit");
    assert_eq!(row.aria.selected, Some(false));
    has_none(&cx, &["network-members"]);
    assert_eq!(holds_the_keys(&cx), Some(LIST));
    moves(&mut cx, "enter");
    has_none(&cx, &[LIST]);
    assert!(cx.find("network-members").is_some(), "{:?}", cx.texts());
    assert_eq!(holds_the_keys(&cx), Some(BACK));
}

#[test]
fn leaving_the_profile_returns_the_keys_to_its_row() {
    let mut cx = settings(Net {
        keepers: KEEPERS,
        ..Net::default()
    });
    press(&mut cx, "logo");
    assert_eq!(holds_the_keys(&cx), Some(BACK));
    press(&mut cx, BACK);
    assert_eq!(holds_the_keys(&cx), Some(LIST));
    assert!(is_met(&cx, "logo"));
}

#[test]
fn a_row_says_its_value_and_its_note_and_an_open_vote_how_many_agreed_and_who_asked() {
    let motion = seconds(2000);
    let voting = Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        asked: vec![request(&motion, 2, &[READER])],
        ..Net::default()
    };
    let cx = settings(voting.clone());
    assert_eq!(
        named(&cx, "new-computers"),
        "New computers. By invite. How one joins this workspace"
    );
    assert_eq!(
        named(&cx, "block-time"),
        "Save interval. Waiting for approval. How often it saves what happened"
    );
    let cx = open(voting);
    assert_eq!(
        named(&cx, &format!("vote-{}", id(&motion))),
        "Save interval: 2 seconds. 1 of 4 approved. Asked by Kevin"
    );
}

#[test]
fn a_pane_and_its_parts_are_headings() {
    let motion = seconds(2000);
    let cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    for (key, level) in [("network-pane-title", 2), ("network-group-validators", 3)] {
        let heading = cx.interactivity(key);
        let stands = (heading.role, heading.aria.level);
        assert_eq!(stands, (Some(Role::Heading), Some(level)), "{key}");
    }
}

#[test]
fn what_a_press_sent_is_told_as_it_lands() {
    let motion = seconds(2000);
    let mut cx = settings(Net::default());
    press(&mut cx, "block-time");
    enter(&mut cx, "network-seconds", "2");
    press(&mut cx, "network-start");
    let told = "Asked for approval: Save interval";
    assert!(hears(&cx, told), "{:?}", cx.heard());
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(0)])],
        ..Net::default()
    });
    press(&mut cx, &format!("network-take-back-{}", id(&motion)));
    let told = "Your approval is taken back";
    assert!(hears(&cx, told), "{:?}", cx.heard());
}

#[test]
fn an_entry_that_is_no_value_cuts_in_and_gives_its_field_the_keys() {
    let mut cx = settings(Net::alone());
    press(&mut cx, "work-limits");
    enter(&mut cx, "network-run-work", "900");
    enter(&mut cx, "network-run-memory", "some");
    press(&mut cx, "network-start");
    let refused = cx.interactivity("network-problem-0");
    assert_eq!(refused.role, Some(Role::Alert));
    assert_eq!(holds_the_keys(&cx), Some("network-run-memory"));
    enter(&mut cx, "network-run-memory", "128");
    enter(&mut cx, "network-block-work", "1,000");
    press(&mut cx, "network-start");
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn larger_letters_open_a_setting_on_its_page_and_back_gives_the_keys_to_its_row() {
    for width in [1100., 567., 353., 300.] {
        let mut cx = settings(Net::alone());
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        cx.simulate_focus(LIST);
        has_none(&cx, &["network-pane"]);
        moves(&mut cx, "enter");
        has_none(&cx, &[LIST]);
        assert_eq!(holds_the_keys(&cx), Some(BACK), "{width} wide");
        press(&mut cx, "network-door-open");
        assert_eq!(sent(&cx), [ask(Motion::Door { open: true })]);
        press(&mut cx, BACK);
        assert_eq!(holds_the_keys(&cx), Some(LIST), "{width} wide");
        assert!(is_met(&cx, "new-computers"), "{width} wide");
    }
}

#[test]
fn a_row_is_read_whole_in_large_letters() {
    let title = "Preparing updates";
    let cuts = |width: f32| {
        let mut cx = settings(Net::alone());
        cx.simulate_resize(width, 600.);
        cx.run_until_parked();
        reads(&cx, &[title]);
        cx.cut().iter().any(|cut| cut == title)
    };
    assert!(cuts(320.));
    assert!(!cuts(319.));
}
