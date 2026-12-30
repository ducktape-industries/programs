//! What an update brings along and what it lands after, as its new code states them
//! (`Program::SPLIT_OFF`, `Program::LANDS_AFTER`). An app that does not run here is kept as its channel
//! told it, and taken up once code comes that split it off (README, "An app that was split off").
use ::program::requires::Before;
use ::program::schema::judge::Reason;
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx};
use crosspond_trait::LinkId;
use programs_role::{Pending, holder_of, named, named_under};
use release_protocol::{Arrival as Taken, What};
use updating::SplitOff;

use crate::codes::Codes;
use crate::composing::{Beside, Met};
use crate::rules::{
    Stands, arrival, ask, came_from, code_under, judge_callers, newest_under, standing_of, take,
    where_a_set_lands,
};
use crate::state::{COMES_WITH, FOLLOWS, LATEST, Sent, TURNED_DOWN};
use crate::{Arrival, Following, State, checksum};

fn subject_of(program: &str) -> String {
    format!("program:{program}")
}

/// Keeps an app that does not run here, and has what waits for it judged again.
pub(crate) fn turn_down(ctx: &ExecCtx, link: LinkId, sent: Sent) -> Result<(), Error> {
    let What::Program { name, .. } = &sent.released.what else {
        return Ok(());
    };
    let name = name.clone();
    let key = (link, sent.released.channel.clone(), subject_of(&name));
    let kept = TURNED_DOWN.get(ctx, &key)?;
    let is_newer = kept.is_none_or(|kept| kept.released.n < sent.released.n);
    if is_newer {
        TURNED_DOWN.put(ctx, &key, &sent);
    }
    judge_callers(ctx, [name].into_iter())
}

pub(crate) fn forget(ctx: &ExecCtx, channel: &(LinkId, String)) -> Result<(), Error> {
    for (key, _) in TURNED_DOWN.scan(ctx, TURNED_DOWN.prefix_of(channel))? {
        TURNED_DOWN.remove(ctx, &key);
    }
    Ok(())
}

/// The program whose update brings `what` along, while an arrival of it is on its way in.
pub(crate) fn brought_by(ctx: &QueryCtx, what: &What) -> Result<Option<ProgramId>, Error> {
    match LATEST.get(ctx, &what.subject())? {
        Some(n) => COMES_WITH.get(ctx, &n),
        None => Ok(None),
    }
}

fn before(codes: &Codes<'_>, code: BlobId, over: BlobId) -> Before {
    let stated = |code| codes.needs(code).ok().flatten().unwrap_or_default();
    stated(code).new_since(&stated(over))
}

/// Which of `programs` will not run as a change made now lands.
fn absent(ctx: &QueryCtx, programs: Vec<ProgramId>) -> Result<Vec<ProgramId>, Error> {
    if programs.is_empty() {
        return Ok(Vec::new());
    }
    let standing = named(ctx, programs.clone(), Some(where_a_set_lands(ctx)))?;
    let each = programs.into_iter().zip(standing);
    let absent = each.filter(|(_, standing)| standing.program.is_none());
    Ok(absent.map(|(program, _)| program).collect())
}

/// What the code of `arrived` split off and does not run here.
pub(crate) fn split_off(codes: &Codes<'_>, arrived: &Arrival) -> Result<Vec<ProgramId>, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let What::Program { code, .. } = what else {
        return Ok(Vec::new());
    };
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    match code_under(ctx, what, standing.as_ref())? {
        Some(over) => absent(ctx, before(codes, code.blob, over).split_off),
        None => Ok(Vec::new()),
    }
}

/// Takes up `split_off`, which the code of `arrived` split off, as the same channel told it last, and
/// answers whether one is on its way in now.
pub(crate) fn take_up(
    ctx: &ExecCtx,
    arrived: &Arrival,
    split_off: Vec<ProgramId>,
) -> Result<bool, Error> {
    let What::Program { name, .. } = &arrived.released.what else {
        return Ok(false);
    };
    let (link, channel) = came_from(arrived);
    let mut is_on_its_way = false;
    for program in split_off {
        let key = (link, channel.clone(), subject_of(&program));
        let Some(sent) = TURNED_DOWN.get(ctx, &key)? else {
            continue;
        };
        let Sent { released, checksum } = sent;
        let taken = take(ctx, link, released, Stands::ComesWith(name.clone()))?;
        if let Some(checksum) = checksum {
            checksum::keep_if_taken(ctx, &checksum, taken);
        }
        if taken == Taken::Announced {
            TURNED_DOWN.remove(ctx, &key);
            is_on_its_way = true;
        }
    }
    Ok(is_on_its_way)
}

/// How new code meets what it lands after: each app it split off that will not run by then, and each
/// app newer code of which came here and is not in yet.
pub(crate) fn met(
    codes: &Codes<'_>,
    (code, over): (BlobId, BlobId),
    brought: &Beside,
) -> Result<Vec<Met>, Error> {
    let ctx = codes.ctx;
    let Before {
        split_off,
        newer_code_of,
    } = before(codes, code, over);
    let comes_too = |program: &ProgramId| brought.codes.contains_key(program).then_some(None);
    let mut met = Vec::new();
    for program in absent(ctx, split_off)? {
        met.push(Met {
            now: Some(Reason::split_off(&program)),
            ends_with_an_update: is_on_its_way(ctx, &program)?,
            then: comes_too(&program),
            callee: Some(program),
        });
    }
    for program in newer_code_of {
        if let Some(program) = with_newer_code(ctx, &program)? {
            met.push(Met {
                now: Some(Reason::lands_after(&program)),
                ends_with_an_update: true,
                then: comes_too(&program),
                callee: Some(program),
            });
        }
    }
    Ok(met)
}

/// Whether an app new here is being fetched, or waits for its vote or its block.
fn is_on_its_way(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let Some(n) = LATEST.get(ctx, &subject_of(program))? else {
        return Ok(false);
    };
    let goes_on = matches!(
        arrival(ctx, n)?.state,
        State::Requesting | State::Held | State::ReadyToSet | State::Scheduled { .. }
    );
    Ok(goes_on && COMES_WITH.has(ctx, &n))
}

/// `program` by the name it runs as, where a release of other code came for it that did not go in yet.
fn with_newer_code(ctx: &QueryCtx, program: &str) -> Result<Option<ProgramId>, Error> {
    let standing = named_under(ctx, program, Some(where_a_set_lands(ctx)))?;
    let Some(runs) = standing.program else {
        return Ok(None);
    };
    let waits = |arrived: &Arrival| {
        let brings_another = match &arrived.released.what {
            What::Program { code, .. } => code.blob != runs.code,
            _ => false,
        };
        let is_over = matches!(
            arrived.state,
            State::Landed | State::Superseded | State::Withdrawn
        );
        brings_another && !is_over
    };
    let is_awaited = newest_under(ctx, program)?.iter().any(waits);
    Ok(is_awaited.then_some(runs.program))
}

/// What a change of `code` put in now has to name as going before it: those it lands after whose own
/// change is scheduled and did not land yet.
pub(crate) fn scheduled_before(
    codes: &Codes<'_>,
    (code, over): (BlobId, BlobId),
) -> Result<Vec<ProgramId>, Error> {
    let ctx = codes.ctx;
    let Before {
        split_off,
        newer_code_of,
    } = before(codes, code, over);
    let is_new_here = split_off.iter().map(|_| true);
    let is_new_here = is_new_here.chain(newer_code_of.iter().map(|_| false));
    let is_new_here: Vec<bool> = is_new_here.collect();
    let programs: Vec<ProgramId> = split_off.into_iter().chain(newer_code_of).collect();
    if programs.is_empty() {
        return Ok(programs);
    }
    let standing = named(ctx, programs, None)?;
    let each = standing.into_iter().zip(is_new_here);
    let waits = each.filter_map(|(standing, is_new_here)| {
        let puts_code = |due: &&Pending| due.change.code().is_some();
        let due = standing.waits.iter().find(puts_code)?;
        let is_waited_for = standing.program.is_none() == is_new_here;
        is_waited_for.then(|| due.change.program().to_owned())
    });
    Ok(waits.collect())
}

/// Held as `from` is, unless the program that keeps the names lets nobody hand one on.
pub(crate) fn held_as(
    codes: &Codes<'_>,
    program: &str,
    from: ProgramId,
) -> Result<SplitOff, Error> {
    let holds_from = holder_of(codes.ctx, &from)?;
    let holds_it = holder_of(codes.ctx, program)?;
    let split_off = SplitOff::held_as(from, holds_from, holds_it);
    let nobody_hands_it_on = codes.leaves_out(abi::role::PROGRAMS, "handing-on")?;
    Ok(SplitOff {
        holder: split_off.holder.filter(|_| !nobody_hands_it_on),
        ..split_off
    })
}

/// Has each channel this network follows tell again all it carries: earlier builds kept nothing of the
/// apps that did not run here.
pub(crate) fn ask_each_channel_again(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    channels: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let followed = FOLLOWS.batch(ctx, after.as_deref(), channels)?;
    for ((link, channel), follow) in followed.rows {
        let is_heard = follow.state == Following::Following && crosspond_trait::is_open(ctx, link)?;
        if is_heard {
            let again = release_protocol::Op::Follow {
                channel: channel.clone(),
            };
            ask(ctx, link, &channel, again)?;
        }
    }
    Ok(followed.next)
}
