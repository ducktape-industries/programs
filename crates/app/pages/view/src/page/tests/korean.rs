//! Pages read in Korean: every word of its own that it draws or names a thing by is Korean, beside
//! what people wrote, and it is English again once its reader is.
use view::methods::ChainHeads;

use super::history::beside_its_history;
use super::left::{at_plans, block, leaves_in_doubt, types};
use super::two_writers::{ADA, Desk, Net};
use super::*;

const GIVEN: [&str; 5] = [
    pages_contract::UNTITLED,
    "Plans",
    "line",
    "one",
    "ot asked in this test",
];

fn read_in(cx: &mut TestAppContext, language: &str) {
    cx.simulate_locale(&[language]);
    cx.run_until_parked();
}

fn is_korean(cx: &TestAppContext) {
    assert_eq!(cx.left_in_english(&GIVEN), [""; 0]);
}

#[test]
fn a_page_beside_its_history_is_korean_and_english_again_with_its_reader() {
    let mut cx = beside_its_history(3);
    let english = cx.texts();
    read_in(&mut cx, "ko-KR");
    is_korean(&cx);
    read_in(&mut cx, "en-GB");
    assert_eq!(cx.texts(), english);
}

#[test]
fn an_edit_that_never_landed_is_said_in_the_language_read_now() {
    let (mut cx, _, _) = at_plans();
    let heads = cx.host().stream::<ChainHeads>();
    types(&mut cx, "Plans");
    leaves_in_doubt(&mut cx);
    heads.send(block(UNTIL + 1));
    cx.run_until_parked();
    let said: Vec<&str> = words::NEVER_LANDED
        .in_each()
        .map(|(_, said)| said)
        .collect();
    let [english, korean] = said[..] else {
        panic!("{said:?}");
    };
    assert!(cx.has_text(english), "{:?}", cx.texts());
    read_in(&mut cx, "ko-KR");
    assert!(cx.has_text(korean), "{:?}", cx.texts());
    is_korean(&cx);
}

#[test]
fn a_block_is_found_in_the_menu_by_its_name_in_either_language() {
    for typed in ["/toggle", "/토글"] {
        let net = Net::of(&["one"]);
        let mut ada = Desk::of(&net, ADA);
        read_in(&mut ada.cx, "ko-KR");
        ada.types(5, "/");
        is_korean(&ada.cx);
        ada.types(5, typed);
        ada.presses(5, "enter");
        let kind = net.tree().nodes()[&5].kind.clone();
        assert_eq!(kind, pages::Kind::Toggle { open: false }, "{typed}");
    }
}
