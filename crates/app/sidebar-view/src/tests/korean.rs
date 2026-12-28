//! The sidebar read in Korean: every word of its own that it draws or names a thing by is Korean,
//! beside what people and programs named, and it is English again once its reader is.
use super::finding::{looking, types};
use super::groups::three_put_together_and_two_opened_after;
use super::phone::{phone, turned_to};
use super::*;

const GIVEN: [&str; 12] = [
    "Linked networks",
    "crosspond",
    "sealpond",
    "traits",
    "decisions",
    "notes",
    "general",
    "infra",
    "feat",
    "chat",
    "Chat",
    "Forge",
];

const FOUND: [&str; 7] = [
    "harbor lights",
    "The harbor",
    "harbor",
    "Dusk",
    "Rooms",
    "Notes",
    "Direct",
];

fn read_in(cx: &mut TestAppContext, language: &str) {
    cx.simulate_locale(&[language]);
    cx.run_until_parked();
}

fn is_korean(cx: &TestAppContext) {
    assert_eq!(cx.left_in_english(&GIVEN), [""; 0]);
}

#[test]
fn the_column_and_its_menu_are_korean_and_english_again_with_their_reader() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    assert!(cx.has_text("데스크"), "{:?}", cx.texts());
    is_korean(&cx);
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    is_korean(&cx);
    cx.simulate_click("apps-put");
    cx.run_until_parked();
    assert!(cx.has_text("완료"), "{:?}", cx.texts());
    is_korean(&cx);
    cx.simulate_click("mode-workspace");
    cx.run_until_parked();
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);

    read_in(&mut cx, "ko-KR");
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    assert!(cx.has_text("새 폴더"), "{:?}", cx.texts());
    is_korean(&cx);
}

#[test]
fn each_place_of_the_phone_is_korean_with_nothing_on_desk_too() {
    let Workspace { mut cx, .. } = phone();
    read_in(&mut cx, "ko-KR");
    assert!(
        cx.has_text("데스크가 아직 비어 있습니다"),
        "{:?}",
        cx.texts()
    );
    for place in crate::phone::PLACES {
        turned_to(&mut cx, place.route);
        is_korean(&cx);
    }
}

#[test]
fn what_a_row_can_be_told_to_do_is_named_in_the_language_read_now() {
    let mut desk = desk_of_two();
    let starred_or_removed = |star, remove| {
        named(&[
            ("Plans", star),
            ("Plans", remove),
            ("Roster", star),
            ("Roster", remove),
        ])
    };
    read_in(&mut desk.cx, "ko-KR");
    assert_eq!(acts_named(&desk.cx), starred_or_removed("별표", "빼기"));
    read_in(&mut desk.cx, "en-GB");
    assert_eq!(
        acts_named(&desk.cx),
        named(&[
            ("Plans", "Remove"),
            ("Plans", "Star"),
            ("Roster", "Remove"),
            ("Roster", "Star"),
        ])
    );
}

#[test]
fn the_find_page_is_korean_beside_what_programs_say_of_what_they_hold() {
    let mut cx = looking();
    read_in(&mut cx, "ko-KR");
    types(&mut cx, "harbor");
    assert!(cx.has_text("harbor lights"), "{:?}", cx.texts());
    assert_eq!(
        cx.left_in_english(&[&FOUND[..], &GIVEN[..]].concat()),
        [""; 0]
    );
    types(&mut cx, "zebra");
    assert!(cx.has_text("맞는 항목이 없습니다"), "{:?}", cx.texts());
}
