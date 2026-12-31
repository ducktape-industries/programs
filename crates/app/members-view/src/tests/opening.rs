//! What a page says from the press that opens it until it is read, and what stands there meanwhile.
use super::*;
use view::testing::laid::{Place, laid_within};

const TREES: [bool; 2] = [false, true];

fn opened(touch: bool) -> TestAppContext {
    let (mut cx, _) = ready();
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    if touch {
        phone::on_a_phone(&mut cx);
    }
    cx
}

fn holds(cx: &TestAppContext, is_held: fn(&identity::Query) -> bool) {
    let known = knows(everyone());
    cx.host()
        .handle_or_hold::<Query<Identity>>(move |query| (!is_held(&query)).then(|| known(query)));
}

fn answers(cx: &mut TestAppContext) {
    cx.host().handle::<Query<Identity>>(knows(everyone()));
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
}

fn goes(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

fn is_whole_account(query: &identity::Query) -> bool {
    matches!(query, identity::Query::Get { .. })
}

#[test]
fn a_member_pressed_is_named_before_they_are_read_whole() {
    for touch in TREES {
        let mut cx = opened(touch);
        holds(&cx, is_whole_account);
        cx.simulate_click("members-row-9");
        cx.run_until_parked();
        let name = match touch {
            true => "members-member-heading",
            false => "members-detail-title",
        };
        assert_eq!(owned::words(cx.node(name)), "scout", "touch {touch}");
        assert!(cx.has_text("account 9"), "touch {touch}: {:?}", cx.texts());
        assert_eq!(cx.reading(), ["Reading the account"], "touch {touch}");
        for text in ["Choose a member", "Account 9"] {
            assert!(
                !cx.has_text(text),
                "touch {touch}, {text}: {:?}",
                cx.texts()
            );
        }
        answers(&mut cx);
        assert!(cx.has_text("scout's bio"), "touch {touch}");
        assert!(!cx.is_reading("Reading the account"), "touch {touch}");
    }
}

#[test]
fn the_face_on_a_phone_stands_in_one_place_from_its_first_drawing_on() {
    let mut cx = opened(true);
    holds(&cx, is_whole_account);
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    let first = way_to(cx.root(), "member-9-face").expect("the face the row told");
    answers(&mut cx);
    assert!(cx.has_text("scout's bio"), "{:?}", cx.texts());
    assert_eq!(way_to(cx.root(), "member-9-face"), Some(first));
}

const MANAGER: &str = "dana-finance-and-billing-operations-for-the-northern-region";

fn profile_answers(cx: &TestAppContext, whole: bool, named: bool) {
    let mut accounts = everyone();
    let manager = accounts.iter_mut().find(|row| row.number == 7).unwrap();
    manager.card.name = MANAGER.into();
    let known = knows(accounts);
    cx.host().handle_or_hold::<Query<Identity>>(move |query| {
        let held = (!whole && is_whole_account(&query)) || (!named && asks_who(&query, 7));
        (!held).then(|| known(query))
    });
}

fn standing(cx: &TestAppContext, width: f32, word: &str) -> Place {
    let page = laid_within(cx.node("members-detail"), cx.styles(), (width, 844.));
    let badge = page.place("members-standing").unwrap();
    let line = page.place("members-account-line").unwrap();
    assert_eq!(owned::words(cx.node("members-standing")), word);
    assert!(badge.bottom <= line.top, "{badge:?} over {line:?}");
    for name in page.said().iter().filter(|text| text.says == MANAGER) {
        assert!(name.drawn.right <= line.right, "{name:?} in {line:?}");
    }
    badge
}

#[test]
fn the_standing_on_a_phone_stays_put_as_the_manager_and_devices_arrive_in_either_order() {
    let profiles = [
        ("9", "Active", "1 device", 390., None),
        ("10", "Suspended", "0 devices", 320., Some(24.)),
    ];
    for (route, word, devices, width, rem) in profiles {
        for manager_first in [false, true] {
            let mut cx = TestAppContext::new();
            respond(&mut cx);
            cx.host().handle::<ProgramDescribe>(|_| Ok(None));
            profile_answers(&cx, false, false);
            cx.open::<Members>();
            phone::on_a_phone(&mut cx);
            cx.simulate_resize(width, 844.);
            if let Some(rem) = rem {
                cx.simulate_rem_size(rem);
            }
            cx.host().stream::<HostSession>().send(Session {
                account: Some(7),
                chain_id: "testnet#0a1b2c3d".into(),
                ..Session::default()
            });
            cx.run_until_parked();
            goes(&mut cx, route);
            let first = standing(&cx, width, word);
            assert!(cx.is_reading("Reading the account"));
            let line = "members-account-line";
            assert!(!owned::words(cx.node(line)).contains("device"));
            for (whole, named) in [(!manager_first, manager_first), (true, true)] {
                profile_answers(&cx, whole, named);
                cx.host().answer_held::<Query<Identity>>();
                cx.run_until_parked();
                assert_eq!(standing(&cx, width, word), first);
                let words = owned::words(cx.node(line));
                assert_eq!(words.contains(MANAGER), named);
                assert_eq!(words.contains(devices), whole);
                assert_eq!(style(&cx, line).opacity, (!named).then_some(0.));
            }
            cx.simulate_click("members-manager");
            cx.run_until_parked();
            assert_eq!(owned::words(cx.node("members-member-heading")), MANAGER);
            cx.simulate_back();
            cx.run_until_parked();
            assert_eq!(standing(&cx, width, word), first);
        }
    }
}

fn way_to(node: &view::wire::Node, name: &str) -> Option<Vec<String>> {
    let id = node.identity().map(|id| format!("{id:?}"));
    let below = match node.key() == Some(name) {
        true => Vec::new(),
        false => (node.children().iter()).find_map(|child| way_to(child, name))?,
    };
    Some(id.into_iter().chain(below).collect())
}

#[test]
fn a_member_opened_by_a_link_on_a_phone_is_a_bar_until_they_are_named() {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    cx.host().never::<Query<Identity>>();
    cx.open::<Members>();
    phone::on_a_phone(&mut cx);
    goes(&mut cx, "9");
    is_still_read(&cx, "members-member-heading", "Account 9");
    assert!(cx.is_reading("Reading the account"), "{:?}", cx.reading());
    answers(&mut cx);
    assert_eq!(owned::words(cx.node("members-member-heading")), "scout");
    assert!(cx.has_text("scout's bio"), "{:?}", cx.texts());
}

fn is_still_read(cx: &TestAppContext, heading: &str, spoken: &str) {
    assert_eq!(owned::words(cx.node(heading)), "");
    let aria = &cx.interactivity(heading).aria;
    assert!(aria.busy, "{heading}");
    assert_eq!(aria.label.as_deref(), Some(spoken));
}

#[test]
fn nobody_is_to_be_chosen_before_there_is_whom_to_choose() {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    cx.host().never::<Query<Identity>>();
    cx.open::<Members>();
    cx.run_until_parked();
    assert!(!cx.has_text("Choose a member"), "{:?}", cx.texts());
    answers(&mut cx);
    assert!(cx.has_text("Choose a member"), "{:?}", cx.texts());
}

#[test]
fn the_last_page_stands_beside_the_list_until_the_next_is_read() {
    let mut cx = opened(false);
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    holds(&cx, is_whole_account);
    cx.simulate_click("members-manages-9");
    cx.run_until_parked();
    assert!(cx.has_text("eddy's bio"), "{:?}", cx.texts());
    answers(&mut cx);
    assert!(cx.has_text("scout's bio"), "{:?}", cx.texts());
    assert!(!cx.has_text("eddy's bio"), "{:?}", cx.texts());
}

#[test]
fn an_account_that_is_refused_or_missing_says_so_beside_the_list_and_over_it() {
    for width in [1000., 720.] {
        let mut cx = opened(false);
        cx.simulate_resize(width, 640.);
        goes(&mut cx, "99");
        assert!(cx.has_text("No account #99"), "{width}: {:?}", cx.texts());
        let is_over = cx.find("members-detail-close").is_some();
        assert_eq!(is_over, width == 720.);
        if is_over {
            cx.simulate_click("members-detail-close");
            assert!(cx.find("members-detail").is_none(), "the list alone");
        }
        cx.host().handle::<Query<Identity>>(|query| match query {
            identity::Query::Get { .. } => Err(Error::new("unavailable", "identity is restarting")),
            query => knows(everyone())(query),
        });
        goes(&mut cx, "9");
        assert!(
            cx.has_text("identity is restarting"),
            "{width}: {:?}",
            cx.texts()
        );
        cx.host().handle::<Query<Identity>>(knows(everyone()));
        cx.simulate_click("members-retry");
        cx.run_until_parked();
        assert!(cx.has_text("scout's bio"), "{width}: {:?}", cx.texts());
    }
}

#[test]
fn the_accounts_listed_stand_while_a_search_is_read() {
    for touch in TREES {
        let mut cx = opened(touch);
        if touch {
            cx.simulate_click("members-filter-open");
        }
        holds(&cx, lines::is_a_search);
        cx.simulate_input("members-filter", "ed");
        cx.run_until_parked();
        for row in ["members-row-7", "members-row-11", "members-row-9"] {
            assert!(cx.find(row).is_some(), "touch {touch}, {row}");
        }
        assert_eq!(cx.heard(), ["Reading the roster"], "touch {touch}");
        answers(&mut cx);
        assert!(cx.find("members-row-7").is_some(), "touch {touch}");
        assert!(cx.find("members-row-11").is_none(), "touch {touch}");
        assert_eq!(cx.heard(), ["1 account matches"], "touch {touch}");
    }
}

#[test]
fn a_link_that_names_no_account_says_so_over_the_list_until_one_is_chosen() {
    for touch in TREES {
        let mut cx = opened(touch);
        goes(&mut cx, "9");
        cx.simulate_link_to_nothing("nowhere");
        cx.simulate_click("members-row-9");
        cx.run_until_parked();
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}
