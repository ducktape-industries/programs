use abi::Receipt;
use program::{Work, code};

use super::*;
use crate::Op;

fn by(program: &str) -> Origin {
    Origin::Program(program.into())
}

fn schedule(height: u64) -> Op {
    Op::Schedule {
        height,
        target: "mark".into(),
        payload: abi::encode(&Mark::Note("k".into())),
    }
}

fn receipt() -> Receipt {
    Receipt {
        program: "mark".into(),
        outcome: abi::Outcome::Applied { output: Vec::new() },
        events: Vec::new(),
        nested: Vec::new(),
    }
}

fn refusing() -> abi::Refusal {
    abi::Refusal::new(abi::reason::EXHAUSTED, "no fuel left")
}

fn refused() -> Receipt {
    Receipt {
        outcome: abi::Outcome::Rejected(refusing()),
        ..receipt()
    }
}

fn ran(chain: &MockChain, entry: EntryId, receipt: Receipt) {
    let ran = abi::kernel::scheduler::Ask::Ran { entry, receipt };
    chain
        .kernel(PROGRAM, abi::kernel::Ask::Scheduler(ran))
        .unwrap();
}

fn due(
    chain: &MockChain,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> (Vec<EntryId>, Option<EntryId>) {
    let asked = Query::Due {
        height,
        after,
        limit,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Due { entries, next } => (entries.iter().map(|entry| entry.id).collect(), next),
        other => panic!("{other:?}"),
    }
}

pub(super) fn waiting(
    chain: &MockChain,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> (Vec<EntryId>, Option<EntryId>) {
    match chain
        .query(PROGRAM, &Query::Waiting { after, limit })
        .unwrap()
    {
        Reply::Due { entries, next } => (entries.iter().map(|entry| entry.id).collect(), next),
        other => panic!("{other:?}"),
    }
}

pub(super) fn owed(
    chain: &MockChain,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> (Vec<EntryId>, Option<EntryId>) {
    use abi::kernel::scheduler::{Read, Reply};
    let asked = abi::kernel::Read::Scheduler(Read::Due {
        height,
        after,
        limit,
    });
    let host = chain.host(PROGRAM);
    let ctx = host.query(MockHost::env(PROGRAM));
    match abi::decode(&Scheduler::kernel_read(&ctx, asked).unwrap()).unwrap() {
        Reply::Due { entries, next } => (entries.iter().map(|entry| entry.id).collect(), next),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_program_schedules_as_itself_and_gets_the_entry_id() {
    let chain = chain(true);
    let first = chain.submit(by("planner"), PROGRAM, &schedule(3)).unwrap();
    let second = chain.submit(by("other"), PROGRAM, &schedule(3)).unwrap();
    assert_eq!(abi::decode::<EntryId>(&first).unwrap(), 0);
    assert_eq!(abi::decode::<EntryId>(&second).unwrap(), 1);
    let kept = entry(&chain, 1).expect("the entry is kept");
    assert_eq!(
        (
            kept.scheduler.as_str(),
            kept.height,
            kept.target.as_str(),
            kept.receipt
        ),
        ("other", 3, "mark", None)
    );
}

#[test]
fn only_a_program_schedules_and_only_for_a_later_height() {
    let chain = chain(true);
    let signed = chain.submit(Origin::Signed(KEY.to_vec()), PROGRAM, &schedule(3));
    assert_eq!(signed.unwrap_err().code, code::UNAUTHORIZED);
    let root = chain.submit(Origin::Root, PROGRAM, &schedule(3));
    assert_eq!(root.unwrap_err().code, code::UNAUTHORIZED);
    for height in [0, 1] {
        let refused = chain.submit(by("planner"), PROGRAM, &schedule(height));
        assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT, "{height}");
    }
    assert_eq!(entry(&chain, 0), None);
}

#[test]
fn only_the_scheduling_program_cancels_and_only_before_the_run() {
    let chain = chain(true);
    chain.submit(by("planner"), PROGRAM, &schedule(3)).unwrap();
    chain.submit(by("planner"), PROGRAM, &schedule(3)).unwrap();
    let cancel = |entry| Op::Cancel { entry };
    let theirs = chain.submit(by("other"), PROGRAM, &cancel(0));
    assert_eq!(theirs.unwrap_err().code, code::UNAUTHORIZED);
    let signed = chain.submit(Origin::Signed(KEY.to_vec()), PROGRAM, &cancel(0));
    assert_eq!(signed.unwrap_err().code, code::UNAUTHORIZED);
    chain.submit(by("planner"), PROGRAM, &cancel(0)).unwrap();
    assert_eq!(entry(&chain, 0), None);
    assert_eq!(due(&chain, 3, None, None).0, [1]);
    let gone = chain.submit(by("planner"), PROGRAM, &cancel(0));
    assert_eq!(gone.unwrap_err().code, code::NOT_FOUND);
    let ran = abi::kernel::scheduler::Ask::Ran {
        entry: 1,
        receipt: receipt(),
    };
    chain
        .kernel(PROGRAM, abi::kernel::Ask::Scheduler(ran.clone()))
        .unwrap();
    let late = chain.submit(by("planner"), PROGRAM, &cancel(1));
    assert_eq!(late.unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn only_the_kernel_says_an_entry_ran_and_the_entry_keeps_the_receipt_of_a_refused_run() {
    let chain = chain(true);
    chain.submit(by("planner"), PROGRAM, &schedule(3)).unwrap();
    let ran = abi::kernel::scheduler::Ask::Ran {
        entry: 0,
        receipt: refused(),
    };
    chain
        .kernel(PROGRAM, abi::kernel::Ask::Scheduler(ran.clone()))
        .unwrap();
    assert_eq!(entry(&chain, 0).unwrap().receipt, Some(refused()));
    assert_eq!(due(&chain, 3, None, None), (Vec::new(), None));
    let again = chain.kernel(PROGRAM, abi::kernel::Ask::Scheduler(ran.clone()));
    assert_eq!(again.unwrap_err().code, code::WRONG_STATE);
    let missing = abi::kernel::scheduler::Ask::Ran {
        entry: 9,
        receipt: receipt(),
    };
    let unknown = chain.kernel(PROGRAM, abi::kernel::Ask::Scheduler(missing.clone()));
    assert_eq!(unknown.unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn due_pages_the_entries_of_one_height_in_the_order_they_were_made() {
    let chain = chain(true);
    for height in [5, 4, 5, 5] {
        chain
            .submit(by("planner"), PROGRAM, &schedule(height))
            .unwrap();
    }
    assert_eq!(due(&chain, 5, None, None), (vec![0, 2, 3], None));
    assert_eq!(due(&chain, 4, None, None), (vec![1], None));
    assert_eq!(due(&chain, 5, None, Some(2)), (vec![0, 2], Some(2)));
    assert_eq!(due(&chain, 5, Some(2), Some(2)), (vec![3], None));
    assert_eq!(due(&chain, 6, None, None), (Vec::new(), None));
}

#[test]
fn the_kernel_is_owed_every_entry_due_by_the_height_oldest_first() {
    let chain = chain(true);
    for height in [5, 4, 5, 5] {
        chain
            .submit(by("planner"), PROGRAM, &schedule(height))
            .unwrap();
    }
    assert_eq!(owed(&chain, 5, None, None), (vec![1, 0, 2, 3], None));
    assert_eq!(owed(&chain, 4, None, None), (vec![1], None));
    assert_eq!(owed(&chain, 3, None, None), (Vec::new(), None));
    assert_eq!(owed(&chain, 5, None, Some(2)), (vec![1, 0], Some(0)));
    assert_eq!(owed(&chain, 5, Some(0), Some(2)), (vec![2, 3], Some(3)));
    assert_eq!(owed(&chain, 5, Some(3), Some(2)), (Vec::new(), None));
}

#[test]
fn a_page_goes_on_past_the_last_run_when_the_entry_it_ended_at_is_gone() {
    let chain = chain(true);
    for _ in 0..4 {
        chain.submit(by("planner"), PROGRAM, &schedule(5)).unwrap();
    }
    assert_eq!(owed(&chain, 5, None, Some(2)), (vec![0, 1], Some(1)));
    ran(&chain, 0, refused());
    ran(&chain, 1, receipt());
    assert_eq!(owed(&chain, 5, Some(1), Some(2)), (vec![2, 3], Some(3)));
    chain
        .submit(by("planner"), PROGRAM, &Op::Cancel { entry: 2 })
        .unwrap();
    assert_eq!(owed(&chain, 5, Some(2), Some(2)), (vec![3], None));
}

#[test]
fn a_program_hears_of_a_run_it_scheduled_that_was_refused_in_a_run_whose_end_moves_nothing() {
    let chain = chain(true);
    let told = |height| Op::ScheduleTold {
        when: crate::When::Height(height),
        target: "mark".into(),
        payload: abi::encode(&Mark::Note("k".into())),
        told: b"heard:".to_vec(),
    };
    for _ in 0..2 {
        chain.submit(by("planner"), PROGRAM, &told(3)).unwrap();
    }
    let now = chain.env(PROGRAM).height;
    ran(&chain, 0, receipt());
    let nothing = (Vec::new(), None);
    assert_eq!(owed(&chain, now, None, None), nothing, "it went through");
    ran(&chain, 1, refused());
    assert_eq!(owed(&chain, now, None, None).0, [2]);
    let heard = entry(&chain, 2).unwrap();
    assert_eq!(
        (heard.scheduler.as_str(), heard.target.as_str()),
        (PROGRAM, "planner")
    );
    let why = crate::RunRefused {
        entry: 1,
        refusal: refusing(),
    };
    assert_eq!(
        heard.payload,
        [b"heard:".to_vec(), abi::encode(&why)].concat()
    );
    ran(&chain, 2, refused());
    assert_eq!(
        owed(&chain, 5, None, None),
        nothing,
        "one that cannot take it in brings neither run back"
    );
}

#[test]
fn a_network_that_kept_every_run_lets_go_of_the_applied_ones_and_ends_the_missed_ones() {
    use crate::state::{DUE, ENTRIES, NEXT, NOTED, START, TIMED, TIMES};
    let chain = chain(true);
    let host = chain.host(PROGRAM);
    let kept_before = 9;
    let (timed, its_time) = (8, 9_000);
    chain.at(10, 0);
    {
        let ctx = host.exec(chain.env(PROGRAM));
        START.remove(&ctx);
        NOTED.remove(&ctx);
        NEXT.put(&ctx, &kept_before);
        for id in 0..kept_before {
            let receipt = match id % 3 {
                0 => Some(receipt()),
                1 => Some(refused()),
                _ => None,
            };
            let missed = receipt.is_none();
            let entry = crate::Entry {
                id,
                scheduler: "planner".into(),
                height: 3,
                target: "mark".into(),
                payload: Vec::new(),
                receipt,
            };
            ENTRIES.put(&ctx, &id, &entry);
            if id == timed {
                TIMES.put(&ctx, &id, &its_time);
                TIMED.insert(&ctx, &(its_time, id));
            } else if missed {
                DUE.insert(&ctx, &(3, id));
            }
        }
    }
    chain.at(100, 0);
    let late: Vec<_> = (0..kept_before)
        .map(|id| entry(&chain, id).map(|entry| entry.receipt.is_some()))
        .collect();
    let untouched = [Some(true), Some(true), Some(false)].repeat(3);
    assert_eq!(late, untouched, "what was missed before is not run now");
    for _ in 0..3 {
        chain
            .submit(by("planner"), PROGRAM, &schedule(200))
            .unwrap();
    }
    for id in 0..kept_before {
        let left = entry(&chain, id);
        match id % 3 {
            0 => assert_eq!(left, None, "{id} applied"),
            1 => assert_eq!(left.unwrap().receipt, Some(refused()), "{id}"),
            _ if id == timed => {
                assert_eq!(left.unwrap().receipt, None, "its time is still to come");
            }
            _ => {
                let ended = left.unwrap().receipt.expect("a missed entry ends");
                let abi::Outcome::Rejected(why) = ended.outcome else {
                    panic!("{id} ends as refused");
                };
                assert!(why.sentence.contains("missed"), "{why:?}");
            }
        }
    }
    assert_eq!(owed(&chain, 100, None, None), (Vec::new(), None));
    assert_eq!(owed(&chain, 200, None, None).0, [9, 10, 11]);
}

#[test]
fn a_run_missed_before_is_told_as_refused_to_the_program_that_asked_to_hear() {
    use crate::state::{START, Start};
    let chain = chain(true);
    let told = Op::ScheduleTold {
        when: crate::When::Height(3),
        target: "mark".into(),
        payload: Vec::new(),
        told: b"heard:".to_vec(),
    };
    chain.submit(by("planner"), PROGRAM, &told).unwrap();
    let host = chain.host(PROGRAM);
    let since = Start {
        height: 10,
        entry: 1,
        swept: 0,
    };
    START.put(&host.exec(chain.env(PROGRAM)), &since);
    let env = chain.env(PROGRAM).from_program("other", Some(OTHER));
    <crate::Scheduler as program::Program>::execute(&host.exec(env), schedule(200)).unwrap();
    let told = entry(&chain, 1).expect("the missed run is told in a run of its own");
    assert_eq!(
        (told.scheduler.as_str(), told.target.as_str()),
        (PROGRAM, "planner")
    );
    assert!(told.payload.starts_with(b"heard:"));
    assert!(entry(&chain, 0).unwrap().receipt.is_some());
}

#[test]
fn a_rename_moves_the_ids_of_entries_not_run_in_its_own_step() {
    let chain = chain(true);
    for height in [3, 4] {
        chain
            .submit(by("planner"), PROGRAM, &schedule(height))
            .unwrap();
    }
    let ran = abi::kernel::scheduler::Ask::Ran {
        entry: 0,
        receipt: refused(),
    };
    chain
        .kernel(PROGRAM, abi::kernel::Ask::Scheduler(ran.clone()))
        .unwrap();
    chain.rename("planner", "o/planner").unwrap();
    let ids = |id| {
        let kept = entry(&chain, id).unwrap();
        (kept.scheduler, kept.target)
    };
    assert_eq!(ids(1), ("o/planner".into(), "mark".into()));
    assert_eq!(
        ids(0),
        ("planner".into(), "mark".into()),
        "it ran as it was"
    );
    chain
        .submit(by("o/planner"), PROGRAM, &Op::Cancel { entry: 1 })
        .unwrap();
}

#[test]
fn a_rename_is_the_same_work_however_many_entries_name_the_program() {
    let rename_with = |entries| {
        let chain = chain(true);
        for _ in 0..entries {
            chain.submit(by("planner"), PROGRAM, &schedule(3)).unwrap();
        }
        chain.host(PROGRAM).borrow_mut().work = Work::default();
        chain.rename("planner", "o/planner").unwrap();
        chain.host(PROGRAM).borrow().work
    };
    assert_eq!(rename_with(1), rename_with(200));
}

#[test]
fn what_runs_apart_is_booked_for_the_next_block_and_no_refusal_or_empty_role_undoes_its_sender() {
    let host = MockHost::default();
    let tells = |env: Env| {
        scheduler_contract::run_apart(&host.exec(env), "mark".into(), b"op".to_vec());
        host.take_emissions()
    };
    let env = MockHost::env("teller");
    let [booked] = tells(env.clone()).try_into().unwrap();
    assert!(
        booked.reply,
        "the scheduler's refusal comes back and is taken"
    );
    let next_block = Op::Book {
        when: When::Height(env.height + 1),
        target: "mark".into(),
        payload: b"op".to_vec(),
        told: None,
    };
    assert_eq!(booked.payload, abi::encode(&next_block));
    let unfilled = Env {
        roles: Default::default(),
        ..env
    };
    assert!(tells(unfilled).is_empty());
}

#[test]
fn what_has_not_run_is_listed_whatever_its_height_the_soonest_first_and_then_by_time() {
    let chain = chain(true);
    let at = |time| Op::ScheduleAt {
        time,
        target: "mark".into(),
        payload: abi::encode(&Mark::Note("k".into())),
    };
    for op in [schedule(9), at(500), schedule(3), at(400), schedule(9)] {
        chain.submit(by("planner"), PROGRAM, &op).unwrap();
    }
    assert_eq!(waiting(&chain, None, None), (vec![2, 0, 4, 3, 1], None));
    assert_eq!(waiting(&chain, None, Some(2)), (vec![2, 0], Some(0)));
    assert_eq!(waiting(&chain, Some(0), Some(2)), (vec![4, 3], Some(3)));
    assert_eq!(waiting(&chain, Some(3), Some(2)), (vec![1], None));
    ran(&chain, 2, receipt());
    ran(&chain, 0, refused());
    assert_eq!(waiting(&chain, None, None).0, [4, 3, 1]);
    assert_eq!(waiting(&chain, Some(0), None).0, [4, 3, 1]);
    ran(&chain, 3, receipt());
    assert_eq!(
        waiting(&chain, Some(3), None).0,
        [4, 1],
        "it ran and left nothing"
    );
    chain.submit(by("planner"), PROGRAM, &schedule(12)).unwrap();
    chain
        .submit(by("planner"), PROGRAM, &Op::Cancel { entry: 4 })
        .unwrap();
    assert_eq!(waiting(&chain, Some(4), None).0, [5, 1], "it was cancelled");
}

#[test]
fn a_booking_in_turn_is_an_op_of_the_askers_own_and_tells_nobody() {
    let chain = chain(true);
    let in_turn = |target: &str, told| Op::Book {
        when: When::InTurn,
        target: target.into(),
        payload: abi::encode(&Mark::Note("k".into())),
        told,
    };
    for (target, told) in [("other", None), ("planner", Some(vec![4]))] {
        let refused = chain.submit(by("planner"), PROGRAM, &in_turn(target, told));
        assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT, "{target}");
    }
    let answer = chain
        .submit(by("planner"), PROGRAM, &in_turn("planner", None))
        .unwrap();
    assert_eq!(abi::decode::<Option<EntryId>>(&answer).unwrap(), None);
    let Reply::Line(line) = chain.query(PROGRAM, &Query::Line).unwrap() else {
        panic!("Line answers Line");
    };
    assert_eq!(line, ["planner"]);
}
