//! The lists and the card for a person who holds no pointer or does not see the screen: what the
//! keys reach, what each row says, and what is told as a request is answered.
use approvals::Response as Answered;
use view::methods::OpBulk;
use view::prelude::Role;
use view::testing::TestAppContext;

use super::many::{three, wide};
use super::{Book, archive, asked, builds, one, opened, passed_on, press, rename, shows};

fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused()?.key()
}

fn is_met(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.active_descendant
}

fn named(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

fn described(cx: &TestAppContext, key: &str) -> String {
    let description = cx.interactivity(key).aria.description.as_deref();
    description.expect("a description").to_owned()
}

fn cells(cx: &TestAppContext, row: &str) -> Vec<Option<String>> {
    let cells = cx.node(row).children().iter();
    let names = cells.map(|cell| cell.interactivity()?.aria.label.as_ref());
    names
        .map(|name| name.map(|name| name.to_string()))
        .collect()
}

fn keys(cx: &mut TestAppContext, list: &str, pressed: &[&str]) {
    for key in pressed {
        cx.simulate_key_down(list, key);
        cx.run_until_parked();
    }
}

fn told(cx: &TestAppContext, place: &str) -> Option<(Role, String)> {
    let told = cx.find(place)?.children().first()?.interactivity()?;
    let words = told.aria.label.as_deref()?;
    Some((told.role?, words.to_owned()))
}

fn politely(words: &str) -> Option<(Role, String)> {
    Some((Role::Status, words.to_owned()))
}

fn alone(book: &Book) -> TestAppContext {
    let mut cx = wide(book);
    cx.simulate_resize(480., 700.);
    cx.run_until_parked();
    cx
}

#[test]
fn the_keys_pass_a_list_of_any_length_in_one_tab() {
    let mut cx = wide(&three());
    cx.simulate_focus("approval-tabs");
    cx.simulate_tab(true);
    assert_eq!(holds_the_keys(&cx), Some("approval-waiting"));
    cx.simulate_tab(true);
    let next = holds_the_keys(&cx).map(str::to_owned);
    assert_eq!(next.as_deref(), Some("approval-tabs"), "round the window");
}

#[test]
fn the_arrows_tick_and_open_requests_without_a_pointer() {
    let mut cx = wide(&three());
    cx.simulate_focus("approval-waiting");
    assert!(is_met(&cx, "approval-alike-3"));
    keys(
        &mut cx,
        "approval-waiting",
        &["left", "space", "down", "space"],
    );
    assert!(is_met(&cx, "approval-tick-5"));
    assert!(cx.has_text("Approve 4"), "{:?}", cx.texts());
    keys(&mut cx, "approval-waiting", &["right", "enter"]);
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    let current = |key| cx.interactivity(key).aria.current.is_some();
    assert!(current("approval-waiting-5") && !current("approval-alike-3"));
}

#[test]
fn a_row_is_named_by_its_headline_and_tells_the_rest_it_shows_after_it() {
    let cx = wide(&three());
    assert_eq!(named(&cx, "approval-alike-3"), "… 방을 보관합니다");
    assert_eq!(
        described(&cx, "approval-alike-3"),
        "Asked by tech. 3 alike: Archive a room. alpha, beta, gamma"
    );
    assert_eq!(
        named(&cx, "approval-tick-3"),
        "Tick 3 alike: … 방을 보관합니다"
    );
    assert_eq!(named(&cx, "approval-waiting-5"), "Rename the release room");
    let rest = described(&cx, "approval-waiting-5");
    let told = "Asked by tech. Rename a room, room releases";
    assert!(rest.starts_with(told), "{rest}");
}

#[test]
fn a_long_operation_is_no_part_of_its_rows_name_and_is_told_last() {
    let name = "launch ".repeat(200);
    let op = one(rename("releases", name.trim()));
    let cx = alone(&Book::of(vec![asked(5, "Rename the release room", op)]));
    assert_eq!(named(&cx, "approval-waiting-5"), "Rename the release room");
    let rest = described(&cx, "approval-waiting-5");
    assert!(rest.starts_with("Asked by tech. Rename a room"), "{rest}");
    assert!(rest.ends_with(name.trim()), "{rest}");
    let headline = "Rename the release room";
    assert_eq!(named(&cx, "approval-row-5"), headline);
    for cell in cells(&cx, "approval-row-5") {
        let cell = cell.expect("a cell without a name is called by all it draws");
        assert!(cell.ends_with(headline), "{cell}");
    }
}

#[test]
fn a_row_that_was_refused_says_so_first() {
    let book = three();
    book.refuse(5, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-waiting-5");
    press(&mut cx, "approval-verb-0");
    let rest = described(&cx, "approval-waiting-5");
    assert!(rest.starts_with("Refused. Asked by tech"), "{rest}");
}

#[test]
fn an_answered_row_says_what_the_answer_was_and_back_returns_the_keys_to_it() {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let notes = asked(2, "Pin the launch notes", one(rename("notes", "launch")));
    let by = super::ORTHORY;
    let mut cx = alone(&Book::of(vec![
        super::answered(limit, by, 950, Answered::Ran),
        super::answered(notes, by, 1204, Answered::Declined),
    ]));
    press(&mut cx, "approval-tab-history");
    let row = "approval-answered-2-at-1204";
    assert_eq!(named(&cx, row), "Pin the launch notes. Declined");
    let rest = described(&cx, row);
    assert!(rest.starts_with("Asked by tech. answered "), "{rest}");
    assert!(rest.contains("Rename a room, room notes"), "{rest}");
    cx.simulate_focus("approval-history");
    keys(&mut cx, "approval-history", &["down", "enter"]);
    assert!(shows(&cx, "approval-page-back"), "{:?}", cx.texts());
    press(&mut cx, "approval-page-back");
    assert_eq!(holds_the_keys(&cx), Some("approval-history"));
    assert!(is_met(&cx, "approval-answered-1-at-950"));
}

#[test]
fn an_answer_is_told_from_the_press_to_how_it_ended() {
    const PLACE: &str = "approvals-told-3";
    let mut cx = opened(&builds(), 3);
    assert_eq!(told(&cx, PLACE), None);
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-verb-0");
    assert_eq!(told(&cx, PLACE), politely("Sending"));

    let mut cx = opened(&builds(), 3);
    press(&mut cx, "approval-verb-0");
    assert_eq!(told(&cx, PLACE), politely("Approved by orthory"));

    let mut cx = opened(&builds(), 3);
    press(&mut cx, "approval-verb-1");
    assert_eq!(told(&cx, PLACE), politely("Declined by orthory"));

    let book = builds();
    book.refuse(3, 0, "unauthorized", passed_on::NEEDS_CHIEF);
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    press(&mut cx, passed_on::PASS_ON);
    assert_eq!(told(&cx, PLACE), politely("Passed on by orthory"));

    let book = builds();
    book.refuse(3, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    let (role, why) = told(&cx, PLACE).expect("why it stopped");
    assert_eq!(role, Role::Alert);
    assert!(
        why.to_lowercase().contains("only the room's owner"),
        "{why}"
    );
}

#[test]
fn a_request_that_was_answered_before_it_was_opened_tells_nothing() {
    let book = builds();
    book.close(3, Answered::Ran);
    let cx = opened(&book, 3);
    assert_eq!(told(&cx, "approvals-told-3"), None);
}

#[test]
fn many_answered_at_once_are_told_as_one_and_what_was_refused_cuts_in() {
    const PLACE: &str = "approvals-told";
    let book = three();
    book.refuse(4, 0, "unauthorized", "step 0: only the room's owner");
    let mut cx = wide(&book);
    press(&mut cx, "approval-alike-3");
    assert_eq!(told(&cx, PLACE), politely("3 selected"));
    for (n, room) in [(3, "alpha"), (4, "beta"), (6, "gamma")] {
        let tick = named(&cx, &format!("approval-chosen-{n}"));
        assert_eq!(tick, format!("Tick {room}"));
    }
    press(&mut cx, "approval-approve-all");
    let short = Some((Role::Alert, "2 approved, 1 refused".to_owned()));
    assert_eq!(told(&cx, PLACE), short);
    press(&mut cx, "approval-done");
    assert_eq!(holds_the_keys(&cx), Some("approval-waiting"));
}

#[test]
fn a_card_is_named_by_its_request_so_its_approve_says_of_what() {
    let archive = one(archive("builds", true));
    let book = Book::of(vec![asked(3, "Archive the old build room", archive)]);
    let cx = opened(&book, 3);
    let card = cx.interactivity("approval");
    assert_eq!(card.role, Some(Role::Group));
    assert_eq!(named(&cx, "approval"), "Archive the old build room");
    assert_eq!(cx.interactivity("approval-why").role, Some(Role::Heading));
}
