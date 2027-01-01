//! The reader's lists: what waits and what they answered, a row opening its request and Back
//! returning, and the lists read again as approvals moves.
use approvals::{Query, Request as Approval, Response as Answered};
use view::methods::{
    ChainFacts, ChainHeads, Changes, FactsPage, Head, HostNavigate, HostReturn, HostRoute,
    KeyState, Navigation, OpBulk, WatchKey,
};
use view::prelude::{HostSession, Query as Asks, Session};
use view::testing::TestAppContext;

use super::{
    Book, EDDY, NOON, ORTHORY, answered, archive, asked, hosting, one, press, rename, shows,
    sign_in, time_of,
};
use crate::Requests;

fn of_eddy(request: Approval) -> Approval {
    Approval {
        signers: vec![EDDY],
        ..request
    }
}

fn book() -> Book {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let limit = answered(limit, ORTHORY, 900, Answered::Sent);
    let notes = asked(2, "Pin the launch notes", one(rename("notes", "launch")));
    let door = asked(4, "Open the door to residents", one(rename("door", "open")));
    let old = asked(6, "Close the old door", one(rename("door", "shut")));
    Book::of(vec![
        answered(limit, ORTHORY, 950, Answered::Applied { height: 950 }),
        answered(notes, ORTHORY, 1204, Answered::Declined),
        asked(
            3,
            "Archive the old build room",
            one(archive("builds", true)),
        ),
        of_eddy(door),
        asked(
            5,
            "Rename the release room",
            one(rename("releases", "ships")),
        ),
        answered(of_eddy(old), EDDY, 1300, Answered::Ran),
    ])
}

fn alone(book: &Book) -> TestAppContext {
    listing(hosting(book))
}

fn listing(mut cx: TestAppContext) -> TestAppContext {
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

#[test]
fn opened_alone_it_lists_the_requests_that_wait_for_the_reader() {
    let cx = alone(&book());
    let texts = cx.texts();
    assert!(shows(&cx, "approval-waiting-3"), "{texts:?}");
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(!shows(&cx, "approval-waiting-4"));
    assert!(!shows(&cx, "approval-waiting-2"));
    assert!(cx.has_text("Archive the old build room"));
    assert!(cx.has_text("Archive a room · room builds"), "{texts:?}");
    assert!(cx.has_text("Asked by tech"));
    assert!(shows(&cx, "approval-waiting-count"));
    assert!(!shows(&cx, "approval"));
}

#[test]
fn a_head_that_moves_no_shown_age_draws_nothing() {
    const MINUTE: u64 = 60_000;
    let mut cx = alone(&book());
    let heads = cx.host().stream::<ChainHeads>();
    let head = |time| Head {
        time,
        ..Head::default()
    };
    heads.send(head(NOON + 210 * MINUTE));
    cx.run_until_parked();
    let renders = cx.renders();
    heads.send(head(NOON + 211 * MINUTE));
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders);
    heads.send(head(NOON + 270 * MINUTE));
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders + 1);
}

#[test]
fn history_lists_the_readers_own_answers_newest_first_with_what_each_was() {
    let mut cx = alone(&book());
    press(&mut cx, "approval-tab-history");
    let texts = cx.texts();
    let at = |text: &str| texts.iter().position(|shown| shown == text);
    let newest = at("Pin the launch notes");
    let older = at("Raise the upload limit");
    assert!(newest.is_some(), "{texts:?}");
    assert!(newest < older, "{texts:?}");
    assert!(shows(&cx, "approval-answered-2-at-1204"));
    assert!(shows(&cx, "approval-answered-1-at-950"));
    assert!(shows(&cx, "approval-answered-1-at-900"));
    assert!(!shows(&cx, "approval-answered-6-at-1300"));
    assert!(!shows(&cx, "approval-waiting-3"));
    for word in ["Declined", "Done", "Sent"] {
        assert!(cx.has_text(word), "{word}: {texts:?}");
    }
    for said in [
        "Asked by tech · answered ",
        "Asked by tech · done without asking you, ",
    ] {
        let when = |text: &String| text.starts_with(said);
        assert!(texts.iter().any(when), "{said}: {texts:?}");
    }
}

#[test]
fn a_day_is_headed_once_around_an_answer_whose_time_the_node_does_not_keep() {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let limit = answered(limit, ORTHORY, 900, Answered::Sent);
    let notes = asked(2, "Pin the launch notes", one(rename("notes", "launch")));
    let cx = hosting(&Book::of(vec![
        answered(limit, ORTHORY, 950, Answered::Applied { height: 950 }),
        answered(notes, ORTHORY, 800, Answered::Declined),
    ]));
    cx.host().handle::<ChainFacts>(|_| {
        Ok(FactsPage {
            blocks: Vec::new(),
            listed_from: Some(901),
        })
    });
    let mut cx = listing(cx);
    press(&mut cx, "approval-tab-history");
    let texts = cx.texts();
    assert!(!cx.host().requests::<ChainFacts>().is_empty());
    assert!(!texts.iter().any(|text| text.contains("Explorer")));
    let day = view::design::day(time_of(950));
    let headed = texts.iter().filter(|text| **text == day).count();
    assert_eq!(headed, 1, "{texts:?}");
    for answer in ["1-at-950", "1-at-900", "2-at-800"] {
        let answer = format!("approval-answered-{answer}");
        assert!(shows(&cx, &answer), "{answer}: {texts:?}");
    }
}

#[test]
fn an_automatic_approval_still_says_so_without_a_time() {
    let mut book = book();
    book.without_moved = Some(1);
    let cx = hosting(&book);
    cx.host().handle::<ChainFacts>(|_| {
        Ok(FactsPage {
            blocks: Vec::new(),
            listed_from: Some(951),
        })
    });
    let mut cx = listing(cx);
    press(&mut cx, "approval-tab-history");
    assert!(
        cx.has_text("Asked by tech · done without asking you"),
        "{:?}",
        cx.texts()
    );
    let aria = &cx.interactivity("approval-answered-1-at-950").aria;
    assert!(
        aria.description
            .as_deref()
            .unwrap()
            .contains("done without asking you")
    );
}

#[test]
fn a_row_opens_its_request_and_back_returns_to_the_list_it_came_from() {
    let mut cx = alone(&book());
    press(&mut cx, "approval-tab-history");
    press(&mut cx, "approval-answered-2-at-1204");
    assert!(shows(&cx, "approval"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-page-back"));
    assert!(!shows(&cx, "approval-tabs"));
    assert!(cx.has_text("Pin the launch notes"));
    press(&mut cx, "approval-page-back");
    assert!(!shows(&cx, "approval"));
    assert!(shows(&cx, "approval-answered-2-at-1204"));
}

#[test]
fn a_picked_request_is_drawn_at_once_from_its_row_and_a_press_goes_once_it_is_read() {
    let book = book();
    let mut cx = alone(&book);
    cx.host().never::<Asks<approvals::Approvals>>();
    press(&mut cx, "approval-waiting-3");
    let texts = cx.texts();
    assert!(!shows(&cx, "approvals-reading"), "{texts:?}");
    assert!(cx.has_text("Archive the old build room"), "{texts:?}");
    assert!(cx.has_text("builds"), "{texts:?}");
    let verbs = ["approval-verb-0", "approval-verb-1"].map(|verb| shows(&cx, verb));
    assert_eq!(verbs, [true, true], "{texts:?}");
    press(&mut cx, "approval-verb-0");
    assert!(cx.host().requests::<OpBulk>().is_empty());
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| book.answer(query));
    cx.host().answer_held::<Asks<approvals::Approvals>>();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert!(shows(&cx, "approval-signature"), "{:?}", cx.texts());
}

#[test]
fn a_picked_decline_is_drawn_as_it_ended_from_the_start() {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let book = Book::of(vec![answered(limit, ORTHORY, 950, Answered::Declined)]);
    let mut cx = alone(&book);
    press(&mut cx, "approval-tab-history");
    cx.host().never::<Asks<approvals::Approvals>>();
    press(&mut cx, "approval-answered-1-at-950");
    let drawn = |cx: &TestAppContext| {
        let texts = cx.texts().into_iter();
        let said = texts.filter(|text| text.to_lowercase().contains("declined"));
        (shows(cx, "approval-badge"), said.collect::<Vec<_>>())
    };
    let once = (true, vec!["Declined by orthory".to_owned()]);
    assert_eq!(drawn(&cx), once);
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| book.answer(query));
    cx.host().answer_held::<Asks<approvals::Approvals>>();
    cx.run_until_parked();
    assert_eq!(drawn(&cx), once);
}

#[test]
fn a_picked_answer_is_drawn_at_once_with_what_the_reader_gave() {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let book = Book::of(vec![answered(limit, ORTHORY, 950, Answered::Ran)]);
    let mut cx = alone(&book);
    press(&mut cx, "approval-tab-history");
    cx.host().never::<Asks<approvals::Approvals>>();
    press(&mut cx, "approval-answered-1-at-950");
    let texts = cx.texts();
    assert!(cx.has_text("Raise the upload limit"), "{texts:?}");
    assert!(shows(&cx, "approval-signature"), "{texts:?}");
    assert!(!shows(&cx, "approval-verb-0"), "{texts:?}");
}

#[test]
fn a_wide_window_opens_a_request_beside_the_list() {
    let mut cx = alone(&book());
    cx.simulate_resize(1000., 700.);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-none-picked"), "{:?}", cx.texts());
    press(&mut cx, "approval-waiting-3");
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-waiting-5"));
    assert!(!shows(&cx, "approval-page-back"));
}

#[test]
fn the_empty_pane_speaks_of_ticks_only_where_the_rows_beside_it_take_them() {
    let mut cx = alone(&book());
    cx.simulate_resize(1000., 700.);
    cx.run_until_parked();
    let says = |cx: &TestAppContext| {
        [
            say!(pick_request_to_read_it_or),
            say!(pick_request_to_read_it),
        ]
        .map(|hint| cx.has_text(hint))
    };
    assert_eq!(says(&cx), [true, false], "{:?}", cx.texts());
    press(&mut cx, "approval-tab-history");
    assert!(shows(&cx, "approval-none-picked"), "{:?}", cx.texts());
    assert_eq!(says(&cx), [false, true], "{:?}", cx.texts());

    let door = asked(4, "Open the door to residents", one(rename("door", "open")));
    let mut cx = alone(&Book::of(vec![door]));
    cx.simulate_resize(1000., 700.);
    cx.run_until_parked();
    assert_eq!(says(&cx), [false, true], "one request has no tick");
    press(&mut cx, "approval-tab-history");
    assert_eq!(says(&cx), [false, false], "nothing is there to pick");
}

#[test]
fn the_phones_back_leaves_a_picked_request_and_the_lists_have_nowhere_back() {
    let mut cx = alone(&book());
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert_eq!(cx.back_handler(), None);
    press(&mut cx, "approval-waiting-3");
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-3"));
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_list_with_nothing_in_it_says_so() {
    let mut cx = alone(&Book::default());
    assert!(cx.has_text("Nothing waits for you"), "{:?}", cx.texts());
    press(&mut cx, "approval-tab-history");
    assert!(cx.has_text("No answers yet"), "{:?}", cx.texts());
}

#[test]
fn the_tabs_come_with_how_many_wait_so_neither_moves_under_a_hand() {
    for width in [400., 1000.] {
        let book = book();
        let mut cx = hosting(&book);
        cx.host().never::<Asks<approvals::Approvals>>();
        cx.open::<Requests>();
        cx.simulate_resize(width, 700.);
        sign_in(&cx, ORTHORY);
        cx.run_until_parked();
        assert!(shows(&cx, "approvals-list-reading"), "{:?}", cx.texts());
        assert!(!shows(&cx, "approval-tab-history"), "{:?}", cx.texts());
        cx.host()
            .handle::<Asks<approvals::Approvals>>(move |query| book.answer(query));
        cx.host().answer_held::<Asks<approvals::Approvals>>();
        cx.run_until_parked();
        assert!(shows(&cx, "approval-tab-history"), "{:?}", cx.texts());
        assert!(shows(&cx, "approval-waiting-count"), "{:?}", cx.texts());
        assert!(!shows(&cx, "approvals-list-reading"), "{:?}", cx.texts());
    }
}

#[test]
fn a_refused_list_says_why_and_retry_reads_it_again() {
    let book = book();
    let mut cx = hosting(&book);
    let read = book.clone();
    let unavailable = "approvals is not answering";
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| match query {
            Query::WaitingFor { .. } => Err(view::host::Error::new("unavailable", unavailable)),
            other => read.answer(other),
        });
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    assert!(cx.has_text(unavailable), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-waiting-3"));
    assert!(shows(&cx, "approval-tab-history"), "{:?}", cx.texts());
    cx.host().never::<Asks<approvals::Approvals>>();
    press(&mut cx, "approval-waiting-retry");
    assert!(!cx.has_text(unavailable), "it is read again");
    assert!(
        shows(&cx, "approval-tab-history"),
        "the tabs stay meanwhile"
    );
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| book.answer(query));
    cx.host().answer_held::<Asks<approvals::Approvals>>();
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-3"), "{:?}", cx.texts());
}

#[test]
fn another_account_signing_in_reads_its_own_lists() {
    let mut cx = alone(&book());
    press(&mut cx, "approval-tick-3");
    sign_in(&cx, EDDY);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-4"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-waiting-3"));
    assert!(!shows(&cx, "approval-gathered-bar"));
}

#[test]
fn the_lists_are_read_again_when_approvals_changes() {
    let book = book();
    let mut cx = alone(&book);
    book.ask(asked(
        7,
        "Archive the lab room",
        one(rename("lab", "attic")),
    ));
    let changes = cx.host().stream::<Changes<approvals::Approvals>>();
    changes.send(None);
    cx.run_until_parked();
    assert!(shows(&cx, "approval-waiting-7"), "{:?}", cx.texts());
}

#[test]
fn approving_a_picked_request_moves_it_from_waiting_to_history() {
    let mut cx = alone(&book());
    press(&mut cx, "approval-waiting-3");
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    press(&mut cx, "approval-page-back");
    assert!(!shows(&cx, "approval-waiting-3"));
    assert!(shows(&cx, "approval-waiting-5"));
    press(&mut cx, "approval-tab-history");
    assert!(shows(&cx, "approval-answered-3-at-43"));
}

#[test]
fn a_send_still_out_stays_with_its_request_and_no_second_one_starts() {
    let book = book();
    let mut cx = alone(&book);
    cx.host().never::<OpBulk>();
    press(&mut cx, "approval-waiting-3");
    press(&mut cx, "approval-verb-0");
    press(&mut cx, "approval-page-back");
    press(&mut cx, "approval-waiting-5");
    for verb in ["approval-verb-0", "approval-verb-1"] {
        let idle = cx.interactivity(verb).on_click.is_none();
        assert!(idle, "{verb} of request 5 takes no press it would drop");
    }
    press(&mut cx, "approval-page-back");
    press(&mut cx, "approval-waiting-3");
    let busy = cx.interactivity("approval-verb-0").on_click.is_none();
    assert!(busy, "the verb sent for request 3 is still out");
    press(&mut cx, "approval-page-back");
    press(&mut cx, "approval-waiting-5");
    cx.host().handle::<OpBulk>(move |steps| Ok(book.run(steps)));
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    let takes = cx.interactivity("approval-verb-0").on_click.is_some();
    assert!(takes, "once it is over the others can be answered");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
}

#[test]
fn a_picked_request_is_restored_with_its_way_back() {
    let book = book();
    let mut cx = alone(&book);
    press(&mut cx, "approval-waiting-3");
    let snapshot = cx.snapshot().unwrap();
    let mut again = hosting(&book);
    let restored = again.restore::<Requests>(&snapshot);
    assert!(restored.is_ok());
    sign_in(&again, ORTHORY);
    again.run_until_parked();
    assert!(shows(&again, "approval-page-back"));
    assert!(shows(&again, "approval-verb-0"));
}

#[test]
fn a_picked_request_and_a_linked_one_are_places_of_the_windows_history() {
    let mut cx = alone(&book());
    cx.simulate_touch(true);
    cx.run_until_parked();
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), None, "the lists are the root, unnamed");
    for tab in ["approval-tab-history", "approval-tab-waiting"] {
        cx.simulate_turn(tab);
    }
    press(&mut cx, "approval-waiting-3");
    assert_eq!(last(&cx), Some(Navigation::Visit(b"3".to_vec())));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"3".to_vec())));
    cx.host().stream::<HostReturn>().send(b"3/picked".to_vec());
    cx.run_until_parked();
    let picked = Navigation::Replace(b"3".to_vec());
    assert_eq!(last(&cx), Some(picked));
    assert!(shows(&cx, "approval-page-back"));
    assert_eq!(cx.back_handler(), None, "Back from there is the window's");
    press(&mut cx, "approval-page-back");
    assert_eq!(last(&cx), Some(Navigation::Back));
}

#[test]
fn whoever_only_reads_is_told_so_and_led_to_no_account() {
    let mut cx = hosting(&book());
    cx.open::<Requests>();
    cx.host().stream::<HostSession>().send(Session {
        chain_id: super::CHAIN.into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(!shows(&cx, "approvals-nobody"), "{:?}", cx.texts());
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.has_text("You can only read here."), "{:?}", cx.texts());
    assert!(!shows(&cx, "approvals-nobody-account"));
}
