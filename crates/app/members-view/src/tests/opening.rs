//! What a page says from the press that opens it until it is read, and what stands there meanwhile.
use super::*;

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
fn a_group_or_a_policy_is_not_named_by_its_number_while_it_is_read() {
    for touch in TREES {
        for (route, heading, name) in [
            ("group/4", "members-group-page-heading", "deployers"),
            ("policy/30", "members-policy-page-heading", "deploy"),
        ] {
            let mut cx = opened(touch);
            cx.host().never::<Query<ownership::Ownership>>();
            goes(&mut cx, route);
            let title = owned::words(cx.node(heading));
            assert_eq!(title, "", "touch {touch}, {route}");
            owned::owned(&mut cx);
            cx.host().answer_held::<Query<ownership::Ownership>>();
            cx.run_until_parked();
            let title = owned::words(cx.node(heading));
            assert_eq!(title, name, "touch {touch}, {route}");
        }
    }
}

#[test]
fn the_accounts_listed_stand_while_a_search_is_read() {
    for touch in TREES {
        let mut cx = opened(touch);
        if touch {
            cx.simulate_click("members-filter-open");
        }
        holds(&cx, |query| matches!(query, identity::Query::Named { .. }));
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
