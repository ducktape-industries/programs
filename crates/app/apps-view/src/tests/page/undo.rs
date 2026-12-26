//! Taking an app's last update back: the version before goes in again where its records still read, no
//! running app needs the newer one, and what was undone is offered no more.
use super::releases::released_on;
use super::*;

const AT: u64 = HEIGHT + 2 * NOTICE;
const MAY_COME_BACK: &str = "If this version does not work here, the one before it can come back. What was written since is kept.";

fn accounts_ran(runs: u8, before: u8) -> Network {
    Network {
        accounts_offered: runs,
        ran: vec![("identity", runs, before)],
        ..Network::default()
    }
}

fn goes_back(from: u8, to: u8) -> Op {
    let Op::ScheduleOver { scheduled, .. } = over("identity", to, 5, AT) else {
        unreachable!("over schedules over");
    };
    Op::ScheduleOver {
        scheduled,
        expected: Some(blob(from)),
    }
}

fn lands(cx: &mut TestAppContext, chain: &Held, height: &Rc<Cell<u64>>) {
    height.set(AT);
    chain.borrow_mut().lands();
    cx.host().stream::<ChainHeads>().send(Head {
        height: AT,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn votes(cx: &TestAppContext) -> Vec<valset::Op> {
    cx.host().requests::<Submit<Valset>>()
}

#[test]
fn the_last_update_is_undone_by_one_press_and_not_offered_again() {
    for touch in [false, true] {
        let height = Rc::new(Cell::new(HEIGHT));
        let (mut cx, chain) = on_chain(Network {
            touch,
            height: height.clone(),
            ..accounts_ran(IDENTITY, LIVE)
        });
        press(&mut cx, "app-identity");
        reads(
            &cx,
            &[
                "Up to date with what this node offers.",
                "Last update",
                "today, 3:39 PM",
                MAY_COME_BACK,
            ],
        );
        press(&mut cx, "apps-undo");
        assert_eq!(votes(&cx), [voted(&goes_back(IDENTITY, LIVE))]);
        assert!(put(&cx).is_empty());
        reads(
            &cx,
            &[
                "Undoing",
                "Goes back to the version before around 3:42 PM",
                "Until then it runs as it does now.",
                "Take back",
            ],
        );
        assert!(cx.find("apps-undo").is_none(), "{:?}", cx.texts());

        lands(&mut cx, &chain, &height);
        reads(
            &cx,
            &[
                "The last update was undone here, so this runs the version from before it. That update is not offered again. A newer one is.",
            ],
        );
        for gone in ["apps-undo", "apps-update"] {
            assert!(cx.find(gone).is_none(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn an_undo_whose_press_was_spent_goes_by_the_next_without_reading_every_app_again() {
    let mut cx = network(accounts_ran(IDENTITY, LIVE));
    let read = |cx: &TestAppContext| {
        let asked = cx.host().requests::<BlobSection>().into_iter();
        asked.filter(|ask| ask.name == CALLS_SECTION).count()
    };
    let back = voted(&goes_back(IDENTITY, LIVE));
    press(&mut cx, "app-identity");
    cx.host().spends_the_press();
    press(&mut cx, "apps-undo");
    reads(&cx, &[PRESS_AGAIN, "Undo this update"]);
    let refused = std::slice::from_ref(&back);
    assert_eq!(votes(&cx), refused, "the one the host refused");

    let read_once = read(&cx);
    assert!(read_once > 0);
    press(&mut cx, "apps-undo");
    assert_eq!(votes(&cx), [back.clone(), back]);
    assert_eq!(read(&cx), read_once);
    reads(&cx, &["Undoing"]);
}

#[test]
fn an_undoing_is_taken_back_before_it_lands() {
    let mut cx = network(accounts_ran(IDENTITY, LIVE));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-undo");
    press(&mut cx, "apps-take-back");
    let cancel = Op::Cancel {
        height: AT,
        program: "identity".into(),
    };
    assert_eq!(votes(&cx).last(), Some(&voted(&cancel)));
    reads(&cx, &[MAY_COME_BACK]);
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
        assert!(votes(&cx).is_empty());
        reads(&cx, &[says]);
    }
}

fn brings_the_code_by_the_press(cx: &TestAppContext) {
    let is_here = Rc::new(Cell::new(false));
    let arrives = is_here.clone();
    cx.host().ends::<OpPut>(move |put| {
        arrives.set(true);
        holds(put)
    });
    cx.host().handle::<BlobSection>(move |ask| {
        let is_away = ask.id == code(MOVES_RECORDS) && !is_here.get();
        Ok((!is_away).then(|| Sectioned {
            section: section(&ask.id, &ask.name, &[], &[]),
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
        let sent = voted(&goes_back(runs, MOVES_RECORDS));

        let mut cx = network(offered());
        press(&mut cx, "app-identity");
        reads(&cx, &[&says]);
        press(&mut cx, "apps-update");
        let told = std::slice::from_ref(&sent);
        assert_eq!(votes(&cx), told, "told as the pane opened");

        let mut cx = network(Network {
            otherwise: brings_the_code_by_the_press,
            ..offered()
        });
        press(&mut cx, "app-identity");
        assert!(!cx.has_text(&says));
        press(&mut cx, "apps-update");
        assert!(votes(&cx).is_empty(), "the code came by this press");
        reads(&cx, &[&says]);
        press(&mut cx, "apps-update-checked");
        assert_eq!(votes(&cx), [sent]);

        let mut cx = network(accounts_ran(MOVES_RECORDS, runs));
        press(&mut cx, "app-identity");
        let says = format!("This update cannot be undone: {after}.");
        reads(&cx, &["Last update", &says]);
        assert!(cx.find("apps-undo").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn update_all_stops_once_and_names_every_update_that_cannot_be_undone() {
    let mut cx = network(Network {
        accounts_offered: MOVES_RECORDS,
        crosspond_offered: MOVES_RECORDS,
        runs: vec![("identity", 5), (CROSSPOND, 6), ("x/rooms", 7)],
        offers: vec![offered("x/rooms", "Rooms", MOVES_RECORDS)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    assert!(votes(&cx).is_empty());
    reads(
        &cx,
        &[
            "This update cannot be undone: it changes how Accounts keeps its records, and the version before it cannot read them.",
            "The updates of Crosspond and Rooms cannot be undone. Each app's own page says why.",
            "Update 3 apps",
        ],
    );
    press(&mut cx, "app-x/rooms");
    reads(
        &cx,
        &[
            "This update cannot be undone: it changes how Rooms keeps its records, and the version before it cannot read them.",
        ],
    );
    press(&mut cx, "apps-update-checked");
    let all = [("identity", 5), (CROSSPOND, 6), ("x/rooms", 7)];
    let all = all.map(|(app, params)| voted(&over(app, MOVES_RECORDS, params, AT)));
    assert_eq!(votes(&cx), all);
}

#[test]
fn a_version_before_that_no_longer_fits_an_app_it_calls_stays_away_and_names_it() {
    let mut cx = network(accounts_ran(IDENTITY, CALLS_ANOTHER_CROSSPOND));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-undo");
    assert!(votes(&cx).is_empty());
    let why = "The version before it does not fit the Crosspond that runs here now.";
    reads(&cx, &[why]);
}

#[test]
fn an_undoing_others_voted_for_takes_the_readers_vote_by_the_same_press() {
    let votes_back = goes_back(IDENTITY, LIVE);
    let mut cx = network(Network {
        needed: 2,
        motions: vec![pending(&votes_back, 2)],
        ..accounts_ran(IDENTITY, LIVE)
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Waiting for votes",
            "The votes are to go back to the version before.",
        ],
    );
    press(&mut cx, "apps-update");
    assert_eq!(votes(&cx), [joined(voted(&votes_back))]);
}

#[test]
fn a_reader_who_may_not_undo_is_told_who_does() {
    let mut cx = network(Network {
        voice: false,
        ..accounts_ran(IDENTITY, LIVE)
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "If this version does not work here, whoever holds its name or the validators' vote can bring the one before it back.",
        ],
    );
    assert!(cx.find("apps-undo").is_none(), "{:?}", cx.texts());
}

#[test]
fn where_updates_come_as_releases_the_undo_names_them() {
    let height = Rc::new(Cell::new(HEIGHT));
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
        height: height.clone(),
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
    reads(&cx, &["Goes back to release 41 around 3:42 PM"]);
    lands(&mut cx, &chain, &height);
    reads(
        &cx,
        &[
            "Runs sealpond · release 41 again. Release 42 was undone here, so it is not offered again. The next release is.",
        ],
    );
}
