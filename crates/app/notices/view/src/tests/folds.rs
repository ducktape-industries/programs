//! Notices of one thing in one line: which stand together, how a person brings the others to sight,
//! and what the line says of what it folds.
use super::*;

fn about(id: u64, thing: &str, body: &str, at: u64) -> HeldNotice {
    HeldNotice {
        item: format!("{thing}-id"),
        item_title: thing.into(),
        body: body.into(),
        ..notice(id, thing, at)
    }
}

fn a_talk() -> [HeldNotice; 4] {
    [
        about(4, "#general", "grace: it is green", NOON - 60),
        about(3, "#design", "kevin: two drawings", NOON - 120),
        about(2, "#general", "ada: which branch", NOON - 180),
        read(about(1, "#general", "theo: I can take it", NOON - 240)),
    ]
}

/// What the lines say of their notices, from the top.
fn bodies(cx: &TestAppContext) -> Vec<String> {
    let bodies = a_talk().map(|notice| notice.body);
    let texts = cx.texts().into_iter();
    texts.filter(|text| bodies.contains(text)).collect()
}

fn named<'a>(cx: &'a TestAppContext, key: &str) -> Option<&'a str> {
    cx.interactivity(key).aria.label.as_deref()
}

#[test]
fn one_line_stands_for_a_things_notices_and_shows_the_others_beneath_it() {
    let (mut cx, _device) = under_the_bell(&a_talk());
    let newest_of_each = ["grace: it is green", "kevin: two drawings"];
    assert_eq!(bodies(&cx), newest_of_each);
    assert!(cx.has_text("2 more"));
    assert_eq!(named(&cx, "notice-fold-4"), Some("2 more in #general"));
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    let whole = [
        "grace: it is green",
        "ada: which branch",
        "theo: I can take it",
        "kevin: two drawings",
    ];
    assert_eq!(bodies(&cx), whole);
    assert!(cx.has_text("Show less") & !cx.has_text("2 more"));
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    assert_eq!(bodies(&cx), newest_of_each);
}

#[test]
fn each_notice_of_an_open_fold_opens_itself() {
    let (mut cx, _device) = under_the_bell(&a_talk());
    cx.simulate_click("notice-4");
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    cx.simulate_click("notice-1");
    cx.run_until_parked();
    let place = LinkPlace::Here;
    let opened = [4, 1].map(|id| OpenHeld { id, place });
    assert_eq!(cx.host().requests::<NotifyOpen>(), opened);
}

#[test]
fn a_fold_stays_open_as_another_notice_comes_on_top() {
    let (mut cx, device) = under_the_bell(&a_talk());
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    let again = about(5, "#general", "grace: shipped", NOON);
    device.says(&mut cx, &[again], &[]);
    assert!(cx.has_text("grace: shipped") & cx.has_text("grace: it is green"));
    assert!(cx.find("notice-fold-5").is_some());
}

#[test]
fn a_line_says_and_opens_the_newest_its_reader_has_not_read() {
    let [newest, other, older, oldest] = a_talk();
    let (mut cx, device) = under_the_bell(&[read(newest), other, older.clone(), oldest]);
    assert_eq!(bodies(&cx), ["ada: which branch", "kevin: two drawings"]);
    assert_eq!(named(&cx, "notice-2"), Some("Unread. #general"));
    assert_eq!(named(&cx, "notice-fold-4"), Some("2 more in #general"));
    cx.simulate_click("notice-2");
    cx.run_until_parked();
    let place = LinkPlace::Here;
    let opened = [OpenHeld { id: 2, place }];
    assert_eq!(cx.host().requests::<NotifyOpen>(), opened);
    device.says(&mut cx, &[read(older)], &[]);
    assert_eq!(bodies(&cx), ["grace: it is green", "kevin: two drawings"]);
    assert_eq!(named(&cx, "notice-4"), Some("#general"));
}

#[test]
fn an_open_fold_stands_newest_first_whatever_of_it_was_read() {
    let [newest, other, older, oldest] = a_talk();
    let (mut cx, _device) = under_the_bell(&[read(newest), other, older, oldest]);
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    let whole = [
        "grace: it is green",
        "ada: which branch",
        "theo: I can take it",
        "kevin: two drawings",
    ];
    assert_eq!(bodies(&cx), whole);
    assert_eq!(named(&cx, "notice-4"), Some("#general"));
    assert_eq!(named(&cx, "notice-2"), Some("Unread. #general"));
}

#[test]
fn what_asks_for_its_reader_and_what_came_another_day_have_lines_of_their_own() {
    let asks = HeldNotice {
        attention: true,
        ..about(3, "#general", "ada: may I", NOON - 60)
    };
    let (cx, _device) = under_the_bell(&[
        about(4, "#general", "grace: it is green", NOON),
        asks,
        about(2, "#general", "theo: which branch", NOON - 26 * HOUR),
    ]);
    let said = ["grace: it is green", "ada: may I", "theo: which branch"];
    assert!(
        said.iter().all(|said| cx.has_text(said)),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text("1 more") & !cx.has_text("2 more"));
}

#[test]
fn a_notice_under_another_title_says_it() {
    let another = HeldNotice {
        title: "Ada left".into(),
        ..about(1, "#general", "for the day", NOON - 60)
    };
    let newest = about(2, "#general", "grace: it is green", NOON);
    let (mut cx, _device) = under_the_bell(&[newest, another]);
    cx.simulate_click("notice-fold-2");
    cx.run_until_parked();
    assert!(cx.has_text("Ada left: for the day"), "{:?}", cx.texts());
}

#[test]
fn under_a_finger_the_last_line_folds_and_lets_go_of_what_was_read() {
    let (mut cx, device) = opened();
    device.framing.send(Framing::default());
    let [newest, _, older, oldest] = a_talk();
    device.says(&mut cx, &[newest, older, oldest], &[]);
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![1]]);
    cx.simulate_click("notice-fold-4");
    cx.run_until_parked();
    assert!(cx.has_text("ada: which branch"));
    cx.simulate_click("notices-clear");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<NotifyClear>(), [vec![1], vec![1]]);
}
