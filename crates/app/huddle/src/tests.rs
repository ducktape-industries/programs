//! The ops once as meant and once as an attack: each refusal leaves the
//! store exactly as it was. The harness is the [`Huddle`] program over a
//! [`MockHost`] with a clock the test moves; the accounts sign the env of
//! their own ops.
use ::program::live::Grant;
use ::program::{Cause, Env, Error, MockHost, Program, QueryCtx, Rows, code};
use identity_role::mock::{HostIdentity as _, Roster};
use std::cell::RefCell;

use crate::{
    Call, Door, Huddle, Knock, Knocker, Knocking, Listed, MAX_PEOPLE, Op, PROGRAM, Query, Reply,
    Standing, seat,
};

mod ends;
mod heard;
mod lists;
mod nobody;
mod places;
mod public;
mod things;
mod told;
mod two_writers;

const ADA: u64 = 1;
const BO: u64 = 2;
const CY: u64 = 3;
const DEE: u64 = 4;

const CALL: &str = "call-1";
const RING_SECS: u64 = crate::RING_MS / 1000;
const KNOCK_SECS: u64 = crate::KNOCK_MS / 1000;
const LET_IN_SECS: u64 = crate::LET_IN_MS / 1000;

struct Line {
    store: MockHost,
    /// Which program keeps the rooms, where one does.
    rooms: Option<&'static str>,
    /// The chain's time, in seconds.
    now: u64,
    /// Each booked run and the moment, in milliseconds, it is due.
    booked: RefCell<Vec<(u64, Vec<u8>)>>,
    /// What huddle told awaits of the calls it takes, in order.
    said: RefCell<Vec<awaits_role::Op>>,
}

fn everyone() -> Roster {
    Roster::users(1..=300)
}

impl Default for Line {
    fn default() -> Line {
        let store = MockHost::default();
        store.identity(everyone());
        Line {
            store,
            rooms: Some(places::KEEPER),
            now: 0,
            booked: RefCell::default(),
            said: RefCell::default(),
        }
    }
}

impl Line {
    /// The env at the chain's time: the kernel's is in milliseconds.
    fn env(&self) -> Env {
        let roles = match self.rooms {
            Some(keeper) => MockHost::roles_with(rooms_trait::NAME, keeper),
            None => MockHost::roles(),
        };
        Env {
            height: self.now + 1,
            time: self.now * 1000,
            roles,
            ..MockHost::env(PROGRAM)
        }
    }

    fn reads(&self) -> QueryCtx {
        self.run_due();
        self.store.query(self.env())
    }

    fn book(&self) {
        for message in self.store.take_emissions() {
            if message.target == MockHost::role(::program::abi::role::AWAITS) {
                let said = abi::decode(&message.payload).expect("an op of awaits");
                self.said.borrow_mut().push(said);
                continue;
            }
            let Ok(scheduler_role::Op::Book {
                when: scheduler_role::When::Time(time),
                payload,
                ..
            }) = abi::decode(&message.payload)
            else {
                panic!("huddle emits only the bookings of its run-outs and what it tells awaits");
            };
            self.booked.borrow_mut().push((time, payload));
        }
    }

    fn run_due(&self) {
        let now = self.env().time;
        loop {
            let due = {
                let mut booked = self.booked.borrow_mut();
                let next = (0..booked.len())
                    .filter(|at| booked[*at].0 <= now)
                    .min_by_key(|at| booked[*at].0);
                next.map(|at| booked.remove(at))
            };
            let Some((at, payload)) = due else {
                return;
            };
            let env = Env {
                height: at / 1000 + 1,
                time: at,
                cause: Cause::Scheduled { entry: 0 },
                ..self.env()
            }
            .from_program(PROGRAM, None);
            let ctx = self.store.exec(env);
            let op: Op = abi::decode(&payload).expect("a run-out");
            if let Err(refusal) = self.store.attempt(|| Huddle::execute(&ctx, op)) {
                panic!("a run-out refused: {refusal}");
            }
            self.book();
        }
    }

    /// Sends `op` as `who`. A refusal has left the store as it found it,
    /// or this panics.
    #[track_caller]
    fn send(&mut self, who: u64, op: Op) -> Result<(), Error> {
        self.send_from(0, who, op)
    }

    #[track_caller]
    fn send_from(&mut self, device: u64, who: u64, op: Op) -> Result<(), Error> {
        self.send_as(Cause::Direct, device, who, op)
    }

    #[track_caller]
    fn send_as(&mut self, cause: Cause, device: u64, who: u64, op: Op) -> Result<(), Error> {
        self.run_due();
        let key = [who.to_be_bytes(), device.to_be_bytes()].concat();
        let signed = Env {
            cause,
            ..self.env().signed(key, Some(who))
        };
        let ctx = self.store.exec(signed);
        let sent = self.store.attempt(|| Huddle::execute(&ctx, op));
        self.book();
        sent
    }

    #[track_caller]
    fn ok(&mut self, who: u64, op: Op) {
        if let Err(refusal) = self.send(who, op) {
            panic!("refused: {refusal}");
        }
    }

    #[track_caller]
    fn refused(&mut self, who: u64, op: Op) -> &'static str {
        let refusal = self.send(who, op).expect_err("refused");
        [
            code::UNAUTHORIZED,
            code::WRONG_STATE,
            code::NOT_FOUND,
            code::ALREADY_EXISTS,
            code::INVALID_INPUT,
            code::CAPACITY,
        ]
        .into_iter()
        .find(|known| refusal.code == *known)
        .unwrap_or_else(|| panic!("refused as {}", refusal.code))
    }

    fn start(&mut self, caller: u64, invited: &[u64]) {
        self.ok(
            caller,
            Op::Start {
                call: CALL.into(),
                invited: invited.to_vec(),
            },
        );
    }

    fn call(&self) -> Call {
        let Ok(Reply::Call(Some(call))) =
            Huddle::query(&self.reads(), Query::Call { id: CALL.into() })
        else {
            panic!("a call answers its call");
        };
        call
    }

    /// Whether the call is over at the chain's time, as the program reads
    /// it: among none of its people's calls.
    fn over(&self) -> bool {
        let call = self.call();
        !call
            .people()
            .any(|account| self.mine(account).contains(&CALL.to_owned()))
    }

    fn knocks(&self) -> Vec<Knocking> {
        let Ok(Reply::Knocks(Some(knocks))) =
            Huddle::query(&self.reads(), Query::Knocks { call: CALL.into() })
        else {
            panic!("a call answers its knocks");
        };
        knocks
    }

    fn doors(&self, account: u64) -> Vec<Door> {
        let Ok(Reply::Doors(doors)) = Huddle::query(&self.reads(), Query::Doors { account }) else {
            panic!("doors answer doors");
        };
        doors
    }

    fn knock(&mut self, who: u64) -> Result<(), Error> {
        self.send(who, Op::Knock { call: CALL.into() })
    }

    fn admit(&mut self, who: u64, account: u64) -> Result<(), Error> {
        self.send(
            who,
            Op::Admit {
                call: CALL.into(),
                account,
            },
        )
    }

    fn turn_away(&mut self, who: u64, account: u64) -> Result<(), Error> {
        self.send(
            who,
            Op::TurnAway {
                call: CALL.into(),
                account,
            },
        )
    }

    fn calls(&self, query: Query) -> Vec<String> {
        let Ok(Reply::Calls(calls)) = Huddle::query(&self.reads(), query) else {
            panic!("a list answers calls");
        };
        calls.into_iter().map(|Listed { id, .. }| id).collect()
    }

    fn ringing(&self, account: u64) -> Vec<String> {
        self.calls(Query::Ringing { account })
    }

    fn still_rung(&self) -> Vec<u64> {
        let asked = Query::StillRung { call: CALL.into() };
        match Huddle::query(&self.reads(), asked) {
            Ok(Reply::StillRung(rung)) => rung,
            other => panic!("not whom a call rings: {other:?}"),
        }
    }

    fn mine(&self, account: u64) -> Vec<String> {
        self.calls(Query::Mine { account })
    }

    fn let_in(&self, account: u64) -> Vec<String> {
        self.calls(Query::LetIn { account })
    }

    /// `who`'s row in the room of `call`; `None` for `*`.
    fn row(&self, call: &str, who: Option<u64>) -> Option<Grant> {
        let ctx = self.store.exec(self.env());
        ctx.record(::program::live::key(call, who))
            .expect("a row decodes")
    }

    /// The nodes `who` speaks and hears through in the call; `None` for any.
    fn through(&self, who: u64) -> Option<Vec<Vec<u8>>> {
        let ctx = self.store.exec(self.env());
        ::program::live::nodes(&ctx, CALL, who).expect("a row decodes")
    }

    fn state(&self) -> Rows {
        self.run_due();
        self.store.borrow().state.clone()
    }
}

#[test]
fn a_call_leaves_out_whoever_blocks_the_one_that_asks_them() {
    let mut line = Line::default();
    let blocks = [(BO, ADA)];
    line.store.moderated_identity(everyone(), &blocks);
    line.start(ADA, &[BO, CY]);
    let invite = |account| Op::Invite {
        call: CALL.into(),
        accounts: vec![account],
    };
    line.ok(ADA, invite(BO));
    assert_eq!(line.ringing(BO), Vec::<String>::new());
    assert_eq!(line.row(CALL, Some(BO)), None);
    assert_eq!(line.ringing(CY), [CALL]);
    line.ok(CY, Op::Join { call: CALL.into() });
    line.ok(CY, invite(BO));
    assert_eq!(line.ringing(BO), [CALL]);
}

#[test]
fn start_seats_the_caller_alone_and_rings_each_invitee() {
    let mut line = Line {
        now: 100,
        ..Line::default()
    };
    line.start(ADA, &[BO, CY, BO, ADA]);
    let call = line.call();
    assert_eq!((call.caller, call.started, call.ended), (ADA, 100, None));
    assert_eq!(call.joined, [ADA]);
    let invited: Vec<_> = call.invited.iter().map(|i| (i.account, i.at)).collect();
    assert_eq!(
        invited,
        [(BO, 100), (CY, 100)],
        "once each, the caller aside"
    );
    assert_eq!(line.row(CALL, Some(ADA)), Some(seat()));
    for rung in [BO, CY] {
        assert_eq!(
            line.row(CALL, Some(rung)),
            None,
            "rung: hears nothing before they join"
        );
    }
    assert_eq!(
        line.row(CALL, None),
        None,
        "no `*` row: no one else gets in"
    );
    assert_eq!(line.row(CALL, Some(DEE)), None);
    // each publishes their own camera and microphone, and hears everyone
    let row = seat();
    assert!(row.publishes("mic/2", BO) && row.publishes("cam/2", BO));
    assert!(row.publishes("screen/2", BO));
    assert!(row.publishes("voice/2", BO) && row.publishes("words/2", BO));
    assert!(!row.publishes("words/1", BO));
    assert!(row.publishes("point/2", BO) && !row.publishes("point/1", BO));
    assert!(!row.publishes("mic/1", BO));
    assert!(!row.publishes("screen/1", BO));
    assert!(row.subscribes("cam/1", BO));
    assert!(row.subscribes("screen/1", BO));
    assert_eq!(line.ringing(BO), [CALL]);
    assert_eq!(
        line.ringing(ADA),
        Vec::<String>::new(),
        "the caller is not rung"
    );
    assert_eq!(line.mine(ADA), [CALL]);
    assert_eq!(line.mine(DEE), Vec::<String>::new());
}

#[test]
fn a_start_that_cannot_be_a_call_is_refused() {
    let mut line = Line::default();
    let start = |call: &str, invited: Vec<u64>| Op::Start {
        call: call.into(),
        invited,
    };
    let empty = line.state();
    let long = "x".repeat(65);
    for id in ["", "a/b", "call 1", "*", long.as_str()] {
        assert_eq!(
            line.refused(ADA, start(id, vec![BO])),
            code::INVALID_INPUT,
            "{id:?}"
        );
    }
    let crowd: Vec<u64> = (10..10 + MAX_PEOPLE as u64).collect();
    assert_eq!(line.refused(ADA, start(CALL, crowd)), code::CAPACITY);
    assert_eq!(line.state(), empty);
    line.start(ADA, &[BO]);
    assert_eq!(
        line.refused(CY, start(CALL, vec![DEE])),
        code::ALREADY_EXISTS
    );
    assert_eq!(line.call().caller, ADA, "no one takes over a call");
}

#[test]
fn join_is_idempotent_and_only_for_one_asked_in() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    let join = || Op::Join { call: CALL.into() };
    line.now = 10;
    line.ok(BO, join());
    assert_eq!(line.call().joined, [ADA, BO]);
    let joined = line.state();
    // the view's re-ask on `Waiting`: the same row, nothing new
    line.ok(BO, join());
    assert_eq!(line.state(), joined);
    assert_eq!(line.refused(DEE, join()), code::UNAUTHORIZED);
    assert_eq!(line.row(CALL, Some(DEE)), None);
    assert_eq!(
        line.refused(
            BO,
            Op::Join {
                call: "nowhere".into()
            }
        ),
        code::NOT_FOUND
    );
    // the caller ends it: no one joins an ended call
    line.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(line.refused(BO, join()), code::WRONG_STATE);
    assert_eq!(line.refused(ADA, join()), code::WRONG_STATE);
}

#[test]
fn a_person_is_carried_in_a_call_by_the_nodes_they_named_since_they_entered_it() {
    let mut line = Line::default();
    let through = |node: u8| Op::JoinThrough {
        call: CALL.into(),
        node: [node; 32],
    };
    line.start(ADA, &[BO, CY]);
    assert_eq!(line.row(CALL, Some(BO)), None, "asked in, not in it yet");
    line.ok(ADA, through(1));
    assert_eq!(line.through(ADA), Some(vec![vec![1; 32]]));
    line.ok(BO, through(2));
    line.ok(BO, through(3));
    line.ok(BO, through(2));
    let both = vec![vec![2; 32], vec![3; 32]];
    assert_eq!(line.through(BO), Some(both.clone()), "one app on each");
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(line.through(BO), Some(both), "in it already: nothing new");
    assert_eq!(line.call().joined, [ADA, BO]);
    assert_eq!(line.refused(DEE, through(4)), code::UNAUTHORIZED);

    line.ok(BO, Op::Leave { call: CALL.into() });
    assert_eq!(line.through(BO), None, "the row goes with the seat");
    line.ok(BO, through(4));
    assert_eq!(line.through(BO), Some(vec![vec![4; 32]]));
    line.ok(CY, Op::Join { call: CALL.into() });
    assert_eq!(line.through(CY), None, "named no node: any carries them");
    line.ok(CY, through(5));
    assert_eq!(line.through(CY), Some(vec![vec![5; 32]]), "in it already");
    line.ok(ADA, Op::End { call: CALL.into() });
    for who in [ADA, BO, CY] {
        assert_eq!(line.through(who), None);
    }
}

#[test]
fn a_device_that_goes_takes_its_person_out_only_where_they_are_in_from_no_other() {
    let mut line = Line::default();
    let join = || Op::Join { call: CALL.into() };
    let here = || Op::LeaveHere { call: CALL.into() };
    line.start(ADA, &[BO]);
    line.ok(BO, join());
    line.send_from(1, BO, join()).unwrap();
    line.ok(BO, here());
    assert_eq!(line.call().joined, [ADA, BO], "on their other device still");
    assert_eq!(line.row(CALL, Some(BO)), Some(seat()));
    line.ok(BO, here());
    assert_eq!(
        line.call().joined,
        [ADA, BO],
        "said twice, it takes no more"
    );
    line.send_from(1, BO, here()).unwrap();
    assert_eq!(line.call().joined, [ADA], "the last device out");
    assert_eq!(line.row(CALL, Some(BO)), None);
    line.ok(BO, here());

    line.ok(BO, join());
    line.send_from(1, BO, join()).unwrap();
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert_eq!(line.call().joined, [ADA], "a person leaves on every device");
    line.send_from(1, BO, join()).unwrap();
    line.send_from(1, BO, here()).unwrap();
    assert_eq!(line.call().joined, [ADA], "and leaves none behind");
    line.ok(ADA, here());
    assert!(
        line.call().ended.is_some(),
        "the caller's Start was a device's"
    );
}

fn from(window: &str) -> Op {
    Op::JoinFrom {
        call: CALL.into(),
        node: [7; 32],
        window: window.into(),
    }
}

fn gone(window: &str) -> Op {
    Op::LeaveFrom {
        call: CALL.into(),
        window: window.into(),
    }
}

#[test]
fn a_window_that_goes_ends_no_call_its_device_joined_again_from_another_since() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.ok(ADA, from("first"));
    line.ok(ADA, from("second"));
    line.ok(ADA, gone("first"));
    line.ok(ADA, gone("first"));
    assert_eq!(line.call().joined, [ADA], "in it from the second");
    assert_eq!(line.call().ended, None);
    line.ok(ADA, gone("second"));
    assert!(line.call().ended.is_some(), "the window she was in it from");
}

#[test]
fn a_window_that_goes_takes_its_person_out_before_its_join_landed_too() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.ok(ADA, gone("first"));
    assert!(line.call().ended.is_some(), "her Start was that window's");
}

#[test]
fn a_window_that_goes_leaves_its_person_in_from_their_other_device() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.ok(BO, from("desk"));
    line.send_from(1, BO, from("phone")).unwrap();
    line.ok(BO, gone("desk"));
    assert_eq!(line.call().joined, [ADA, BO]);
    line.ok(BO, from("desk"));
    line.ok(BO, gone("desk"));
    assert_eq!(line.call().joined, [ADA, BO], "said of its second stay too");
    line.send_from(1, BO, gone("phone")).unwrap();
    assert_eq!(line.call().joined, [ADA]);
}

#[test]
fn a_window_said_to_be_gone_late_takes_no_knock_back() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.ok(BO, Op::Knock { call: CALL.into() });
    line.ok(BO, gone("first"));
    assert_eq!(line.knocks().len(), 1, "still at the door");
}

#[test]
fn a_windows_name_is_checked_before_anyone_is_in() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    for name in ["", "a window", &"w".repeat(crate::MAX_CALL_ID + 1)] {
        assert_eq!(line.refused(BO, from(name)), code::INVALID_INPUT);
    }
    assert_eq!(line.call().joined, [ADA]);
}

#[test]
fn the_last_one_out_ends_the_call_and_every_row_goes() {
    let mut line = Line::default();
    line.start(ADA, &[BO, CY]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.now = 60;
    line.ok(ADA, Op::Leave { call: CALL.into() });
    assert_eq!(line.call().ended, None, "Bo is still in it");
    assert_eq!(line.row(CALL, Some(ADA)), None, "the leaver's row went");
    assert_eq!(line.row(CALL, Some(BO)), Some(seat()));
    assert_eq!(line.mine(ADA), Vec::<String>::new());
    line.now = 75;
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert_eq!(line.call().ended, Some(75));
    for who in [ADA, BO, CY] {
        assert_eq!(line.row(CALL, Some(who)), None, "{who}'s row");
        assert_eq!(line.mine(who), Vec::<String>::new());
    }
}

#[test]
fn end_is_the_callers_and_takes_every_row() {
    let mut line = Line::default();
    line.start(ADA, &[BO, CY]);
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(
        line.refused(BO, Op::End { call: CALL.into() }),
        code::UNAUTHORIZED
    );
    line.now = 20;
    line.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(line.call().ended, Some(20));
    for who in [ADA, BO, CY] {
        assert_eq!(line.row(CALL, Some(who)), None, "{who}'s row");
    }
    assert_eq!(line.ringing(CY), Vec::<String>::new());
}

#[test]
fn decline_ends_the_decliners_ring_alone() {
    let mut line = Line::default();
    line.start(ADA, &[BO, CY]);
    line.ok(CY, Op::Decline { call: CALL.into() });
    assert_eq!(line.call().declined, [CY]);
    assert_eq!(line.row(CALL, Some(CY)), None);
    assert_eq!(line.ringing(CY), Vec::<String>::new());
    assert_eq!(line.mine(CY), Vec::<String>::new());
    assert_eq!(line.ringing(BO), [CALL]);
    // again: nothing new
    let declined = line.state();
    line.ok(CY, Op::Decline { call: CALL.into() });
    assert_eq!(line.state(), declined);
    // the caller and a stranger were not invited; one in the call leaves
    for who in [ADA, DEE] {
        assert_eq!(
            line.refused(who, Op::Decline { call: CALL.into() }),
            code::UNAUTHORIZED
        );
    }
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(
        line.refused(BO, Op::Decline { call: CALL.into() }),
        code::WRONG_STATE
    );
    // they change their mind while it goes on
    line.ok(CY, Op::Join { call: CALL.into() });
    assert_eq!(line.call().declined, Vec::<u64>::new());
    assert_eq!(line.row(CALL, Some(CY)), Some(seat()));
}

#[test]
fn ringing_is_the_invited_not_in_not_declined_inside_their_ring_by_the_chains_clock() {
    let mut line = Line {
        now: 1_000,
        ..Line::default()
    };
    line.start(ADA, &[BO, CY, DEE]);
    assert_eq!(line.still_rung(), [BO, CY, DEE]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.ok(CY, Op::Decline { call: CALL.into() });
    assert_eq!(line.ringing(BO), Vec::<String>::new(), "joined");
    assert_eq!(line.ringing(CY), Vec::<String>::new(), "declined");
    assert_eq!(line.ringing(DEE), [CALL]);
    assert_eq!(line.still_rung(), [DEE]);
    // the last second of the ring, then past it: the env's time is
    // milliseconds, the ring's seconds
    line.now = 1_000 + RING_SECS - 1;
    assert_eq!(line.ringing(DEE), [CALL]);
    line.now = 1_000 + RING_SECS;
    assert_eq!(line.ringing(DEE), Vec::<String>::new(), "rung out");
    assert_eq!(line.still_rung(), Vec::<u64>::new(), "rung out");
    // the call goes on: Ada and Bo are in it, so it is no one's to ring
    // but still Dee's to join
    assert_eq!(line.mine(DEE), [CALL]);
    line.ok(DEE, Op::Join { call: CALL.into() });
    // ended: no one rings
    let mut ended = Line {
        now: 1_000,
        ..Line::default()
    };
    ended.start(ADA, &[BO]);
    ended.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(ended.ringing(BO), Vec::<String>::new());
}

#[test]
fn a_later_invitee_rings_on_their_own_clock() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.now = 30;
    line.ok(
        ADA,
        Op::Invite {
            call: CALL.into(),
            accounts: vec![CY, ADA],
        },
    );
    assert_eq!(line.row(CALL, Some(CY)), None);
    line.now = RING_SECS;
    assert_eq!(line.ringing(BO), Vec::<String>::new(), "Bo's ring ran out");
    assert_eq!(line.ringing(CY), [CALL], "Cy's runs on");
    // no one answered Bo, and Cy still rings: the call is not over
    line.ok(
        ADA,
        Op::Invite {
            call: CALL.into(),
            accounts: vec![BO],
        },
    );
    assert_eq!(line.ringing(BO), [CALL], "asked again, rung again");
    // a stranger and one rung but not in the call ask no one in
    for who in [DEE, CY] {
        assert_eq!(
            line.refused(
                who,
                Op::Invite {
                    call: CALL.into(),
                    accounts: vec![DEE],
                }
            ),
            code::UNAUTHORIZED
        );
    }
    // one who declined is asked again
    line.ok(CY, Op::Decline { call: CALL.into() });
    line.ok(
        ADA,
        Op::Invite {
            call: CALL.into(),
            accounts: vec![CY],
        },
    );
    assert_eq!(line.ringing(CY), [CALL]);
    // past the most a call holds
    let crowd: Vec<u64> = (10..10 + MAX_PEOPLE as u64).collect();
    assert_eq!(
        line.refused(
            ADA,
            Op::Invite {
                call: CALL.into(),
                accounts: crowd,
            }
        ),
        code::CAPACITY
    );
}

#[test]
fn a_call_no_one_answered_stays_open_while_its_caller_is_in_it() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.now = RING_SECS * 100;
    assert!(!line.over());
    assert_eq!(line.ringing(BO), Vec::<String>::new(), "rung out");
    assert_eq!(line.mine(ADA), [CALL]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.ok(ADA, Op::Leave { call: CALL.into() });
    assert!(!line.over(), "Bo is in it");
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert_eq!(line.call().ended, Some(RING_SECS * 100));
    assert_eq!(line.row(CALL, Some(BO)), None);
}

/// The caller left alone in the room by a decline asks someone in again,
/// and it rings; once the call has ended, it does not.
#[test]
fn the_caller_alone_after_a_decline_can_invite() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.ok(BO, Op::Decline { call: CALL.into() });
    assert!(!line.over());
    let invite = |accounts: Vec<u64>| Op::Invite {
        call: CALL.into(),
        accounts,
    };
    line.ok(ADA, invite(vec![CY]));
    assert!(!line.over());
    assert_eq!(line.ringing(CY), [CALL]);
    line.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(line.refused(ADA, invite(vec![DEE])), code::WRONG_STATE);
}

// ---------- the door ----------

#[test]
fn a_call_started_alone_stays_open_for_knocks_while_its_caller_is_in_it() {
    let mut line = Line {
        now: 100,
        ..Line::default()
    };
    line.start(ADA, &[]);
    let call = line.call();
    assert_eq!(
        (call.joined.as_slice(), call.invited.len()),
        (&[ADA][..], 0)
    );
    assert_eq!(line.row(CALL, Some(ADA)), Some(seat()));
    assert_eq!(line.row(CALL, None), None, "no `*` row");
    assert_eq!(line.mine(ADA), [CALL]);
    line.now = 100_000;
    assert!(!line.over());
    line.knock(BO).expect("a knock");
    line.now = 100_000 + KNOCK_SECS;
    assert!(!line.over(), "the knock ran out; its caller is in it");
    line.ok(ADA, Op::Leave { call: CALL.into() });
    assert!(line.call().ended.is_some());
    assert_eq!(
        line.knocks(),
        Vec::<Knocking>::new(),
        "the door's rows went"
    );
    assert_eq!(
        line.refused(CY, Op::Knock { call: CALL.into() }),
        code::WRONG_STATE,
        "ended: no more knocks"
    );
}

#[test]
fn the_one_a_leave_leaves_keeps_the_call() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.now = 100_000;
    line.ok(BO, Op::Leave { call: CALL.into() });
    assert!(!line.over());
    line.knock(CY).expect("the door is open");
}

#[test]
fn let_in_lists_a_call_that_let_its_knocker_in() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    assert_eq!(line.let_in(CY), Vec::<String>::new(), "not let in yet");
    line.admit(ADA, CY).expect("admitted");
    assert_eq!(line.let_in(CY), [CALL]);
    assert_eq!(line.let_in(ADA), Vec::<String>::new());
    line.ok(CY, Op::Join { call: CALL.into() });
    assert_eq!(line.let_in(CY), Vec::<String>::new(), "in");
    line.knock(DEE).expect("a knock");
    line.admit(ADA, DEE).expect("admitted");
    line.ok(DEE, Op::Decline { call: CALL.into() });
    assert_eq!(line.let_in(DEE), Vec::<String>::new(), "declined");
    line.now = 10;
    line.knock(BO).expect("a knock");
    line.admit(CY, BO).expect("admitted");
    line.now = 10 + LET_IN_SECS - 1;
    assert_eq!(line.let_in(BO), [CALL]);
    line.now = 10 + LET_IN_SECS;
    assert_eq!(line.let_in(BO), Vec::<String>::new(), "the let in ran out");
}

#[test]
fn let_in_lists_a_call_only_while_it_stands() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.now = 500;
    line.knock(BO).expect("a knock");
    line.now = 510;
    line.admit(ADA, BO).expect("admitted");
    line.now = 510 + LET_IN_SECS - 1;
    assert!(!line.over());
    assert_eq!(line.let_in(BO), [CALL]);
    line.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(line.let_in(BO), Vec::<String>::new(), "ended");
}

/// A knock waits a minute for an answer, then runs out; knocked again, it
/// waits anew. One who was asked in does not knock, nor does anyone at a
/// call that has ended or never was.
#[test]
fn a_knock_waits_a_minute_and_can_be_knocked_again() {
    let mut line = Line {
        now: 1_000,
        ..Line::default()
    };
    line.start(ADA, &[BO]);
    let empty = line.state();
    assert_eq!(
        line.refused(BO, Op::Knock { call: CALL.into() }),
        code::WRONG_STATE
    );
    assert_eq!(
        line.refused(ADA, Op::Knock { call: CALL.into() }),
        code::WRONG_STATE
    );
    assert_eq!(
        line.refused(
            CY,
            Op::Knock {
                call: "nowhere".into()
            }
        ),
        code::NOT_FOUND
    );
    assert_eq!(line.state(), empty);
    line.knock(CY).expect("a knock");
    let waiting = |account| Knocking {
        account,
        standing: Standing::Waiting,
    };
    assert_eq!(line.knocks(), [waiting(CY)]);
    assert_eq!(
        line.doors(ADA),
        [Door {
            call: CALL.into(),
            waiting: vec![Knocker {
                account: CY,
                knock: Knock {
                    at: 1_000,
                    answer: None,
                },
            }],
        }]
    );
    assert_eq!(line.doors(BO), Vec::<Door>::new(), "rung, not in it");
    assert_eq!(line.row(CALL, Some(CY)), None, "no row for knocking");
    assert_eq!(line.mine(CY), Vec::<String>::new());
    line.now = 1_000 + KNOCK_SECS - 1;
    assert_eq!(line.knocks(), [waiting(CY)]);
    line.now = 1_000 + KNOCK_SECS;
    assert_eq!(
        line.knocks(),
        [Knocking {
            account: CY,
            standing: Standing::RanOut,
        }]
    );
    assert_eq!(line.doors(ADA), Vec::<Door>::new());
    // again, at once: no cooldown
    line.knock(CY).expect("knocked again");
    assert_eq!(line.knocks(), [waiting(CY)]);
    line.knock(CY).expect("and again");
    assert_eq!(line.knocks().len(), 1, "one knock per knocker");
    line.ok(ADA, Op::End { call: CALL.into() });
    assert_eq!(
        line.refused(CY, Op::Knock { call: CALL.into() }),
        code::WRONG_STATE
    );
    assert_eq!(
        line.knocks(),
        Vec::<Knocking>::new(),
        "the end took the door's rows"
    );
}

/// A knocker withdraws by Leave: their knock goes and nothing else moves.
#[test]
fn a_knocker_withdraws_by_leave() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    let knocked = line.state();
    line.ok(CY, Op::Leave { call: CALL.into() });
    assert_eq!(line.knocks(), Vec::<Knocking>::new());
    assert_eq!(line.call().ended, None, "the caller is still in it");
    assert_ne!(line.state(), knocked);
    assert_eq!(line.row(CALL, Some(ADA)), Some(seat()));
}

#[test]
fn admit_lets_the_knocker_join_without_a_ring() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.knock(CY).expect("a knock");
    line.knock(DEE).expect("another");
    for who in [BO, DEE] {
        assert_eq!(
            line.admit(who, CY).expect_err("refused").code,
            code::UNAUTHORIZED,
            "{who} is not in the call"
        );
    }
    assert_eq!(
        line.admit(ADA, 99).expect_err("refused").code,
        code::NOT_FOUND
    );
    line.admit(ADA, CY).expect("admitted");
    assert_eq!(
        line.knocks(),
        [
            Knocking {
                account: CY,
                standing: Standing::Admitted,
            },
            Knocking {
                account: DEE,
                standing: Standing::Waiting,
            },
        ]
    );
    assert_eq!(line.row(CALL, Some(CY)), None);
    assert_eq!(line.mine(CY), [CALL]);
    assert!(line.call().asked(CY));
    assert_eq!(
        line.ringing(CY),
        Vec::<String>::new(),
        "they asked: no ring"
    );
    assert_eq!(line.ringing(BO), [CALL], "Bo's ring goes on");
    line.ok(CY, Op::Join { call: CALL.into() });
    assert_eq!(line.call().joined, [ADA, CY]);
    assert_eq!(line.knocks().len(), 1, "in: the knock has done its work");
    // once in, Cy admits too
    line.admit(CY, DEE).expect("admitted by one let in");
    line.ok(DEE, Op::Join { call: CALL.into() });
    assert_eq!(line.row(CALL, Some(DEE)), Some(seat()));
}

fn take_out(account: u64) -> Op {
    Op::TakeOut {
        call: CALL.into(),
        account,
    }
}

#[test]
fn the_caller_alone_takes_a_person_out_and_they_stay_out_until_asked_in_again() {
    let mut line = Line::default();
    line.start(ADA, &[BO, CY]);
    let join = || Op::Join { call: CALL.into() };
    line.ok(BO, join());
    line.ok(CY, join());
    assert_eq!(line.refused(BO, take_out(CY)), code::UNAUTHORIZED);
    assert_eq!(line.refused(ADA, take_out(ADA)), code::WRONG_STATE);
    line.ok(ADA, take_out(BO));
    assert_eq!(line.call().joined, [ADA, CY]);
    assert_eq!(line.row(CALL, Some(BO)), None);
    assert_eq!(line.mine(BO), Vec::<String>::new());
    assert_eq!(line.refused(BO, join()), code::UNAUTHORIZED);
    line.knock(BO).expect("they may still ask");
    line.admit(CY, BO).expect("and be let in");
    line.ok(BO, join());
    assert_eq!(line.row(CALL, Some(BO)), Some(seat()));
}

#[test]
fn one_taken_out_of_a_public_room_does_not_walk_back_in() {
    let mut line = Line::default();
    let open = Op::StartPublic {
        call: CALL.into(),
        title: None,
    };
    line.ok(ADA, open);
    let join = || Op::Join { call: CALL.into() };
    line.ok(BO, join());
    line.ok(ADA, take_out(BO));
    assert_eq!(line.refused(BO, join()), code::UNAUTHORIZED);
    line.ok(CY, join());
    let invite = Op::Invite {
        call: CALL.into(),
        accounts: vec![BO],
    };
    line.ok(CY, invite);
    line.ok(BO, join());
    line.ok(ADA, take_out(CY));
    line.ok(ADA, Op::End { call: CALL.into() });
    let out = crate::state::OUT.all(&line.reads()).unwrap();
    assert!(out.is_empty(), "its end takes who was put out of it");
}

/// A knock that ran out asks no more: no one lets its knocker in until they
/// knock again.
#[test]
fn a_knock_that_ran_out_is_not_answered() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    line.now = KNOCK_SECS;
    let ran_out = line.state();
    assert_eq!(
        line.admit(ADA, CY).expect_err("ran out").code,
        code::WRONG_STATE
    );
    line.turn_away(ADA, CY).expect("nobody waits any more");
    assert_eq!(line.state(), ran_out);
    line.knock(CY).expect("knocked again");
    line.admit(ADA, CY).expect("admitted");
}

#[test]
fn a_refusal_names_the_op_that_gets_there() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    let join = || Op::Join { call: CALL.into() };
    let invite = || Op::Invite {
        call: CALL.into(),
        accounts: vec![DEE],
    };
    let mut told = |who, op, way: &str| {
        let refused = line.send(who, op).expect_err("refused").message;
        assert!(refused.contains(way), "{refused}");
    };
    told(CY, join(), "knock, and someone in it lets you in");
    told(CY, invite(), "join it first");
    let public = || Op::StartPublic {
        call: CALL.into(),
        title: None,
    };
    told(ADA, public(), "End it and send that one op alone");
    told(CY, public(), "with an id never used");
    told(CY, Op::End { call: CALL.into() }, "account 1");
    let admit = || Op::Admit {
        call: CALL.into(),
        account: CY,
    };
    told(ADA, admit(), "invite them instead");
    line.knock(CY).expect("a knock");
    line.now = KNOCK_SECS;
    let ran_out = line.admit(ADA, CY).expect_err("ran out").message;
    assert!(ran_out.contains("invite them instead"), "{ran_out}");
}

/// One let in who withdraws before they join says no, as a Decline does:
/// their row goes, and nothing rings them.
#[test]
fn a_knocker_let_in_who_withdraws_declines() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    line.admit(ADA, CY).expect("admitted");
    line.ok(CY, Op::Leave { call: CALL.into() });
    assert_eq!(line.ringing(CY), Vec::<String>::new(), "no ring");
    assert_eq!(line.row(CALL, Some(CY)), None);
    assert_eq!(line.mine(CY), Vec::<String>::new());
    assert_eq!(line.call().declined, [CY]);
    assert_eq!(line.knocks(), Vec::<Knocking>::new());
    // asked in still: their link joins
    line.ok(CY, Op::Join { call: CALL.into() });
    assert_eq!(line.call().joined, [ADA, CY]);
}

/// Turned away, the knock stays answered until the knocker knocks again
/// or withdraws; the call is unmoved.
#[test]
fn turn_away_answers_the_knock_and_nothing_else() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    assert_eq!(
        line.turn_away(BO, CY).expect_err("refused").code,
        code::UNAUTHORIZED
    );
    let call = line.call();
    let nobody = line.turn_away(ADA, DEE).expect_err("Dee never knocked");
    assert_eq!(nobody.code, code::NOT_FOUND);
    assert_eq!(
        nobody.message,
        "account 4 is not at the door. Waiting there now: account 3"
    );
    assert_eq!(line.call(), call);
    assert_eq!(line.knocks()[0].standing, Standing::Waiting);
    line.turn_away(ADA, CY).expect("turned away");
    assert_eq!(
        line.knocks(),
        [Knocking {
            account: CY,
            standing: Standing::TurnedAway,
        }]
    );
    assert_eq!(line.doors(ADA), Vec::<Door>::new());
    assert_eq!(line.call(), call);
    assert_eq!(line.row(CALL, Some(CY)), None);
    line.turn_away(ADA, CY).expect("turned away already");
    assert_eq!(
        line.admit(ADA, CY).expect_err("answered already").code,
        code::WRONG_STATE
    );
    // they knock again, as often as they like
    line.knock(CY).expect("knocked again");
    assert_eq!(line.knocks()[0].standing, Standing::Waiting);
    line.ok(CY, Op::Leave { call: CALL.into() });
    assert_eq!(line.knocks(), Vec::<Knocking>::new());
}

/// The door holds as many as the call has room for: past MAX_PEOPLE, the
/// people in or asked in with those waiting at the door, a knock is
/// refused; one that ran out holds no place.
#[test]
fn the_door_holds_as_many_as_the_call_has_room_for() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    for who in 10..10 + (MAX_PEOPLE as u64 - 2) {
        line.knock(who).expect("a knock");
    }
    assert_eq!(line.knock(99).expect_err("full").code, code::CAPACITY);
    line.knock(10).expect("one knocking already knocks again");
    line.now = KNOCK_SECS;
    line.knock(99).expect("the others ran out");
}

#[test]
fn a_key_that_holds_no_account_calls_no_one() {
    let line = Line::default();
    let unheld = line.env().signed([9u8; 32], None);
    let ctx = line.store.exec(unheld);
    let refusal = line.store.refused(|| {
        Huddle::execute(
            &ctx,
            Op::Start {
                call: CALL.into(),
                invited: vec![BO],
            },
        )
    });
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}

#[test]
fn an_op_reads_as_a_person_would_say_it() {
    use ::describe::{Value, field};
    let said = crate::describe(&Op::Start {
        call: CALL.into(),
        invited: vec![BO, CY],
    });
    assert_eq!(said.title, "Call people");
    assert_eq!(
        said.fields,
        [
            field("call", Value::text(CALL)),
            field(
                "calling",
                Value::List(vec![Value::Account(BO), Value::Account(CY)])
            ),
        ]
    );
    let titles = [
        Op::Invite {
            call: CALL.into(),
            accounts: vec![DEE],
        },
        Op::Join { call: CALL.into() },
        Op::Leave { call: CALL.into() },
        Op::Decline { call: CALL.into() },
        Op::End { call: CALL.into() },
        Op::Knock { call: CALL.into() },
        Op::Admit {
            call: CALL.into(),
            account: DEE,
        },
        Op::TurnAway {
            call: CALL.into(),
            account: DEE,
        },
    ]
    .map(|op| crate::describe(&op).title);
    assert_eq!(
        titles,
        [
            "Ask people into a call",
            "Join a call",
            "Leave a call",
            "Decline a call",
            "End a call for everyone",
            "Ask to join a call",
            "Let someone into a call",
            "Turn someone away from a call",
        ]
    );
    let admit = crate::describe(&Op::Admit {
        call: CALL.into(),
        account: DEE,
    });
    assert_eq!(
        admit.fields,
        [
            field("call", Value::text(CALL)),
            field("letting in", Value::Account(DEE)),
        ]
    );
}

#[test]
fn a_run_out_is_the_programs_own_scheduled_run_alone() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    let run_out = Op::RunOut {
        call: CALL.into(),
        account: BO,
        asking: crate::Asking::Ring,
        height: 1,
    };
    assert_eq!(line.refused(ADA, run_out), code::UNAUTHORIZED);
    assert_eq!(line.ringing(BO), [CALL]);
}

#[test]
fn a_ring_asked_again_runs_out_from_its_own_ask() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.now = RING_SECS - 1;
    line.ok(
        ADA,
        Op::Invite {
            call: CALL.into(),
            accounts: vec![BO],
        },
    );
    line.now = RING_SECS;
    assert_eq!(
        line.ringing(BO),
        [CALL],
        "the first ask's run-out ends nothing"
    );
    line.now = 2 * RING_SECS - 2;
    assert_eq!(line.ringing(BO), [CALL]);
    line.now = 2 * RING_SECS - 1;
    assert_eq!(line.ringing(BO), Vec::<String>::new(), "rung out");
}

#[test]
fn a_let_in_runs_out_and_the_knocker_is_still_asked_in() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.knock(CY).expect("a knock");
    line.admit(ADA, CY).expect("let in");
    assert_eq!(line.let_in(CY), [CALL]);
    assert_eq!(line.ringing(CY), Vec::<String>::new(), "they asked");
    line.now = LET_IN_SECS;
    assert_eq!(line.let_in(CY), Vec::<String>::new(), "run out");
    assert_eq!(
        line.knocks(),
        [Knocking {
            account: CY,
            standing: Standing::Admitted
        }]
    );
}

#[test]
fn a_place_is_held_by_who_is_in_the_call_or_may_still_come_never_by_who_was_once_asked() {
    let mut line = Line::default();
    let crowd: Vec<u64> = (10..9 + MAX_PEOPLE as u64).collect();
    line.start(ADA, &crowd);
    let invite = |account| Op::Invite {
        call: CALL.into(),
        accounts: vec![account],
    };
    assert_eq!(line.refused(ADA, invite(BO)), code::CAPACITY);
    line.ok(crowd[0], Op::Decline { call: CALL.into() });
    line.ok(ADA, invite(BO));
    assert_eq!(line.refused(ADA, invite(CY)), code::CAPACITY);
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(line.refused(ADA, invite(CY)), code::CAPACITY);
    line.ok(BO, Op::Leave { call: CALL.into() });
    line.ok(ADA, invite(CY));
    line.now += RING_SECS;
    let again: Vec<u64> = (30..29 + MAX_PEOPLE as u64).collect();
    let everyone = Op::Invite {
        call: CALL.into(),
        accounts: again,
    };
    line.ok(ADA, everyone);
    let late = Op::Join { call: CALL.into() };
    assert_eq!(line.refused(crowd[1], late), code::CAPACITY);
}
