use abi::session::{Declared, Failure, unled};
use sessions_trait::Status;
use town_contract::{Contract as Field, Op, ROOM, Room};
use view::testing::{FakeHost, TestAppContext, applied};

use super::*;
use crate::phaser::tests::joined;
use crate::tests::{player, prepare_host, reset, session};

type Sessions = sessions_trait::Asked;

const NODE: [u8; 2] = [7, 7];

fn status(is_led: bool, failure: Option<Failure>) -> Option<Status> {
    Some(Status {
        declared: Declared {
            tick_micros: 50_000,
            commit_every: 60,
        },
        is_led,
        is_recovering: false,
        failure,
    })
}

fn led() -> Option<Status> {
    status(true, None)
}

fn waits() -> Option<Status> {
    status(false, None)
}

fn failed(reason: &str) -> Failure {
    Failure {
        code: abi::BlobId::Sha256([9; 32]),
        by: NODE.to_vec(),
        height: 4,
        reason: reason.into(),
        detail: "the runner stopped".into(),
    }
}

fn runs_as(host: &FakeHost, program: &'static str) {
    host.handle::<Query<Field>>(move |asked| {
        assert_eq!(asked, town_contract::Query::Room);
        Ok(town_contract::Reply::Room(Room {
            program: program.into(),
            room: ROOM.into(),
            tick_micros: 50_000,
            commit_every: 60,
        }))
    });
}

fn stands(host: &FakeHost, program: &'static str, status: Option<Status>) {
    host.handle::<Query<Sessions>>(move |asked| {
        let sessions_trait::Query::Session { program: of, room } = asked;
        let is_field = (of.as_str(), room.as_str()) == (program, ROOM);
        let status = status.clone().filter(|_| is_field);
        Ok(sessions_trait::Reply::Session(status))
    });
}

pub(crate) fn open_and_run(host: &FakeHost) {
    runs_as(host, town_contract::PROGRAM);
    stands(host, town_contract::PROGRAM, led());
}

fn moves(cx: &mut TestAppContext, status: Option<Status>) {
    let host = cx.host();
    stands(&host, town_contract::PROGRAM, status);
    host.stand::<Sessions>().moved();
    cx.run_until_parked();
}

fn at_the_door(status: Option<Status>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    stands(&cx.host(), town_contract::PROGRAM, status);
    comes(&mut cx);
    cx
}

fn comes(cx: &mut TestAppContext) -> Entity<Town> {
    let town = cx.open::<Town>();
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<HostSession>().send(session(98));
    cx.run_until_parked();
    town
}

fn goes_on_air(cx: &mut TestAppContext) {
    let field = reset(vec![player(98)], 0, 0);
    cx.host().stream::<SessionWatch>().send(field);
    cx.run_until_parked();
}

fn walks(town: &Entity<Town>) -> bool {
    town.read(|town| {
        let stay = &town.runtime.stay;
        stay.controller.as_ref().is_some_and(|field| field.ready())
    })
}

fn is_in(cx: &TestAppContext) -> bool {
    let watches = cx.host().requests::<SessionWatch>();
    let watched = watches.last().is_some_and(|room| room == ROOM);
    watched & cx.find("town-phaser").is_some() & cx.find("town-door").is_none()
}

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|line| line.contains(words))
}

#[test]
fn a_town_nobody_opened_is_opened_with_one_press_and_walked_into_once_a_computer_runs_it() {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    stands(&cx.host(), town_contract::PROGRAM, None);
    let town = comes(&mut cx);
    assert!(cx.has_text("Town is not open yet"), "{:?}", cx.texts());
    assert!(cx.find("town-phaser").is_none());
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    cx.host()
        .handle::<Submit<Field>>(|_| Ok(applied(Vec::new())));
    cx.simulate_click("town-open");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Field>>(), [Op::Prepare]);
    moves(&mut cx, waits());
    assert!(cx.has_text("Waiting for a computer to run Town"));
    assert!(cx.find("town-open").is_none(), "nothing to press meanwhile");
    moves(&mut cx, led());
    assert!(is_in(&cx), "{:?}", cx.texts());
    town.read(|town| {
        assert_eq!(town.runtime.status, "Joining Town…");
        assert!(!town.runtime.stay.failed, "nothing to press meanwhile");
    });
    goes_on_air(&mut cx);
    assert!(walks(&town));
    assert_eq!(cx.host().requests::<Submit<Field>>().len(), 1);
}

#[test]
fn a_field_whose_computer_went_off_air_waits_at_the_door_and_goes_on_by_itself() {
    let (mut cx, town) = joined(26);
    cx.host()
        .stream::<SessionWatch>()
        .send(SessionItem::Reopening);
    moves(&mut cx, waits());
    assert!(cx.has_text("Waiting for a computer to run Town"));
    assert!(cx.find("town-phaser").is_none());
    moves(&mut cx, led());
    assert!(is_in(&cx), "{:?}", cx.texts());
    goes_on_air(&mut cx);
    assert!(walks(&town));
    assert_eq!(cx.host().requests::<SessionWatch>().len(), 1, "one watch");
}

#[test]
fn a_town_that_is_open_is_walked_into_without_a_press() {
    let cx = at_the_door(led());
    assert!(is_in(&cx), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<Field>>().is_empty());
}

#[test]
fn a_town_no_computer_could_run_says_why_and_is_tried_again_with_a_press() {
    for (reason, why) in [
        (unled::CODE_REFUSED, "Town's code cannot run"),
        (unled::NOT_STARTED, "the runner stopped"),
    ] {
        let mut cx = at_the_door(status(false, Some(failed(reason))));
        assert!(cx.has_text("Town could not open"), "{:?}", cx.texts());
        assert!(cx.has_text(why), "{:?}", cx.texts());
        cx.host()
            .handle::<Submit<Field>>(|_| Ok(applied(Vec::new())));
        cx.simulate_click("Try again");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<Submit<Field>>(), [Op::Prepare]);
        assert!(cx.has_text(why), "until a computer runs it, that is why");
        moves(&mut cx, led());
        assert!(is_in(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_press_that_did_not_go_through_is_told_and_never_to_the_next_person() {
    for is_next in [false, true] {
        let mut cx = at_the_door(None);
        cx.host().never::<Submit<Field>>();
        cx.simulate_click("town-open");
        cx.run_until_parked();
        assert!(cx.interactivity("town-open").aria.busy, "it is under way");
        if is_next {
            cx.host().stream::<HostSession>().send(session(99));
            cx.run_until_parked();
        }
        assert_eq!(cx.interactivity("town-open").aria.busy, !is_next);
        cx.host()
            .refuse::<Submit<Field>>("refused", "no room for another town");
        cx.host().answer_held::<Submit<Field>>();
        cx.run_until_parked();
        let is_told = says(&cx, "o room for another town");
        assert_eq!(is_told, !is_next, "{:?}", cx.texts());
        assert!(!cx.interactivity("town-open").aria.busy);
        moves(&mut cx, waits());
        assert!(!says(&cx, "o room for another town"), "{:?}", cx.texts());
    }
}

#[test]
fn a_field_whose_computer_left_is_walked_into_again_once_one_runs_it() {
    for is_told_first in [false, true] {
        let (mut cx, _town) = joined(26);
        let leaves = |cx: &mut TestAppContext| {
            moves(cx, status(false, Some(failed(unled::NOT_STARTED))));
        };
        if is_told_first {
            leaves(&mut cx);
            assert!(is_in(&cx), "the field on screen stays: {:?}", cx.texts());
        }
        cx.host()
            .stream::<SessionWatch>()
            .refuse("no_session", "the runner stopped");
        cx.run_until_parked();
        if !is_told_first {
            leaves(&mut cx);
        }
        assert!(cx.has_text("Town could not open"), "{:?}", cx.texts());
        assert!(cx.find("town-phaser").is_none());
        moves(&mut cx, led());
        assert!(is_in(&cx), "{:?}", cx.texts());
        assert_eq!(cx.host().requests::<SessionWatch>().len(), 2);
    }
}

#[test]
fn a_door_that_could_not_be_read_is_read_again_with_a_press() {
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    cx.host()
        .refuse::<Query<Sessions>>("unavailable", "the node is catching up");
    comes(&mut cx);
    assert!(says(&cx, "he node is catching up"), "{:?}", cx.texts());
    assert!(cx.host().requests::<SessionWatch>().is_empty());
    open_and_run(&cx.host());
    cx.simulate_click("town-door-retry");
    cx.run_until_parked();
    assert!(is_in(&cx), "{:?}", cx.texts());
}

#[test]
fn sessions_is_asked_of_the_name_town_runs_under_on_this_network() {
    const RENAMED: &str = "harbor/commons";
    let mut cx = TestAppContext::new();
    prepare_host(&cx.host());
    runs_as(&cx.host(), RENAMED);
    stands(&cx.host(), RENAMED, led());
    comes(&mut cx);
    assert!(is_in(&cx), "{:?}", cx.texts());
}
