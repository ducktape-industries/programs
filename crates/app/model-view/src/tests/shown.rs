//! What the page shows of the accounts and in which order, and what moves on it while somebody looks: the
//! calls under way, and a limit that ends.
use view::methods::{ChainHeads, Head};

use super::*;

const MINA: u64 = 16;
const TECH: u64 = 21;
const REVIEWER: u64 = 56;

fn limited(name: &str, until: u64) -> AccountStatus {
    let mut limited = held(name, None, State::Ready);
    limited.restricted_until = Some(until);
    limited
}

fn used(name: &str, used: u64, reset: u64) -> AccountStatus {
    let mut read = held(name, None, State::Ready);
    let mut seen = seen("seven_day", used);
    seen.window.reset = reset;
    read.observations.periods = vec![seen];
    read
}

fn signed_out(name: &str) -> AccountStatus {
    held(name, None, State::Lapsed("revoked".into()))
}

fn of_mina(mut account: AccountStatus) -> AccountStatus {
    account.account.owner = MINA;
    account
}

/// One that is ready, one limited and one signed out, the limited one Mina's.
fn three() -> Vec<AccountStatus> {
    vec![
        held("one", None, State::Ready),
        of_mina(limited("two", NOON + HOUR)),
        signed_out("three"),
    ]
}

/// The accounts there are rows of, in the order the page has them.
fn rows(cx: &TestAppContext, names: &[&'static str]) -> Vec<&'static str> {
    let shown = cx.texts();
    let at = |name: &str| shown.iter().position(|said| said == name);
    let mut rows: Vec<_> = names
        .iter()
        .filter_map(|name| Some((at(name)?, *name)))
        .collect();
    rows.sort_unstable();
    rows.into_iter().map(|(_, name)| name).collect()
}

const THREE: [&str; 3] = ["one", "two", "three"];

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
}

fn both(shows: impl Fn(&mut TestAppContext, &Sent), accounts: Vec<AccountStatus>) {
    for touch in [false, true] {
        let (mut cx, sent) = seated(accounts.clone());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        shows(&mut cx, &sent);
    }
}

#[test]
fn the_people_sheet_keeps_its_height_but_sort_fits_its_fixed_choices() {
    let (mut cx, _) = seated(three());
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    tap(&mut cx, "accounts-sort");
    let view::wire::Node::Sheet { detents, .. } = cx.node("account-sheet") else {
        panic!("the Sort sheet");
    };
    assert!(detents.is_empty());
    cx.simulate_dismiss("account-sheet");
    cx.run_until_parked();
    tap(&mut cx, "accounts-adder");
    cx.assert_steady_sheet("account-sheet");
}

fn head_of(cx: &TestAppContext) -> Option<String> {
    cx.interactivity("accounts-ready")
        .aria
        .label
        .as_ref()
        .map(ToString::to_string)
}

#[test]
fn the_next_refill_has_the_whole_line_below_the_add_button_in_a_narrow_pane() {
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        let page = view::testing::laid::laid(cx.node("models-column"), cx.styles(), 358.);
        let time = page
            .place("accounts-next")
            .expect("when the next one is back");
        let add = page.place("accounts-add").expect("the add button");
        let row = page.place("account-anthropic-one").expect("the first row");
        assert!(time.top >= add.bottom);
        assert_eq!((time.left, time.right), (row.left, row.right));
    };
    both(shows, three());
}

#[test]
fn a_tab_for_each_standing_shows_the_accounts_that_stand_so() {
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        let tabs = ["all", "ready", "limited", "signed_out"];
        for tab in tabs {
            assert!(cx.find(&format!("accounts-tab-{tab}")).is_some(), "{tab}");
        }
        assert!(cx.find("accounts-tab-waiting").is_none(), "none waits");
        let at = limits_view::moment(NOON + HOUR, NOON);
        let next = format!("The next one is back {at}");
        assert_eq!(head_of(cx).as_deref(), Some("1 of 3 ready"));
        assert!(super::shows(cx, &next), "{:?}", cx.texts());
        tap(cx, "accounts-tab-limited");
        assert_eq!(rows(cx, &THREE), ["two"]);
        assert_eq!(head_of(cx).as_deref(), Some("1 of 3 ready"));
        assert!(cx.find("account-tank-anthropic-one").is_some());
        assert!(super::shows(cx, &next), "it is said of all there are");
        tap(cx, "accounts-tab-all");
        assert_eq!(rows(cx, &THREE), THREE);
    };
    both(shows, three());
}

#[test]
fn the_picture_is_drawn_only_where_some_amount_was_read() {
    let unread = ["one", "two"].map(|name| held(name, None, State::Ready));
    let (cx, _) = seated(unread.to_vec());
    assert!(cx.find("accounts-tanks").is_none(), "{:?}", cx.texts());
    let one_read = vec![unread[0].clone(), used("two", 370_000, NOON + HOUR)];
    let (cx, _) = seated(one_read);
    assert!(cx.find("account-tank-anthropic-one").is_some());
}

#[test]
fn a_time_under_a_tank_parts_only_between_its_words() {
    let (cx, _) = seated(three());
    let shown = cx.texts();
    assert!(shown.iter().any(|said| said == "PM"), "{shown:?}");
}

#[test]
fn accounts_that_all_stand_alike_have_no_tabs() {
    let alike = ["one", "two"].map(|name| held(name, None, State::Ready));
    let (cx, _) = seated(alike.to_vec());
    assert!(cx.find("accounts-tabs").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_tab_picked_stays_as_its_last_account_leaves_it_and_shows_the_way_back() {
    let (mut cx, _) = seated(three());
    tap(&mut cx, "accounts-tab-limited");
    let ready = THREE.map(|name| held(name, None, State::Ready));
    holding(&cx, ready.to_vec());
    moved(&mut cx);
    assert!(cx.find("accounts-tab-limited").is_some());
    assert!(cx.find("accounts-none-shown").is_some(), "{:?}", cx.texts());
    tap(&mut cx, "accounts-show-all");
    assert_eq!(rows(&cx, &THREE), THREE);
    assert!(cx.find("accounts-tab-limited").is_none());
}

#[test]
fn accounts_are_picked_by_who_added_them_and_the_tabs_count_those() {
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        choose(cx, "accounts-adder", &MINA.to_string());
        assert_eq!(rows(cx, &THREE), ["two"]);
        assert!(cx.find("accounts-tab-signed_out").is_none(), "none of hers");
        assert!(super::shows(cx, "Added by Mina"), "{:?}", cx.texts());
        choose(cx, "accounts-adder", &EDDY.to_string());
        assert_eq!(rows(cx, &THREE), ["one", "three"]);
        choose(cx, "accounts-adder", "anyone");
        assert_eq!(rows(cx, &THREE), THREE);
    };
    both(shows, three());
    let (cx, _) = seated(vec![held("one", None, State::Ready)]);
    assert!(cx.find("accounts-adder").is_none(), "one person added them");
    assert!(cx.find("accounts-sort").is_none(), "one has no order");
}

#[test]
fn the_accounts_of_a_provider_are_sorted_by_what_is_left_and_by_the_next_reset() {
    let names = ["out", "half", "later", "fresh", "sooner", "unread"];
    let accounts = vec![
        signed_out("out"),
        used("half", 500_000, NOON + 9 * HOUR),
        limited("later", NOON + 5 * HOUR),
        used("fresh", 20_000, NOON + 3 * HOUR),
        limited("sooner", NOON + 2 * HOUR),
        held("unread", None, State::Ready),
    ];
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        assert_eq!(rows(cx, &names), names, "in the order calls use them");
        choose(cx, "accounts-sort", "left");
        let by_what_is_left = ["fresh", "half", "unread", "sooner", "later", "out"];
        assert_eq!(rows(cx, &names), by_what_is_left);
        choose(cx, "accounts-sort", "reset");
        let by_reset = ["sooner", "fresh", "later", "half", "unread", "out"];
        assert_eq!(rows(cx, &names), by_reset);
        choose(cx, "accounts-sort", "use");
        assert_eq!(rows(cx, &names), names);
    };
    both(shows, accounts);
}

#[test]
fn an_account_is_moved_past_the_one_shown_beside_it_and_only_in_the_order_calls_use() {
    let accounts = vec![
        held("one", None, State::Ready),
        limited("two", NOON + HOUR),
        held("three", None, State::Ready),
    ];
    let shows = |cx: &mut TestAppContext, sent: &Sent| {
        in_the_owners_group(cx, true);
        cx.host().stand::<ownership_role::Contract>().moved();
        cx.run_until_parked();
        tap(cx, "accounts-tab-ready");
        act(cx, "anthropic-three", "up");
        let ahead = model::Op::Ahead {
            provider: "anthropic".into(),
            name: "three".into(),
            of: "one".into(),
        };
        assert_eq!(*sent.borrow(), [ahead]);
        choose(cx, "accounts-sort", "left");
        assert!(!offers(cx, "anthropic-three", "up"), "{:?}", cx.texts());
    };
    both(shows, accounts);
}

#[test]
fn what_was_picked_is_there_again_as_the_view_is() {
    let (mut cx, _) = seated(three());
    tap(&mut cx, "accounts-tab-limited");
    choose(&mut cx, "accounts-sort", "reset");
    let saved = cx.snapshot().expect("the view is saved");
    cx.restore::<Models>(&saved).expect("and restored");
    frame(&mut cx, FrameLayout::Fill);
    cx.run_until_parked();
    assert_eq!(rows(&cx, &THREE), ["two"]);
    assert!(shows(&cx, "Next reset first"), "{:?}", cx.texts());
}

#[test]
fn a_link_to_an_account_that_is_not_shown_shows_it() {
    let (mut cx, _) = seated(three());
    tap(&mut cx, "accounts-tab-limited");
    cx.host()
        .stream::<HostRoute>()
        .send("anthropic/one".to_owned());
    cx.run_until_parked();
    assert_eq!(rows(&cx, &THREE), THREE);
}

#[test]
fn an_account_at_work_says_how_many_answers_and_for_whom_until_they_end() {
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        let heard = |cx: &TestAppContext, name: &str| {
            let mark = cx.interactivity(&format!("account-at-work-anthropic-{name}"));
            mark.aria.label.as_ref().map(ToString::to_string)
        };
        assert_eq!(heard(cx, "one"), None);
        let calls = [("one", TECH), ("one", REVIEWER), ("one", TECH)];
        answering(cx, three(), &calls);
        moved(cx);
        let said = heard(cx, "one").expect("it is at work");
        assert!(said.starts_with("3 answers on the way"), "{said}");
        assert_eq!(heard(cx, "two"), None);
        answering(cx, three(), &calls[..1]);
        moved(cx);
        let said = heard(cx, "one").expect("one is left");
        assert!(said.starts_with("1 answer on the way"), "{said}");
        holding(cx, three());
        moved(cx);
        assert_eq!(heard(cx, "one"), None);
    };
    both(shows, three());
}

#[test]
fn several_faces_share_the_width_of_their_own_column_even_at_its_narrowest() {
    let shows = |cx: &mut TestAppContext, _: &Sent| {
        answering(cx, three(), &[("one", TECH), ("one", REVIEWER)]);
        moved(cx);
        let level = cx.node("account-level-anthropic-one");
        for width in [34., 96.] {
            let drawn = view::testing::laid::laid(level, cx.styles(), width);
            let face = |who| drawn.place(&format!("asker-{who}")).expect("face");
            let (one, two) = (face(TECH), face(REVIEWER));
            assert!(one.left >= 0. && one.left < two.left, "{one:?} {two:?}");
            assert!(two.right <= width, "{width}: {two:?}");
            assert_eq!(one.width(), two.width());
        }
    };
    both(shows, three());
}

#[test]
fn a_call_that_ends_draws_the_mark_of_its_account_and_nothing_around_it() {
    let (mut cx, _) = seated(three());
    let calls = [("one", REVIEWER), ("one", TECH), ("one", TECH)];
    answering(&cx, three(), &calls);
    moved(&mut cx);
    cx.drawn_until_parked();
    answering(&cx, three(), &calls[..2]);
    cx.host().stand::<model::Model>().moved();
    let drawn: Vec<String> = cx.drawn_until_parked().into_iter().collect();
    assert_eq!(drawn, ["account-at-work-anthropic-one"]);
    answering(&cx, three(), &calls[..1]);
    cx.host().stand::<model::Model>().moved();
    let drawn: BTreeSet<String> = cx.drawn_until_parked().into_iter().collect();
    let changed = [
        "account-at-work-anthropic-one",
        "account-level-anthropic-one",
    ];
    assert_eq!(drawn, BTreeSet::from(changed.map(str::to_owned)));
}

fn asked_what_is_under_way(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Query<model::Model>>().into_iter();
    asked
        .filter(|query| matches!(query, model::Query::UnderWay { .. }))
        .count()
}

#[test]
fn the_calls_are_not_followed_while_nobody_sees_the_page() {
    let (mut cx, _) = seated(three());
    cx.simulate_drawn(false);
    cx.run_until_parked();
    let asked = asked_what_is_under_way(&cx);
    let said = cx.host().stand::<model::Model>().moved();
    let follows = |query: &model::Query| matches!(query, model::Query::UnderWay { .. });
    assert!(!said.iter().any(follows), "{said:?}");
    assert_eq!(asked_what_is_under_way(&cx), asked);
    answering(&cx, three(), &[("one", TECH)]);
    cx.simulate_drawn(true);
    cx.run_until_parked();
    assert!(asked_what_is_under_way(&cx) > asked);
    let mark = cx.interactivity("account-at-work-anthropic-one");
    assert!(mark.aria.label.is_some(), "{:?}", cx.texts());
}

#[test]
fn a_limit_that_ends_is_read_with_the_block_that_ends_it_and_marked_once() {
    let (mut cx, _) = seated(three());
    let heads = cx.host().stream::<ChainHeads>();
    let row = "account-standing-anthropic-two";
    assert!(cx.find(&format!("{row}-0")).is_some());
    let accounts_read = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Query<model::Model>>().into_iter();
        asked
            .filter(|query| matches!(query, model::Query::Status { .. }))
            .count()
    };
    let read = accounts_read(&cx);
    let head = |cx: &mut TestAppContext, time: u64| {
        heads.send(Head {
            height: 9,
            time,
            ..Head::default()
        });
        cx.run_until_parked();
    };
    head(&mut cx, NOON + HOUR - 1);
    assert_eq!(accounts_read(&cx), read, "nothing turned yet");
    let mut ready = three();
    for account in &mut ready {
        account.as_of = NOON + HOUR + 60_000;
        account.restricted_until = None;
    }
    holding(&cx, ready);
    head(&mut cx, NOON + HOUR + 60_000);
    assert_eq!(head_of(&cx).as_deref(), Some("2 of 3 ready"));
    assert!(cx.find(&format!("{row}-1")).is_some(), "it is marked");
    assert!(cx.find("account-standing-anthropic-one-0").is_some());
    let read = accounts_read(&cx);
    head(&mut cx, NOON + 2 * HOUR);
    assert_eq!(accounts_read(&cx), read, "nothing more is to come");
}
