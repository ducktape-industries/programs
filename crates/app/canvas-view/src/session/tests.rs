//! The room session as Grida's sync client meets it: joining, pushing and catching up.
use ::canvas::Entry;

use super::*;
use crate::protocol::parse;

fn heard(session: &mut Session, text: &str) -> Vec<Command> {
    session.step(Input::Message(parse(text).unwrap()))
}

fn entry(clock: u64, diff: &str) -> Entry {
    Entry {
        clock,
        diff: diff.into(),
    }
}

fn patch(clock: u64, diff: &str) -> Command {
    Command::Send(Outbound::Patch {
        server_clock: clock,
        diff: Diff::parse(diff.into()).unwrap(),
    })
}

fn push_ok(server_clock: u64, client_clock: u64, result: Verdict) -> Command {
    Command::Send(Outbound::PushOk {
        server_clock,
        client_clock,
        result,
    })
}

fn joined(last: u64, clock: u64) -> (Session, Vec<Command>) {
    let mut session = Session::new("main".into());
    let text = format!(r#"{{"type":"connect","schema":"s","lastClock":{last}}}"#);
    assert_eq!(heard(&mut session, &text), [Command::AskClock]);
    let commands = session.step(Input::Clock(clock));
    (session, commands)
}

fn changed(height: u64) -> Input {
    Input::Changed { height }
}

const FRAME: [u8; 32] = [7; 32];

fn pushed(until: u64) -> Input {
    Input::Pushed {
        frame: FRAME,
        until,
    }
}

fn head(height: u64) -> Input {
    Input::Head { height }
}

fn landed(clock: u64) -> Input {
    Input::Located(Some(Landing::Applied { clock }))
}

#[test]
fn a_fresh_room_answers_clock_zero_with_no_state_so_the_client_seeds_it() {
    let (mut session, commands) = joined(0, 0);
    assert_eq!(commands, [Command::Send(Outbound::connected(0))]);
    let seed = r#"{"type":"push","clientClock":1,"diff":{"nodes":{"page":{}}}}"#;
    assert_eq!(
        heard(&mut session, seed),
        [Command::Submit(r#"{"nodes":{"page":{}}}"#.into())]
    );
    assert_eq!(session.step(pushed(9)), []);
    assert_eq!(session.step(head(1)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(1)), [Command::AskSince(0)]);
    let read = session.step(Input::Entries(vec![entry(1, r#"{"nodes":{"page":{}}}"#)]));
    assert_eq!(read, [push_ok(1, 1, Verdict::Commit)]);
}

#[test]
fn joining_a_room_with_diffs_keeps_the_client_then_patches_every_diff_in_order() {
    let (mut session, commands) = joined(0, 2);
    assert_eq!(
        commands,
        [Command::Send(Outbound::connected(2)), Command::AskSince(0)]
    );
    let read = session.step(Input::Entries(vec![
        entry(1, r#"{"a":1}"#),
        entry(2, r#"{"b":2}"#),
    ]));
    assert_eq!(read, [patch(1, r#"{"a":1}"#), patch(2, r#"{"b":2}"#)]);
    assert_eq!(session.step(changed(3)), [Command::AskSince(2)]);
}

#[test]
fn a_push_not_yet_in_a_block_is_held_not_discarded() {
    let (mut session, _) = joined(0, 0);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(9));
    assert_eq!(session.step(head(1)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(Input::Located(None)), []);
    assert_eq!(session.step(head(2)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(1)), [Command::AskSince(0)]);
    let read = session.step(Input::Entries(vec![entry(1, r#"{"a":1}"#)]));
    assert_eq!(read, [push_ok(1, 1, Verdict::Commit)]);
}

#[test]
fn a_push_still_in_no_block_past_its_last_height_is_discarded() {
    let (mut session, _) = joined(0, 0);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(4));
    session.step(head(4));
    assert_eq!(session.step(Input::Located(None)), []);
    assert_eq!(session.step(head(5)), [Command::Locate(FRAME)]);
    assert_eq!(
        session.step(Input::Located(None)),
        [push_ok(0, 1, Verdict::Discard), Command::AskSince(0)]
    );
    let read = session.step(Input::Entries(vec![entry(1, r#"{"b":2}"#)]));
    assert_eq!(read, [patch(1, r#"{"b":2}"#)]);
}

#[test]
fn a_push_its_block_refused_is_discarded() {
    let (mut session, _) = joined(0, 0);
    heard(&mut session, r#"{"type":"push","clientClock":1,"diff":{}}"#);
    session.step(pushed(9));
    session.step(head(1));
    assert_eq!(
        session.step(Input::Located(Some(Landing::Rejected))),
        [push_ok(0, 1, Verdict::Discard), Command::AskSince(0)]
    );
}

#[test]
fn an_own_push_is_acked_at_its_frames_clock_between_foreign_diffs() {
    let (mut session, _) = joined(0, 0);
    let push = r#"{"type":"push","clientClock":7,"diff":{"mine":true}}"#;
    assert_eq!(
        heard(&mut session, push),
        [Command::Submit(r#"{"mine":true}"#.into())]
    );
    assert_eq!(session.step(changed(1)), []);
    assert_eq!(session.step(pushed(9)), []);
    assert_eq!(session.step(changed(2)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(2)), [Command::AskSince(0)]);
    let read = session.step(Input::Entries(vec![
        entry(1, r#"{"theirs":1}"#),
        entry(2, r#"{"mine":true}"#),
        entry(3, r#"{"theirs":3}"#),
    ]));
    assert_eq!(
        read,
        [
            patch(1, r#"{"theirs":1}"#),
            push_ok(2, 7, Verdict::Commit),
            Command::AskSince(2),
        ]
    );
    let rest = session.step(Input::Entries(vec![entry(3, r#"{"theirs":3}"#)]));
    assert_eq!(rest, [patch(3, r#"{"theirs":3}"#)]);
}

#[test]
fn another_writers_equal_diff_is_a_patch_not_our_commit() {
    let (mut session, _) = joined(1, 1);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"b":2}}"#,
    );
    session.step(pushed(9));
    assert_eq!(session.step(changed(2)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(Input::Located(None)), []);
    assert_eq!(session.step(head(3)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(3)), [Command::AskSince(1)]);
    let read = session.step(Input::Entries(vec![
        entry(2, r#"{"b":2}"#),
        entry(3, r#"{"b":2}"#),
    ]));
    assert_eq!(
        read,
        [
            patch(2, r#"{"b":2}"#),
            push_ok(3, 1, Verdict::Commit),
            Command::AskSince(3)
        ]
    );
}

#[test]
fn a_lapsed_push_in_a_quiet_room_lets_the_next_edit_go() {
    let (mut session, _) = joined(1, 1);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(4));
    let second = r#"{"type":"push","clientClock":2,"diff":{"b":2}}"#;
    assert_eq!(heard(&mut session, second), []);
    assert_eq!(session.step(head(5)), [Command::Locate(FRAME)]);
    assert_eq!(
        session.step(Input::Located(None)),
        [
            push_ok(1, 1, Verdict::Discard),
            Command::Submit(r#"{"b":2}"#.into())
        ]
    );
}

#[test]
fn an_absence_read_before_a_newer_head_is_asked_again_not_taken_as_lapsed() {
    let (mut session, _) = joined(1, 1);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(4));
    assert_eq!(session.step(head(3)), [Command::Locate(FRAME)]);
    // The frame lands at 4, and head 5 arrives while the lookup asked at 3 is still out.
    assert_eq!(session.step(head(5)), []);
    assert_eq!(session.step(Input::Located(None)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(2)), [Command::AskSince(1)]);
    assert_eq!(
        session.step(Input::Entries(vec![entry(2, r#"{"a":1}"#)])),
        [push_ok(2, 1, Verdict::Commit)]
    );
}

#[test]
fn an_absence_asked_past_its_until_lapses_the_push() {
    let (mut session, _) = joined(1, 1);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(4));
    assert_eq!(session.step(head(4)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(Input::Located(None)), []);
    assert_eq!(session.step(head(5)), [Command::Locate(FRAME)]);
    assert_eq!(
        session.step(Input::Located(None)),
        [push_ok(1, 1, Verdict::Discard), Command::AskSince(1)]
    );
}

#[test]
fn a_second_push_is_submitted_only_after_the_first_lands() {
    let (mut session, _) = joined(0, 0);
    let first = r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#;
    assert_eq!(
        heard(&mut session, first),
        [Command::Submit(r#"{"a":1}"#.into())]
    );
    let second = r#"{"type":"push","clientClock":2,"diff":{"b":2}}"#;
    assert_eq!(heard(&mut session, second), []);
    assert_eq!(session.step(pushed(9)), []);
    assert_eq!(session.step(head(1)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(1)), [Command::AskSince(0)]);
    let acked = session.step(Input::Entries(vec![entry(1, r#"{"a":1}"#)]));
    assert_eq!(
        acked,
        [
            push_ok(1, 1, Verdict::Commit),
            Command::Submit(r#"{"b":2}"#.into())
        ]
    );
}

#[test]
fn a_landed_push_whose_clock_the_read_misses_is_read_again_next_block() {
    let (mut session, _) = joined(0, 0);
    heard(
        &mut session,
        r#"{"type":"push","clientClock":1,"diff":{"a":1}}"#,
    );
    session.step(pushed(9));
    session.step(head(1));
    session.step(landed(1));
    assert_eq!(session.step(Input::Entries(Vec::new())), []);
    assert_eq!(session.step(head(2)), [Command::AskSince(0)]);
    let read = session.step(Input::Entries(vec![entry(1, r#"{"a":1}"#)]));
    assert_eq!(read, [push_ok(1, 1, Verdict::Commit)]);
}

#[test]
fn a_push_waits_for_the_read_in_flight() {
    let (mut session, _) = joined(0, 1);
    let push = r#"{"type":"push","clientClock":1,"diff":{"x":1}}"#;
    assert_eq!(heard(&mut session, push), []);
    let read = session.step(Input::Entries(vec![entry(1, "{}")]));
    assert_eq!(read, [patch(1, "{}"), Command::Submit(r#"{"x":1}"#.into())]);
}

#[test]
fn a_failed_lookup_or_read_after_a_push_is_retried_on_the_next_block() {
    let (mut session, _) = joined(0, 0);
    heard(&mut session, r#"{"type":"push","clientClock":1,"diff":{}}"#);
    session.step(pushed(9));
    session.step(head(1));
    assert_eq!(session.step(Input::LocateFailed), []);
    assert_eq!(session.step(head(2)), [Command::Locate(FRAME)]);
    assert_eq!(session.step(landed(1)), [Command::AskSince(0)]);
    assert_eq!(session.step(Input::ReadFailed), []);
    assert_eq!(session.step(head(3)), [Command::AskSince(0)]);
    let read = session.step(Input::Entries(vec![entry(1, "{}")]));
    assert_eq!(read, [push_ok(1, 1, Verdict::Commit)]);
}

#[test]
fn a_reconnect_resumes_from_the_clients_clock() {
    let (mut session, commands) = joined(3, 5);
    assert_eq!(
        commands,
        [Command::Send(Outbound::connected(3)), Command::AskSince(3)]
    );
    let read = session.step(Input::Entries(vec![entry(4, "4"), entry(5, "5")]));
    assert_eq!(read, [patch(4, "4"), patch(5, "5")]);
}

#[test]
fn a_reconnect_already_current_reads_nothing() {
    let (_, commands) = joined(5, 5);
    assert_eq!(commands, [Command::Send(Outbound::connected(5))]);
}

#[test]
fn a_client_ahead_of_the_room_is_emptied_and_given_the_whole_log() {
    let (_, commands) = joined(9, 2);
    assert_eq!(
        commands,
        [Command::Send(Outbound::emptied(2)), Command::AskSince(0)]
    );
}

#[test]
fn a_refused_push_is_discarded_at_the_clock_the_client_holds() {
    let (mut session, _) = joined(4, 4);
    let push = r#"{"type":"push","clientClock":3,"diff":{}}"#;
    heard(&mut session, push);
    assert_eq!(
        session.step(Input::Refused),
        [push_ok(4, 3, Verdict::Discard)]
    );
}

#[test]
fn a_room_that_cannot_be_read_on_connect_closes_the_socket() {
    let mut session = Session::new("main".into());
    heard(&mut session, r#"{"type":"connect","lastClock":0}"#);
    let commands = session.step(Input::ReadFailed);
    assert_eq!(
        commands,
        [
            Command::Send(Outbound::error(
                "unavailable",
                "The room could not be read."
            )),
            Command::Close
        ]
    );
}

#[test]
fn a_ping_is_answered_and_presence_ignored() {
    let mut session = Session::new("main".into());
    assert_eq!(
        heard(&mut session, r#"{"type":"ping"}"#),
        [Command::Send(Outbound::Pong)]
    );
    let presence = r#"{"type":"presence_update","presence":{"cursor":[1,2]}}"#;
    assert_eq!(heard(&mut session, presence), []);
}

#[test]
fn a_stored_diff_that_is_no_json_is_dropped_not_sent() {
    let (mut session, _) = joined(0, 2);
    let read = session.step(Input::Entries(vec![entry(1, "{oops"), entry(2, "{}")]));
    assert_eq!(read, [Command::Dropped(1), patch(2, "{}")]);
}
