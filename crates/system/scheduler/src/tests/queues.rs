//! A network whose blocks have room for a few runs, most often for one: the accounts take turns at it.
use std::cell::Cell;

use abi::kernel::{Ask, Read, scheduler as kernel};
use abi::{Outcome, Receipt, Refusal, reason};
use program::Principal;

use super::*;
use crate::Op;
use crate::queues;
use crate::state::{AHEAD, HEADS, NOTED, QUEUED, QUEUES, TURNS};

/// It asks as the kernel does there: past the run it left off at, then at each height since.
struct SmallBlocks {
    host: MockHost,
    block: Cell<u64>,
    left_at: Cell<Option<(u64, Option<EntryId>)>>,
}

const A_BLOCK: u64 = 1_000;

impl SmallBlocks {
    fn founded() -> Self {
        let network = SmallBlocks {
            host: MockHost::default(),
            block: Cell::new(1),
            left_at: Cell::new(None),
        };
        Scheduler::init(&network.host.exec(network.env()), &[]).unwrap();
        network
    }

    fn env(&self) -> Env {
        let height = self.block.get();
        Env {
            height,
            time: height * A_BLOCK,
            ..MockHost::env(PROGRAM)
        }
    }

    fn sends(&self, (program, account): (&str, u64), op: Op) {
        let env = self.env().from_program(program, Some(account));
        <Scheduler as Program>::execute(&self.host.exec(env), op).unwrap();
    }

    fn books(&self, by: (&str, u64), op: Op) -> EntryId {
        self.host.take_output();
        self.sends(by, op);
        abi::decode(&self.host.take_output()).unwrap()
    }

    fn asked(&self, height: u64, after: Option<EntryId>) -> Option<EntryId> {
        let due = kernel::Read::Due {
            height,
            after,
            limit: Some(1),
        };
        let ctx = self.host.query(self.env());
        let answer = Scheduler::kernel_read(&ctx, Read::Scheduler(due)).unwrap();
        let kernel::Reply::Due { entries, .. } = abi::decode(&answer).unwrap() else {
            panic!("Due answers what is due");
        };
        assert!(entries.len() <= 1, "it was asked for one");
        entries.first().map(|entry| entry.id)
    }

    fn ran(&self, entry: EntryId, outcome: Outcome) {
        let env = Env {
            origin: Origin::Root,
            sender: Some(Principal::Root),
            ..self.env()
        };
        let receipt = Receipt {
            program: "mark".into(),
            outcome,
            events: Vec::new(),
            nested: Vec::new(),
        };
        let ran = kernel::Ask::Ran { entry, receipt };
        Scheduler::kernel(&self.host.exec(env), Ask::Scheduler(ran)).unwrap();
    }

    /// What the kernel runs as a block with room for so many ends: each went as `outcome` says, and the
    /// end of the `lost` ones could not be kept.
    fn block_ends(&self, room: usize, outcome: Outcome, lost: &[EntryId]) -> Vec<EntryId> {
        let now = self.block.get();
        let (mut height, mut after) = self.left_at.take().unwrap_or((now, None));
        let mut ran = Vec::new();
        while height <= now {
            let Some(id) = self.asked(height, after) else {
                (height, after) = (height + 1, None);
                continue;
            };
            if ran.len() == room {
                self.left_at.set(Some((height, after)));
                break;
            }
            after = Some(id);
            if !lost.contains(&id) {
                self.ran(id, outcome.clone());
            }
            ran.push(id);
        }
        self.block.set(now + 1);
        ran
    }

    fn runs(&self, blocks: u64) -> Vec<EntryId> {
        (0..blocks)
            .flat_map(|_| self.block_ends(1, applied(), &[]))
            .collect()
    }

    fn keeps_nothing(&self) -> bool {
        let ctx = self.host.query(self.env());
        QUEUED.all(&ctx).unwrap().is_empty()
            && QUEUES.all(&ctx).unwrap().is_empty()
            && HEADS.all(&ctx).unwrap().is_empty()
            && AHEAD.all(&ctx).unwrap().is_empty()
            && TURNS.all(&ctx).unwrap().is_empty()
    }
}

const ADA: (&str, u64) = ("planner", PLANNER);
const BO: (&str, u64) = ("other", OTHER);
const CY: (&str, u64) = ("mark", MARK);

fn at_height(height: u64) -> Op {
    Op::Schedule {
        height,
        target: "mark".into(),
        payload: Vec::new(),
    }
}

fn at_time(time: u64) -> Op {
    Op::ScheduleAt {
        time,
        target: "mark".into(),
        payload: Vec::new(),
    }
}

fn for_this_block() -> Op {
    Op::ScheduleTold {
        when: When::ThisBlock,
        target: "mark".into(),
        payload: Vec::new(),
        told: b"heard:".to_vec(),
    }
}

fn applied() -> Outcome {
    Outcome::Applied { output: Vec::new() }
}

fn refused() -> Outcome {
    Outcome::Rejected(Refusal::new(reason::EXHAUSTED, "no fuel left"))
}

#[test]
fn what_one_account_booked_makes_nobody_else_wait_longer_than_a_turn() {
    let network = SmallBlocks::founded();
    let crowd: Vec<_> = (0..100).map(|_| network.books(ADA, at_height(2))).collect();
    let by_height = network.books(BO, at_height(3));
    let by_time = network.books(CY, at_time(3 * A_BLOCK));
    let first = [crowd[0], crowd[1], by_height, by_time, crowd[2], crowd[3]];
    assert_eq!(network.runs(7), first);
    let late = network.books(BO, at_height(9));
    assert_eq!(network.runs(3), [crowd[4], crowd[5], late]);
}

#[test]
fn accounts_that_each_booked_more_than_there_is_room_for_take_turns_until_all_ran() {
    let network = SmallBlocks::founded();
    let [ada, bo] = [ADA, BO].map(|by| [(); 3].map(|()| network.books(by, at_height(2))));
    let order = [ada[0], bo[0], ada[1], bo[1], ada[2], bo[2]];
    assert_eq!(network.runs(10), order);
    assert!(network.keeps_nothing());
}

#[test]
fn an_accounts_runs_by_time_do_not_wait_for_what_it_booked_by_height() {
    let network = SmallBlocks::founded();
    let crowd = [(); 5].map(|()| network.books(ADA, at_height(2)));
    let by_time = network.books(ADA, at_time(2 * A_BLOCK));
    let over_already = network.books(BO, at_time(0));
    let order = [crowd[0], over_already, by_time, crowd[1], crowd[2]];
    assert_eq!(network.runs(6), order);
}

#[test]
fn a_run_that_cancels_itself_gives_its_turn_away_as_one_that_ends() {
    let network = SmallBlocks::founded();
    let ada = [(); 3].map(|()| network.books(ADA, at_height(2)));
    let bo = network.books(BO, at_height(2));
    network.block.set(2);
    assert_eq!(network.asked(2, None), Some(ada[0]));
    network.sends(ADA, Op::Cancel { entry: ada[0] });
    assert_eq!(network.asked(2, Some(ada[0])), Some(bo));
}

#[test]
fn runs_whose_end_was_not_kept_come_again_and_hold_up_nobody() {
    let network = SmallBlocks::founded();
    let ada = [(); 2].map(|()| network.books(ADA, at_height(2)));
    let bo = network.books(BO, at_height(2));
    let cy = network.books(CY, at_height(2));
    network.block.set(2);
    let lost = [ada[0], bo];
    let once = [ada[0], bo, cy, ada[0], bo, ada[1]];
    assert_eq!(network.block_ends(10, applied(), &lost), once);
    assert_eq!(network.block_ends(10, applied(), &lost), lost);
    let later = network.books(CY, at_height(5));
    assert_eq!(network.block_ends(10, applied(), &lost), lost);
    assert_eq!(network.block_ends(10, applied(), &lost), [later]);
    assert_eq!(network.block_ends(10, applied(), &[]), lost);
    assert!(network.keeps_nothing());
}

#[test]
fn a_run_whose_end_was_not_kept_moves_behind_the_rest_of_its_account() {
    let network = SmallBlocks::founded();
    let ada = [(); 2].map(|()| network.books(ADA, at_height(2)));
    let bo = [(); 3].map(|()| network.books(BO, at_height(2)));
    network.block.set(2);
    let ran = (0..8).flat_map(|_| network.block_ends(1, applied(), &ada[..1]));
    let order = [ada[0], bo[0], ada[0], bo[1], bo[2], ada[1], ada[0], ada[0]];
    assert_eq!(ran.collect::<Vec<_>>(), order);
}

#[test]
fn what_a_run_that_comes_last_books_for_this_block_comes_in_it() {
    let network = SmallBlocks::founded();
    let [lost, first, second] = [(); 3].map(|()| network.books(ADA, at_height(2)));
    network.block.set(2);
    assert_eq!(network.asked(2, Some(lost)), Some(first));
    network.ran(first, applied());
    assert_eq!(network.asked(2, Some(first)), Some(lost));
    assert_eq!(network.asked(2, Some(lost)), Some(second));
    let booked = network.books(BO, for_this_block());
    network.ran(second, applied());
    assert_eq!(network.asked(2, Some(second)), Some(booked));
}

#[test]
fn what_the_first_run_of_a_block_books_for_it_comes_in_it_whatever_an_earlier_block_left() {
    let network = SmallBlocks::founded();
    let [lost, behind] = [(); 2].map(|()| network.books(ADA, at_height(2)));
    let cy = network.books(CY, at_height(3));
    let bo = network.books(BO, at_time(4 * A_BLOCK));
    network.block.set(2);
    let ends = || network.block_ends(10, applied(), &[lost]);
    assert_eq!(ends(), [lost, behind, lost]);
    assert_eq!(ends(), [lost, cy]);
    assert_eq!(network.asked(4, None), Some(bo));
    let booked = network.books(CY, for_this_block());
    network.ran(bo, applied());
    assert_eq!(network.asked(4, Some(bo)), Some(booked));
}

#[test]
fn a_run_whose_end_was_not_kept_runs_no_more_often_for_what_ends_behind_it() {
    let network = SmallBlocks::founded();
    let ada = [(); 5].map(|()| network.books(ADA, at_height(2)));
    let [first, second, kept @ ..] = ada;
    network.block.set(2);
    let ends = |lost: &[EntryId]| network.block_ends(20, applied(), lost);
    let order = [first, second, kept[0], first, kept[1], kept[2]];
    assert_eq!(ends(&[first, second]), order);
    assert_eq!(ends(&[first, second]), [first, second]);
    assert_eq!(ends(&[]), [first, second]);
    assert!(network.keeps_nothing());
}

#[test]
fn what_waits_still_does_not_run_for_each_height_the_kernel_walks_up() {
    let network = SmallBlocks::founded();
    let ada = [(); 5].map(|()| network.books(ADA, at_height(2)));
    network.block.set(2);
    let ends = |room| network.block_ends(room, applied(), &ada);
    assert_eq!([ends(1), ends(1), ends(1)].concat(), ada[..3]);
    assert_eq!(ends(20), [&ada[3..], &ada[..]].concat());
}

#[test]
fn hearing_that_a_run_was_refused_takes_a_turn_of_the_account_that_booked_it() {
    let network = SmallBlocks::founded();
    let told = Op::ScheduleTold {
        when: When::Height(2),
        target: "mark".into(),
        payload: Vec::new(),
        told: b"heard:".to_vec(),
    };
    let ada = [(); 2].map(|()| network.books(ADA, told.clone()));
    let bo = network.books(BO, at_height(2));
    network.block.set(2);
    assert_eq!(network.block_ends(1, refused(), &[]), [ada[0]]);
    let heard = bo + 1;
    assert_eq!(network.runs(3), [bo, ada[1], heard]);
}

#[test]
fn what_was_booked_before_there_were_queues_stands_in_one_of_its_own_once_all_is_noted() {
    let network = SmallBlocks::founded();
    let ctx = || network.host.exec(network.env());
    NOTED.remove(&ctx());
    let older = [(); 3].map(|()| network.books(ADA, at_height(2)));
    let older_by_time = network.books(BO, at_time(3 * A_BLOCK));
    let mut page = queues::note_older(&ctx(), None).unwrap();
    let newer = network.books(BO, at_height(2));
    network.block.set(2);
    let next = network.asked(2, Some(older[0]));
    assert_eq!(next, Some(older[1]), "the oldest first until all is noted");
    while page.is_some() {
        page = queues::note_older(&ctx(), page).unwrap();
    }
    let order = [older[0], newer, older[1], older_by_time, older[2]];
    assert_eq!(network.runs(6), order);
}
