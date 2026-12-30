//! The scheduler role: a program books a run of an op for a later height, a time or this block's end, or
//! one of its own in turn, only it cancels the entry and only before the run, only the kernel says it
//! ran, whoever asked to hear of a refusal is told, and the kernel's `Due` pages every entry due by a
//! height that has not run, oldest first, or brings each once in an order of the role's own where the
//! kernel asks for one at a time. [`run`] checks every rule below.

use abi::Receipt;
use program::{Env, Error, MockHost, Origin, Principal, Program, code};
use scheduler_role::{Entry, EntryId, Op, Query, Reply, RunRefused, When};

use crate::{ask, env, execute, kernel, same_bytes};

pub trait Fixture {
    type Program: Program;

    fn host(&self) -> MockHost;
}

pub fn run(fixture: &impl Fixture) {
    the_role_is_the_first_variants(fixture);
    only_a_program_schedules_and_only_for_a_later_height(fixture);
    a_schedule_answers_its_entry_id_and_keeps_the_entry(fixture);
    only_its_scheduler_cancels_an_entry_and_only_before_it_runs(fixture);
    only_the_kernel_says_an_entry_ran_and_a_refused_one_keeps_the_receipt(fixture);
    a_run_in_turn_is_the_askers_own_and_answers_no_entry(fixture);
    a_refusal_is_told_to_whoever_asked_to_hear_and_to_nobody_else(fixture);
    the_kernel_is_owed_every_entry_due_by_a_height_oldest_first(fixture);
    the_kernels_page_is_cut_and_goes_on_after_what_ran(fixture);
    asked_for_one_at_a_time_every_entry_due_comes_once(fixture);
}

const SCHEDULER: &str = "caller";
const OTHER: &str = "other";
const TARGET: &str = "target";
const HEIGHT: u64 = 10;
const MANY: usize = 1_000;

fn program() -> String {
    MockHost::role(abi::role::SCHEDULER)
}

fn from(origin: Origin) -> Env {
    let sender = match origin {
        Origin::Root => Principal::Root,
        _ => Principal::Account(7),
    };
    env(&program(), HEIGHT, origin, Some(sender))
}

fn by(sender: &str) -> Origin {
    Origin::Program(sender.into())
}

fn signed() -> Origin {
    Origin::Signed(b"anyone".to_vec())
}

fn book(when: When, told: Option<Vec<u8>>) -> Op {
    Op::Book {
        when,
        target: TARGET.into(),
        payload: vec![HEIGHT as u8],
        told,
    }
}

fn schedule_op(height: u64) -> Op {
    book(When::Height(height), None)
}

fn receipt() -> Receipt {
    let refusal = abi::Refusal::new(abi::reason::EXHAUSTED, "no fuel left");
    Receipt {
        program: TARGET.into(),
        outcome: abi::Outcome::Rejected(refusal),
        events: Vec::new(),
        nested: Vec::new(),
    }
}

fn send<F: Fixture>(host: &MockHost, origin: Origin, op: &Op) -> Result<(), Error> {
    host.attempt(|| execute::<F::Program>(host, from(origin), op))
}

fn booked<F: Fixture>(host: &MockHost, scheduler: &str, op: &Op) -> Option<EntryId> {
    host.take_output();
    send::<F>(host, by(scheduler), op)
        .unwrap_or_else(|e| panic!("scheduler: {scheduler} sends {op:?}: {e:?}"));
    abi::decode(&host.take_output())
        .unwrap_or_else(|e| panic!("scheduler: Book answers its entry id, or none: {e}"))
}

fn schedule<F: Fixture>(host: &MockHost, scheduler: &str, height: u64) -> EntryId {
    booked::<F>(host, scheduler, &schedule_op(height))
        .unwrap_or_else(|| panic!("scheduler: Book for a height answers its entry id"))
}

fn entry<F: Fixture>(host: &MockHost, id: EntryId) -> Option<Entry> {
    match ask::<F::Program, Reply>(host, &program(), HEIGHT, &Query::Entry { id }) {
        Ok(Reply::Entry(entry)) => entry,
        other => panic!("scheduler: Entry({id}) answers Entry, not {other:?}"),
    }
}

fn owed<F: Fixture>(
    host: &MockHost,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> (Vec<EntryId>, Option<EntryId>) {
    owed_in::<F>(host, HEIGHT, height, after, limit)
}

fn owed_in<F: Fixture>(
    host: &MockHost,
    block: u64,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> (Vec<EntryId>, Option<EntryId>) {
    use abi::kernel::scheduler::{Read, Reply};
    let read = Read::Due {
        height,
        after,
        limit,
    };
    let asked = abi::kernel::Read::Scheduler(read.clone());
    let ctx = host.query(crate::root(&program(), block));
    let reply = F::Program::kernel_read(&ctx, asked)
        .unwrap_or_else(|e| panic!("scheduler: the kernel reads {read:?}: {e:?}"));
    match abi::decode(&reply) {
        Ok(Reply::Due { entries, next }) => (entries.iter().map(|entry| entry.id).collect(), next),
        other => panic!("scheduler: the kernel's {read:?} answers Due, not {other:?}"),
    }
}

#[track_caller]
fn refused_as(result: Result<(), Error>, code: &str, what: &str) {
    assert_eq!(
        result.map_err(|e| e.code),
        Err(code.into()),
        "scheduler: {what} is refused {code}"
    );
}

fn kernel_ran<F: Fixture>(host: &MockHost, entry: EntryId) -> Result<(), Error> {
    kernel_ran_in::<F>(host, HEIGHT, entry)
}

fn kernel_ran_in<F: Fixture>(host: &MockHost, block: u64, entry: EntryId) -> Result<(), Error> {
    let ran = abi::kernel::scheduler::Ask::Ran {
        entry,
        receipt: receipt(),
    };
    let env = crate::root(&program(), block);
    host.attempt(move || kernel::<F::Program>(host, env, abi::kernel::Ask::Scheduler(ran)))
}

pub fn the_role_is_the_first_variants<F: Fixture>(_: &F) {
    type M<F> = <F as Fixture>::Program;
    let m = program();
    for op in [
        schedule_op(HEIGHT + 1),
        book(When::Time(5), Some(vec![4])),
        book(When::ThisBlock, None),
        book(When::InTurn, None),
        Op::Cancel { entry: 3 },
    ] {
        same_bytes::<<M<F> as Program>::Op>(&m, "Op", &op);
    }
    same_bytes::<<M<F> as Program>::Query>(&m, "Query", &Query::Entry { id: 3 });
    let kept = Entry {
        id: 3,
        scheduler: SCHEDULER.into(),
        height: HEIGHT,
        target: TARGET.into(),
        payload: vec![1],
        receipt: Some(receipt()),
    };
    for reply in [Reply::Entry(Some(kept)), Reply::Entry(None)] {
        same_bytes::<<M<F> as Program>::Reply>(&m, "Reply", &reply);
    }
}

pub fn only_a_program_schedules_and_only_for_a_later_height<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    for origin in [signed(), Origin::Root] {
        let scheduled = send::<F>(&host, origin.clone(), &schedule_op(HEIGHT + 1));
        refused_as(
            scheduled,
            code::UNAUTHORIZED,
            &format!("Book from {origin:?}"),
        );
    }
    for height in [HEIGHT - 1, HEIGHT] {
        let scheduled = send::<F>(&host, by(SCHEDULER), &schedule_op(height));
        refused_as(
            scheduled,
            code::INVALID_INPUT,
            &format!("Book for height {height} from height {HEIGHT}"),
        );
    }
    assert_eq!(
        owed::<F>(&host, HEIGHT + 1, None, None),
        (Vec::new(), None),
        "scheduler: a refused Book keeps nothing"
    );
}

pub fn a_schedule_answers_its_entry_id_and_keeps_the_entry<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let first = schedule::<F>(&host, SCHEDULER, HEIGHT + 2);
    let second = schedule::<F>(&host, OTHER, HEIGHT + 2);
    assert_ne!(first, second, "scheduler: every entry has its own id");
    let kept = Entry {
        id: first,
        scheduler: SCHEDULER.into(),
        height: HEIGHT + 2,
        target: TARGET.into(),
        payload: vec![HEIGHT as u8],
        receipt: None,
    };
    assert_eq!(
        entry::<F>(&host, first),
        Some(kept),
        "scheduler: the entry names the program that scheduled it, as the kernel runs it"
    );
}

pub fn only_its_scheduler_cancels_an_entry_and_only_before_it_runs<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let cancelled = schedule::<F>(&host, SCHEDULER, HEIGHT + 1);
    let ran = schedule::<F>(&host, SCHEDULER, HEIGHT + 1);
    let cancel = |entry| Op::Cancel { entry };
    for origin in [by(OTHER), signed(), Origin::Root] {
        let refused = send::<F>(&host, origin.clone(), &cancel(cancelled));
        refused_as(
            refused,
            code::UNAUTHORIZED,
            &format!("Cancel from {origin:?}"),
        );
    }
    send::<F>(&host, by(SCHEDULER), &cancel(cancelled))
        .unwrap_or_else(|e| panic!("scheduler: its scheduler cancels an entry: {e:?}"));
    assert_eq!(
        entry::<F>(&host, cancelled),
        None,
        "scheduler: a cancelled entry is gone"
    );
    assert_eq!(
        owed::<F>(&host, HEIGHT + 1, None, None),
        (vec![ran], None),
        "scheduler: a cancelled entry is due no longer"
    );
    kernel_ran::<F>(&host, ran).unwrap();
    let late = send::<F>(&host, by(SCHEDULER), &cancel(ran));
    refused_as(
        late,
        code::WRONG_STATE,
        "Cancel of an entry that ran and was refused",
    );
}

pub fn only_the_kernel_says_an_entry_ran_and_a_refused_one_keeps_the_receipt<F: Fixture>(
    fixture: &F,
) {
    let host = fixture.host();
    let id = schedule::<F>(&host, SCHEDULER, HEIGHT + 1);
    kernel_ran::<F>(&host, id)
        .unwrap_or_else(|e| panic!("scheduler: the kernel says an entry ran: {e:?}"));
    assert_eq!(
        entry::<F>(&host, id).and_then(|entry| entry.receipt),
        Some(receipt()),
        "scheduler: the entry keeps a refused run's receipt"
    );
    assert_eq!(
        owed::<F>(&host, HEIGHT + 1, None, None),
        (Vec::new(), None),
        "scheduler: an entry that ran is due no longer"
    );
    assert!(
        kernel_ran::<F>(&host, id).is_err(),
        "scheduler: an entry runs once"
    );
}

pub fn a_run_in_turn_is_the_askers_own_and_answers_no_entry<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let in_turn = |target: &str, told| Op::Book {
        when: When::InTurn,
        target: target.into(),
        payload: vec![1],
        told,
    };
    for op in [in_turn(OTHER, None), in_turn(SCHEDULER, Some(vec![4]))] {
        let refused = send::<F>(&host, by(SCHEDULER), &op);
        refused_as(refused, code::INVALID_INPUT, &format!("{op:?}"));
    }
    assert_eq!(
        booked::<F>(&host, SCHEDULER, &in_turn(SCHEDULER, None)),
        None,
        "scheduler: a run in turn has no entry to answer"
    );
    let (due, _) = owed::<F>(&host, HEIGHT + 1, None, None);
    let [run] = due[..] else {
        panic!("scheduler: with nobody before it, its turn is the next block, not {due:?}");
    };
    let entry = entry::<F>(&host, run).map(|entry| (entry.scheduler, entry.target, entry.payload));
    assert_eq!(
        entry,
        Some((SCHEDULER.into(), SCHEDULER.into(), vec![1])),
        "scheduler: a run in turn is an op of the asker's own"
    );
}

pub fn a_refusal_is_told_to_whoever_asked_to_hear_and_to_nobody_else<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let start = vec![4, 5];
    let hears = book(When::Height(HEIGHT + 1), Some(start.clone()));
    let asked = booked::<F>(&host, SCHEDULER, &hears).expect("a run at a height has an entry");
    let unasked = schedule::<F>(&host, SCHEDULER, HEIGHT + 1);
    for entry in [asked, unasked] {
        kernel_ran::<F>(&host, entry).unwrap();
    }
    let (due, _) = owed::<F>(&host, HEIGHT + 1, None, None);
    let told = due.iter().filter_map(|id| entry::<F>(&host, *id));
    let told: Vec<(String, Vec<u8>)> = told.map(|entry| (entry.target, entry.payload)).collect();
    let abi::Outcome::Rejected(refusal) = receipt().outcome else {
        unreachable!("the run was refused");
    };
    let why = RunRefused {
        entry: asked,
        refusal,
    };
    assert_eq!(
        told,
        [(SCHEDULER.to_owned(), [start, abi::encode(&why)].concat())],
        "scheduler: the start of the op that `told` is, followed by why, in a run of its own"
    );
}

pub fn the_kernel_is_owed_every_entry_due_by_a_height_oldest_first<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let first = schedule::<F>(&host, SCHEDULER, HEIGHT + 2);
    let elsewhere = schedule::<F>(&host, SCHEDULER, HEIGHT + 1);
    let second = schedule::<F>(&host, OTHER, HEIGHT + 2);
    let third = schedule::<F>(&host, SCHEDULER, HEIGHT + 2);
    assert_eq!(
        owed::<F>(&host, HEIGHT + 2, None, None),
        (vec![elsewhere, first, second, third], None),
        "scheduler: the kernel's Due is every entry due by the height, oldest height first, then as made"
    );
    assert_eq!(
        owed::<F>(&host, HEIGHT + 1, None, None),
        (vec![elsewhere], None),
        "scheduler: the kernel's Due is nothing later"
    );
    let (page, next) = owed::<F>(&host, HEIGHT + 2, None, Some(2));
    assert_eq!(
        page,
        [elsewhere, first],
        "scheduler: the kernel's Due pages by limit"
    );
    let Some(next) = next else {
        panic!("scheduler: a full page names where the next starts");
    };
    let (rest, _) = owed::<F>(&host, HEIGHT + 2, Some(next), Some(2));
    assert_eq!(
        rest,
        [second, third],
        "scheduler: the kernel's Due resumes after an entry"
    );
}

pub fn the_kernels_page_is_cut_and_goes_on_after_what_ran<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let made: Vec<EntryId> = (0..MANY)
        .map(|_| schedule::<F>(&host, SCHEDULER, HEIGHT + 1))
        .collect();
    let mut listed = Vec::new();
    let mut after = None;
    loop {
        let (page, next) = owed::<F>(&host, HEIGHT + 1, after, None);
        assert!(
            page.len() < made.len(),
            "scheduler: the kernel's Due with no limit cuts its own page, so no answer grows with what is due"
        );
        for id in &page {
            kernel_ran::<F>(&host, *id).unwrap();
        }
        listed.extend(page);
        let Some(next) = next else {
            break;
        };
        after = Some(next);
    }
    assert_eq!(
        listed, made,
        "scheduler: the pages the kernel runs one after another are every entry due, once"
    );
}

pub fn asked_for_one_at_a_time_every_entry_due_comes_once<F: Fixture>(fixture: &F) {
    let host = fixture.host();
    let block = HEIGHT + 2;
    let mut made: Vec<EntryId> = [HEIGHT + 2, HEIGHT + 1, HEIGHT + 2]
        .map(|height| schedule::<F>(&host, SCHEDULER, height))
        .into();
    let later = schedule::<F>(&host, SCHEDULER, HEIGHT + 3);
    let mut came = Vec::new();
    let mut after = None;
    while came.len() <= made.len() {
        let (due, _) = owed_in::<F>(&host, block, block, after, Some(1));
        assert!(
            due.len() <= 1,
            "scheduler: the kernel's Due is no longer than its limit"
        );
        let Some(id) = due.first() else {
            break;
        };
        kernel_ran_in::<F>(&host, block, *id).unwrap();
        came.push(*id);
        after = Some(*id);
    }
    came.sort_unstable();
    made.sort_unstable();
    assert_eq!(
        came, made,
        "scheduler: asked for one entry at a time, the kernel's Due brings each one due once, and not {later}, which is due later"
    );
}
