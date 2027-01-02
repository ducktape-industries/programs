//! Taking an app's last update back: the version before goes in again where its records still read, no
//! running app needs the newer one, and what was undone is offered no more.
use std::cell::Cell;

use super::releases::released_on;
use super::*;

fn accounts_ran(runs: u8, before: u8) -> Network {
    Network {
        accounts_offered: runs,
        ran: vec![("identity", runs, before)],
        ..Network::default()
    }
}

/// The change that puts `code` in the place of `from`, which Accounts runs.
fn over(from: u8, code: u8) -> Step {
    Step {
        expected: Some(blob(from)),
        ..to("identity", code, 5)
    }
}

#[test]
fn the_last_update_is_undone_by_a_vote_one_press_starts_and_not_offered_again() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..accounts_ran(IDENTITY, LIVE)
        });
        press(&mut cx, "app-identity");
        reads(
            &cx,
            &[
                "Up to date with what the connected computer offers.",
                "Last update",
                "today, 3:39 PM",
                say!(if_this_version_does_not),
            ],
        );
        press(&mut cx, "apps-undo");
        let says = "This undoes the last update of Accounts: the version before it comes back.";
        let back = vote(vec![over(IDENTITY, LIVE)]);
        assert_eq!(started(&cx), [(back, says.to_owned())]);
        assert!(put(&cx).is_empty());
        reads(
            &cx,
            &[
                "Waiting for approval",
                "The request is to go back to the version before.",
            ],
        );
        has_none(&cx, &["apps-undo"]);

        agreed(&mut cx, &chain);
        reads(
            &cx,
            &[
                "Undoing",
                "Goes back to the version before around 3:41 PM",
                "Until then it runs as it does now.",
                "Ask to take it back",
            ],
        );
        has_none(&cx, &["apps-undo"]);

        comes(&mut cx, &chain, LANDS);
        reads(
            &cx,
            &[
                "The last update was undone here, so this runs the version from before it. That update is not offered again. A newer one is.",
            ],
        );
        has_none(&cx, &["apps-undo", "apps-update"]);
    }
}

#[test]
fn a_screen_goes_back_to_the_screen_before_even_where_the_pack_offers_a_program() {
    let mut cx = network(Network {
        screens: vec![BOARD],
        ran: vec![(BOARD, LIVE, NEW_VALSET)],
        offers: vec![offered(BOARD, "Board", NEW_CHAT)],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{BOARD}"));
    press(&mut cx, "apps-undo");
    assert_eq!(asked(&cx), [vote(vec![screen_to(BOARD, NEW_VALSET)])]);
}

#[test]
fn undo_in_korean_names_the_version_before_the_last_update_in_the_request() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_locale(&["ko"]);
        let network = Network {
            touch,
            ..accounts_ran(IDENTITY, LIVE)
        };
        let (mut cx, chain) = open_in(network, cx);
        press(&mut cx, "app-identity");
        press(&mut cx, "apps-undo");
        let note = "Accounts 앱을 마지막 업데이트 직전 버전으로 되돌립니다.";
        let back = vote(vec![over(IDENTITY, LIVE)]);
        assert_eq!(started(&cx), [(back, note.to_owned())]);
        reads(&cx, &["이전 버전으로 되돌려 달라는 요청입니다."]);
        agreed(&mut cx, &chain);
        reads(&cx, &["그전까지는 현재 버전으로 실행됩니다."]);
        comes(&mut cx, &chain, LANDS);
        reads(
            &cx,
            &[
                "마지막 업데이트를 되돌려 이전 버전을 사용 중입니다. 되돌린 업데이트는 다시 제공되지 않지만 다음 업데이트는 받을 수 있습니다.",
            ],
        );
        has_none(&cx, &["apps-undo", "apps-update"]);
    }
}

#[test]
fn an_undo_whose_press_was_spent_goes_by_the_next_without_reading_every_app_again() {
    let mut cx = network(accounts_ran(IDENTITY, LIVE));
    let read = |cx: &TestAppContext| {
        let asked = cx.host().requests::<BlobSection>().into_iter();
        asked.filter(|ask| ask.name == CALLS_SECTION).count()
    };
    let back = vote(vec![over(IDENTITY, LIVE)]);
    press(&mut cx, "app-identity");
    cx.host().spends_the_press();
    press(&mut cx, "apps-undo");
    reads(
        &cx,
        &[say!(everything_is_ready_press_once), "Ask to undo it"],
    );
    let refused = std::slice::from_ref(&back);
    assert_eq!(asked(&cx), refused, "the one the host refused");

    let read_once = read(&cx);
    assert!(read_once > 0);
    press(&mut cx, "apps-undo");
    assert_eq!(asked(&cx), [back.clone(), back]);
    assert_eq!(read(&cx), read_once);
    reads(&cx, &["Waiting for approval"]);
}

#[test]
fn an_undoing_is_taken_back_before_it_lands() {
    let (mut cx, chain) = on_chain(accounts_ran(IDENTITY, LIVE));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-undo");
    agreed(&mut cx, &chain);
    press(&mut cx, "apps-take-back");
    assert_eq!(asked(&cx).last(), Some(&takes_back(&["identity"])));
    agreed(&mut cx, &chain);
    reads(&cx, &[say!(if_this_version_does_not)]);
}

#[test]
fn an_update_a_running_app_needs_is_undone_only_after_that_apps() {
    let needs_it = [
        (
            LIVE,
            "Programs needs this version. Undo the last update of Programs first, then this one.",
        ),
        (
            NEW_PROGRAMS,
            "This update cannot be undone: Programs needs this version.",
        ),
    ];
    for (before, says) in needs_it {
        let mut cx = network(Network {
            runs: vec![("identity", 5), ("programs", 9)],
            ran: vec![
                ("identity", IDENTITY, LIVE),
                ("programs", NEW_PROGRAMS, before),
            ],
            ..Network::default()
        });
        press(&mut cx, "app-identity");
        press(&mut cx, "apps-undo");
        assert!(started(&cx).is_empty());
        reads(&cx, &[says]);
    }
}

pub(super) fn brings_the_code_by_the_press(cx: &TestAppContext) {
    let is_here = Rc::new(Cell::new(false));
    let arrives = is_here.clone();
    cx.host().ends::<OpPut>(move |put| {
        arrives.set(true);
        holds(put)
    });
    cx.host().handle::<BlobSection>(move |ask| {
        let comes = [MOVES_RECORDS, TAKES_EVERY_LINK].map(code);
        let is_away = comes.contains(&ask.id) && !is_here.get();
        Ok((!is_away).then(|| Sectioned {
            section: section(&ask.id, &ask.name, RUNNING, &[], &[], &[]),
        }))
    });
}

#[test]
fn an_update_nobody_can_undo_says_so_before_it_is_sent_and_after_it_landed() {
    let cases = [
        (
            LIVE,
            "it changes how Accounts keeps its records, and the version before it cannot read them",
            "it changed how Accounts keeps its records, and the version before it cannot read them",
        ),
        (
            NAMES_NO_WALK,
            "the version that runs now does not say how it keeps its records",
            "the version before it does not say how it keeps its records",
        ),
    ];
    for (runs, before, after) in cases {
        let says = format!("This update cannot be undone: {before}.");
        let offered = || Network {
            accounts_offered: MOVES_RECORDS,
            ..accounts_ran(runs, IDENTITY)
        };
        let motion = vote(vec![over(runs, MOVES_RECORDS)]);

        let mut cx = network(offered());
        press(&mut cx, "app-identity");
        reads(&cx, &[&says]);
        press(&mut cx, "apps-update");
        let told = std::slice::from_ref(&motion);
        assert_eq!(asked(&cx), told, "told as the pane opened");

        let mut cx = network(Network {
            otherwise: brings_the_code_by_the_press,
            ..offered()
        });
        press(&mut cx, "app-identity");
        assert!(!cx.has_text(&says));
        press(&mut cx, "apps-update");
        assert!(started(&cx).is_empty(), "the code came by this press");
        reads(&cx, &[&says]);
        press(&mut cx, "apps-update-checked");
        assert_eq!(asked(&cx), [motion]);

        let mut cx = network(accounts_ran(MOVES_RECORDS, runs));
        press(&mut cx, "app-identity");
        let says = format!("This update cannot be undone: {after}.");
        reads(&cx, &["Last update", &says]);
        assert!(cx.find("apps-undo").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn the_vote_for_all_names_every_update_that_cannot_be_undone() {
    let mut cx = network(Network {
        accounts_offered: MOVES_RECORDS,
        crosspond_offered: MOVES_RECORDS,
        runs: vec![("identity", 5), (CROSSPOND, 6), ("x/rooms", 7)],
        offers: vec![offered("x/rooms", "Rooms", MOVES_RECORDS)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &[
            "The updates of Crosspond, Accounts and Rooms cannot be undone. Each app's own page says why.",
        ],
    );
    press(&mut cx, "app-x/rooms");
    reads(
        &cx,
        &[
            "This update cannot be undone: it changes how Rooms keeps its records, and the version before it cannot read them.",
            "Ask to update",
        ],
    );
    press(&mut cx, "apps-update");
    let rooms = to("x/rooms", MOVES_RECORDS, 7);
    assert_eq!(asked(&cx), [vote(vec![rooms])]);
}

#[test]
fn a_version_before_that_no_longer_fits_an_app_it_calls_stays_away_and_names_it() {
    let mut cx = network(accounts_ran(IDENTITY, CALLS_ANOTHER_CROSSPOND));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-undo");
    assert!(started(&cx).is_empty());
    let why = "The version before it does not fit the Crosspond that runs here now.";
    reads(&cx, &[why]);
}

#[test]
fn a_version_before_whose_screen_asks_an_app_what_that_one_does_not_know_comes_back() {
    let mut cx = network(accounts_ran(IDENTITY, SCREEN_ALONE));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-undo");
    assert_eq!(asked(&cx), [vote(vec![over(IDENTITY, SCREEN_ALONE)])]);
}

#[test]
fn a_vote_others_started_to_undo_it_is_shown_in_place_of_a_second() {
    let mut cx = network(Network {
        needed: 2,
        motions: vec![cast(&vote(vec![over(IDENTITY, LIVE)]), &[1])],
        ..accounts_ran(IDENTITY, LIVE)
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Waiting for approval",
            "1 of 2 approved",
            "The request is to go back to the version before.",
        ],
    );
    has_none(&cx, &["apps-undo", "apps-update"]);
}

#[test]
fn where_updates_come_as_releases_the_undo_names_them() {
    let releases = Releases {
        arrivals: vec![releases::arrival(
            2,
            releases::new_code("identity", IDENTITY),
            release::State::Landed,
        )],
        origins: Some(vec![
            (blob(IDENTITY), released_on(release::STABLE, 42)),
            (blob(LIVE), released_on(release::STABLE, 41)),
        ]),
        ..Releases::default()
    };
    let (mut cx, chain) = on_chain(Network {
        ran: vec![("identity", IDENTITY, LIVE)],
        ..releases::on_release(releases)
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Up to date with what sealpond released.",
            "sealpond · release 42",
            "sealpond · release 41",
        ],
    );
    press(&mut cx, "apps-undo");
    agreed(&mut cx, &chain);
    reads(&cx, &["Goes back to release 41 around 3:41 PM"]);
    comes(&mut cx, &chain, LANDS);
    reads(
        &cx,
        &[
            "Runs sealpond · release 41 again. Release 42 was undone here, so it is not offered again. The next release is.",
        ],
    );
}
