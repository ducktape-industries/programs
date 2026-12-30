//! What was taken down, counted in the order it came, some at a time in runs of its own: what each
//! means for every promise that listens where it happened, how the last few of a promise stand, and
//! whether that breaks it or brings it back. The promises agreed to and the proposals each have a line
//! of their own, so neither waits for the other, and one whose counting is refused is passed over.
use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted, unauthorized, wrong_state};
use identity_role::AsksAccount as _;
use scheduler_role::{Op as Scheduler, RunRefused, When};

use crate::state::{
    BREAKS, CASES, COUNTED, HEARD_AT, Heard, JOINED, Judged, PROMISES, Path, TAKEN, Taken, WAITING,
    Waiting, What, case, promise,
};
use crate::{
    Break, Came, Case, Counted, Measure, Op, Over, PassedOver, Pattern, Promise, PromiseId, SECOND,
    Stands, Tally, Which, hearing, telling, work,
};

const JUDGED_AT_ONCE: u64 = 20;

pub(crate) fn take_down(ctx: &ExecCtx, which: Which, what: What) -> Result<(), Error> {
    let env = ctx.env();
    let mut line = WAITING.get(ctx, &which)?.unwrap_or_default();
    let taken = Taken {
        time: env.time,
        what,
    };
    TAKEN.put(ctx, &(which, line.next), &taken);
    line.next += 1;
    let is_booked = line.booked >= env.height;
    if !is_booked {
        book_a_count(ctx, which, &mut line);
    }
    WAITING.put(ctx, &which, &line);
    Ok(())
}

fn book_a_count(ctx: &ExecCtx, which: Which, line: &mut Waiting) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    line.booked = env.height.saturating_add(1);
    let next = Scheduler::Book {
        when: When::Height(line.booked),
        target: env.program.clone(),
        payload: abi::encode(&Op::Count { which }),
        told: Some(RunRefused::told_as(|refused| Op::CountRefused {
            which,
            refused,
        })),
    };
    ctx.emit(scheduler.clone(), &next, Wanted::Wanted);
}

/// The next thing to judge in a line: what came first of what waits, for the next promise that
/// listens where it happened.
struct Turn {
    judged: Judged,
    address: Path,
}

fn first(ctx: &QueryCtx, which: Which, line: &Waiting) -> Result<Option<Taken>, Error> {
    match line.first < line.next {
        true => TAKEN.get(ctx, &(which, line.first)),
        false => Ok(None),
    }
}

/// Whose turn it is of the first in a line, or none once it was judged for everybody.
fn turn(
    ctx: &QueryCtx,
    which: Which,
    what: &What,
    judged: Option<&Judged>,
) -> Result<Option<Turn>, Error> {
    let heard = match what {
        What::Due { promise, .. } | What::Reported { promise, .. } => {
            let judged_for = Judged {
                place: 0,
                promise: *promise,
                work: None,
            };
            let address = match what {
                What::Due { address, .. } => address.clone(),
                What::Reported { .. } | What::Heard(_) => own_place(ctx, *promise)?,
            };
            return Ok(judged.is_none().then_some(Turn {
                judged: judged_for,
                address,
            }));
        }
        What::Heard(heard) => heard,
    };
    let from = judged.map_or(0, |judged| judged.place);
    let places = (0..).zip(heard.places());
    for (place, (address, path)) in places.skip_while(|(place, _)| *place < from) {
        let there = HEARD_AT.prefix_of(&(which, path.clone()));
        let there = match judged.filter(|judged| judged.place == place) {
            Some(Judged { promise, work, .. }) => {
                there.after(HEARD_AT.key(&(which, path, *promise, work.clone())))
            }
            None => there,
        };
        if let Some((.., promise, work)) = HEARD_AT.scan(ctx, there.limit(1))?.pop() {
            return Ok(Some(Turn {
                judged: Judged {
                    place,
                    promise,
                    work,
                },
                address: address.clone(),
            }));
        }
    }
    Ok(None)
}

fn next_in_line(ctx: &ExecCtx, which: Which, line: &mut Waiting) {
    TAKEN.remove(ctx, &(which, line.first));
    line.first += 1;
    line.judged = None;
}

fn goes_on(ctx: &ExecCtx, which: Which, mut line: Waiting) {
    if line.first < line.next {
        book_a_count(ctx, which, &mut line);
    }
    WAITING.put(ctx, &which, &line);
}

pub(crate) fn count(ctx: &ExecCtx, which: Which) -> Result<(), Error> {
    let mut line = WAITING.get(ctx, &which)?.unwrap_or_default();
    line.booked = 0;
    let at_once = match std::mem::take(&mut line.one_by_one) {
        true => 1,
        false => JUDGED_AT_ONCE,
    };
    for _ in 0..at_once {
        let Some(taken) = first(ctx, which, &line)? else {
            break;
        };
        let Some(turn) = turn(ctx, which, &taken.what, line.judged.as_ref())? else {
            next_in_line(ctx, which, &mut line);
            continue;
        };
        judge(ctx, (which, line.first), &taken, &turn)?;
        line.judged = Some(turn.judged);
    }
    goes_on(ctx, which, line);
    Ok(())
}

fn judge(
    ctx: &ExecCtx,
    (which, number): (Which, u64),
    taken: &Taken,
    turn: &Turn,
) -> Result<(), Error> {
    let Turn { judged, address } = turn;
    let (id, time) = (judged.promise, taken.time);
    let heard = match &taken.what {
        What::Due { .. } => return late(ctx, id, address, time),
        What::Reported { kept, said, .. } => {
            return reported(ctx, id, address, (*kept, said), time);
        }
        What::Heard(heard) => heard,
    };
    if let Some(work) = &judged.work {
        return work::heard(ctx, id, work, time);
    }
    let joined = JOINED.get(ctx, &id)?.filter(|_| which == Which::Agreed);
    match joined.is_some_and(|joined| number < joined) {
        true => Ok(()),
        false => measured(ctx, id, address, heard, time),
    }
}

/// A count was refused. The one it stopped at is not known, so the next count judges one by itself;
/// where that is refused too it is that one, and it is passed over.
pub(crate) fn refused(ctx: &ExecCtx, which: Which, refused: &RunRefused) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let mut line = WAITING.get(ctx, &which)?.unwrap_or_default();
    let was_one = std::mem::replace(&mut line.one_by_one, true);
    if was_one {
        pass_over(ctx, which, &mut line, &refused.refusal.sentence)?;
    }
    goes_on(ctx, which, line);
    Ok(())
}

fn pass_over(ctx: &ExecCtx, which: Which, line: &mut Waiting, why: &str) -> Result<(), Error> {
    let Some(taken) = first(ctx, which, line)? else {
        return Ok(());
    };
    let Some(turn) = turn(ctx, which, &taken.what, line.judged.as_ref())? else {
        next_in_line(ctx, which, line);
        return Ok(());
    };
    let id = turn.judged.promise;
    line.judged = Some(turn.judged);
    let Some(mut promise) = PROMISES.get(ctx, &id)? else {
        return Ok(());
    };
    let times = promise.passed_over.map_or(0, |over| over.times) + 1;
    promise.passed_over = Some(PassedOver {
        times,
        why: why.to_owned(),
        time: taken.time,
    });
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

fn is_its_own(ctx: &QueryCtx, promise: PromiseId, address: &Path) -> Result<bool, Error> {
    let own = telling::address(ctx, &[&promise.to_string()]);
    let Some(own) = own.map(|own| hearing::kept(ctx, &own)).transpose()? else {
        return Ok(false);
    };
    let above = subscriber_trait::lineage(address).unwrap_or_default();
    Ok(above.contains(&own))
}

/// What an announcement at an address means for a promise measured there.
fn measured(
    ctx: &ExecCtx,
    id: PromiseId,
    address: &Path,
    heard: &Heard,
    time: u64,
) -> Result<(), Error> {
    let mut promise = promise(ctx, id)?;
    let tail = ducklink::parts(address).map(|(_, tail)| tail);
    let (Some(at), Some(tail)) = (promise.terms.measure.at(), tail) else {
        return Ok(());
    };
    let is_there = Pattern::read(at)?.takes(&tail) && !is_its_own(ctx, id, address)?;
    let is_measured = is_there && promise.stands() != Stands::Ended;
    if !is_measured {
        return Ok(());
    }
    let says = |words: &[String]| words.contains(&heard.kind);
    match &promise.terms.measure {
        Measure::AsTold { kept, broken, .. } => {
            let was_kept = says(kept);
            let is_told = was_kept || says(broken);
            if is_told {
                let told = Counted {
                    n: 0,
                    address: address.clone(),
                    said: heard.text.clone(),
                    since: time,
                    kept: was_kept,
                    came: Came::At(time),
                    task: None,
                };
                count_one(ctx, &mut promise, told, time)?;
            }
        }
        Measure::InTime {
            begins,
            kept,
            broken,
            off,
            ..
        } => {
            let came = match (says(kept), says(broken)) {
                (true, _) => Some(Came::At(time)),
                (false, true) => Some(Came::Failed(time)),
                (false, false) => (says(off) || heard.closed).then_some(Came::Off(time)),
            };
            let has_failed = matches!(came, Some(Came::Failed(_)));
            let next_is_due = has_failed && promise.terms.measure.beats();
            let begins_there = (says(begins) || next_is_due) && !heard.closed;
            if let Some(came) = came {
                over(ctx, &mut promise, address, came, time)?;
            }
            if begins_there {
                begin(ctx, &promise, address, &heard.text, time)?;
            }
        }
        Measure::Done { begins, .. } => {
            let opens_work = says(begins)
                && work::is_each_case(&promise)
                && begin(ctx, &promise, address, &heard.text, time)?;
            if opens_work {
                work::tend_apart(ctx, id, Some(address.clone()));
            }
        }
        Measure::Reported { .. } => {}
    }
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

/// Starts the clock at an address where none runs.
pub(crate) fn begin(
    ctx: &ExecCtx,
    promise: &Promise,
    address: &Path,
    said: &str,
    time: u64,
) -> Result<bool, Error> {
    let place = (promise.id, address.clone());
    let Some(seconds) = promise.terms.measure.seconds() else {
        return Ok(false);
    };
    if case(ctx, promise, address)?.is_some() {
        return Ok(false);
    }
    let case = Case {
        address: address.clone(),
        said: said.to_owned(),
        since: time,
        due: time.saturating_add(seconds.saturating_mul(SECOND)),
        late: None,
        task: None,
    };
    CASES.put(ctx, &place, &case);
    if let Ok(scheduler) = ctx.env().role(abi::role::SCHEDULER) {
        let due = Op::Due {
            promise: promise.id,
            address: address.clone(),
        };
        let once_it_passed = Scheduler::Book {
            when: When::Time(case.due.saturating_add(1)),
            target: ctx.env().program.clone(),
            payload: abi::encode(&due),
            told: None,
        };
        ctx.emit(scheduler.clone(), &once_it_passed, Wanted::Wanted);
    }
    Ok(true)
}

/// What began at an address is over: kept, failed or called off.
pub(crate) fn over(
    ctx: &ExecCtx,
    promise: &mut Promise,
    address: &Path,
    came: Came,
    time: u64,
) -> Result<(), Error> {
    let Some(case) = case(ctx, promise, address)? else {
        return Ok(());
    };
    CASES.remove(ctx, &(promise.id, address.clone()));
    if let Some(n) = case.late {
        let counted = COUNTED.get(ctx, &(promise.id, n))?;
        if let Some(counted) = counted {
            COUNTED.put(ctx, &(promise.id, n), &Counted { came, ..counted });
        }
        return Ok(());
    }
    let in_time = time <= case.due;
    let kept = match came {
        Came::Off(_) if in_time => return Ok(()),
        Came::At(_) => in_time,
        Came::Off(_) | Came::Failed(_) | Came::NotYet | Came::Never => false,
    };
    count_one(ctx, promise, counted_as(case, kept, came), time)?;
    Ok(())
}

fn counted_as(case: Case, kept: bool, came: Came) -> Counted {
    Counted {
        n: 0,
        address: case.address,
        said: case.said,
        since: case.since,
        kept,
        came,
        task: case.task,
    }
}

pub(crate) fn due(ctx: &ExecCtx, id: PromiseId, address: &str) -> Result<(), Error> {
    let promise = promise(ctx, id)?;
    let address = hearing::kept(ctx, address)?;
    let now = ctx.env().time;
    let begun = case(ctx, &promise, &address)?;
    let begun = begun.filter(|_| promise.stands() != Stands::Ended);
    let has_passed = begun.is_some_and(|case| case.late.is_none() && now > case.due);
    if !has_passed {
        return Ok(());
    }
    let due = What::Due {
        promise: id,
        address,
    };
    take_down(ctx, promise.counted_among(), due)
}

/// The time what began at an address had to be kept by came, and it was not kept.
fn late(ctx: &ExecCtx, id: PromiseId, address: &Path, time: u64) -> Result<(), Error> {
    let mut promise = promise(ctx, id)?;
    let place = (id, address.clone());
    let case = case(ctx, &promise, address)?;
    let case = case.filter(|case| case.late.is_none() && time > case.due);
    let Some(mut case) = case.filter(|_| promise.stands() != Stands::Ended) else {
        return Ok(());
    };
    match promise.terms.measure.beats() {
        true => {
            let said = case.said.clone();
            CASES.remove(ctx, &place);
            count_one(
                ctx,
                &mut promise,
                counted_as(case, false, Came::Never),
                time,
            )?;
            begin(ctx, &promise, address, &said, time)?;
        }
        false => {
            let counted = counted_as(case.clone(), false, Came::NotYet);
            case.late = Some(count_one(ctx, &mut promise, counted, time)?);
            CASES.put(ctx, &place, &case);
        }
    }
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

pub(crate) fn report(ctx: &ExecCtx, id: PromiseId, kept: bool, said: String) -> Result<(), Error> {
    let promise = promise(ctx, id)?;
    let Measure::Reported { by, .. } = promise.terms.measure else {
        return Err(wrong_state(format!(
            "promise {id} is counted by what is announced at {}, and nobody reports it",
            promise.terms.measure.at().unwrap_or_default()
        )));
    };
    if ctx.sender_account()? != by {
        return Err(unauthorized(format!(
            "account {by} alone reports promise {id}. {}",
            ctx.ask_account_to_sign(by, "this op")?
        )));
    }
    if promise.stands() == Stands::Ended {
        return Err(wrong_state(format!(
            "promise {id} is kept no more, so nothing is counted for it: Promise says who ended it and what stands in its place"
        )));
    }
    let reported = What::Reported {
        promise: id,
        kept,
        said,
    };
    take_down(ctx, promise.counted_among(), reported)
}

fn reported(
    ctx: &ExecCtx,
    id: PromiseId,
    address: &Path,
    (kept, said): (bool, &str),
    time: u64,
) -> Result<(), Error> {
    late(ctx, id, address, time)?;
    let mut promise = promise(ctx, id)?;
    let counts = promise.stands() != Stands::Ended && time >= promise.counts_since();
    if !counts {
        return Ok(());
    }
    CASES.remove(ctx, &(id, address.clone()));
    let told = Counted {
        n: 0,
        address: address.clone(),
        said: said.to_owned(),
        since: time,
        kept,
        came: Came::At(time),
        task: None,
    };
    count_one(ctx, &mut promise, told, time)?;
    begin(ctx, &promise, address, said, time)?;
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

/// Where a promise somebody reports has its clock: at its own address.
pub(crate) fn own_place(ctx: &QueryCtx, id: PromiseId) -> Result<Path, Error> {
    let own = telling::address(ctx, &[&id.to_string()]).unwrap_or_default();
    hearing::kept(ctx, &own)
}

fn count_one(
    ctx: &ExecCtx,
    promise: &mut Promise,
    counted: Counted,
    time: u64,
) -> Result<u64, Error> {
    let of = u64::from(promise.terms.share.of);
    let n = promise.tally.counted + 1;
    let left_behind = n.checked_sub(of).filter(|gone| *gone > 0);
    if let Some(gone) = left_behind {
        let key = (promise.id, gone);
        let row = COUNTED.get(ctx, &key)?;
        let still_counts = gone >= promise.tally.from;
        if let Some(row) = row.filter(|_| still_counts) {
            *side(&mut promise.tally, row.kept) -= 1;
            promise.tally.from = gone + 1;
        }
        COUNTED.remove(ctx, &key);
    }
    promise.tally.counted = n;
    *side(&mut promise.tally, counted.kept) += 1;
    COUNTED.put(ctx, &(promise.id, n), &Counted { n, ..counted });
    match promise.stands() {
        Stands::Kept if promise.too_many_broke() => breaks(ctx, promise, time),
        Stands::Broken if promise.enough_were_kept() => {
            over_with(ctx, promise, Over::Back { time })?;
        }
        Stands::Broken => work::tend_apart(ctx, promise.id, None),
        Stands::Kept | Stands::Proposed | Stands::Ended => {}
    }
    Ok(n)
}

fn side(tally: &mut Tally, kept: bool) -> &mut u32 {
    match kept {
        true => &mut tally.kept,
        false => &mut tally.broken,
    }
}

fn counts_anew(tally: Tally) -> Tally {
    Tally {
        counted: tally.counted,
        from: tally.counted + 1,
        kept: 0,
        broken: 0,
    }
}

pub(crate) fn breaks(ctx: &ExecCtx, promise: &mut Promise, time: u64) {
    promise.breaks += 1;
    let n = promise.breaks;
    let broke = Break {
        n,
        since: time,
        stood: promise.tally,
        over: None,
        task: None,
    };
    BREAKS.put(ctx, &(promise.id, n), &broke);
    promise.broken = Some(n);
    promise.tally = counts_anew(promise.tally);
    telling::broke(ctx, promise, &broke);
    work::tend_apart(ctx, promise.id, None);
}

/// The time it broke is over: it is kept again, or it ended.
pub(crate) fn over_with(ctx: &ExecCtx, promise: &mut Promise, how: Over) -> Result<(), Error> {
    let Some(n) = promise.broken.take() else {
        return Ok(());
    };
    let key = (promise.id, n);
    if let Some(mut broke) = BREAKS.get(ctx, &key)? {
        broke.over = Some(how);
        BREAKS.put(ctx, &key, &broke);
        telling::over(ctx, promise, &broke);
    }
    promise.tally = counts_anew(promise.tally);
    work::tend_apart(ctx, promise.id, None);
    Ok(())
}
