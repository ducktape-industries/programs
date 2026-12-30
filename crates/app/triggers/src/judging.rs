//! Judging the triggers on a figure once it was read: which things are beyond the limits by now and for
//! how many readings in a row, and what that opens or ends. That a figure was read is only noted as it is
//! heard, at the same cost however many triggers stand on it, since whoever hears spends what the
//! announcer has. Each trigger is then judged in a run of its own, and one whose judging is refused says
//! why and is passed over, so it holds up no other.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted};
use scheduler_contract::{Op as Scheduler, RunRefused, When};

use crate::state::{DUE, JUDGED, ON, Round, TRIGGERS, WATCHED, Watched, trigger};
use crate::weighed::{Says, Weighed, weigh};
use crate::{Crossing, Op, Trigger, TriggerId, firing};

pub(crate) fn read(ctx: &ExecCtx, figure: &String) -> Result<(), Error> {
    if next(ctx, figure, None)?.is_none() {
        return Ok(());
    }
    let mut round = DUE.get(ctx, figure)?.unwrap_or_default();
    let is_under_way = round.booked >= ctx.env().height;
    if is_under_way {
        round.again = true;
    } else {
        round = Round::default();
        book(ctx, figure, &mut round);
    }
    DUE.put(ctx, figure, &round);
    Ok(())
}

fn book(ctx: &ExecCtx, figure: &str, round: &mut Round) {
    let env = ctx.env();
    let Ok(scheduler) = env.role(abi::role::SCHEDULER) else {
        return;
    };
    round.booked = env.height.saturating_add(1);
    let figure = || figure.to_owned();
    let judge = Scheduler::ScheduleTold {
        when: When::Height(round.booked),
        target: env.program.clone(),
        payload: abi::encode(&Op::Judge { figure: figure() }),
        told: RunRefused::told_as(|refused| Op::JudgeRefused {
            figure: figure(),
            refused,
        }),
    };
    ctx.emit(scheduler.clone(), &judge, Wanted::Wanted);
}

fn next(
    ctx: &QueryCtx,
    figure: &String,
    after: Option<TriggerId>,
) -> Result<Option<TriggerId>, Error> {
    let on = ON.prefix_of(figure);
    let on = match after {
        Some(after) => on.after(ON.key(&(figure.clone(), after))),
        None => on,
    };
    let found = ON.scan(ctx, on.limit(1))?.pop();
    Ok(found.map(|(_, trigger)| trigger))
}

fn goes_on(ctx: &ExecCtx, figure: &String, mut round: Round) -> Result<(), Error> {
    if next(ctx, figure, round.after)?.is_none() {
        let was_read_again = std::mem::take(&mut round.again);
        if !was_read_again {
            DUE.remove(ctx, figure);
            return Ok(());
        }
        round.after = None;
    }
    book(ctx, figure, &mut round);
    DUE.put(ctx, figure, &round);
    Ok(())
}

pub(crate) fn judge(ctx: &ExecCtx, figure: &String) -> Result<(), Error> {
    let Some(mut round) = DUE.get(ctx, figure)? else {
        return Ok(());
    };
    if let Some(id) = next(ctx, figure, round.after)? {
        judge_one(ctx, trigger(ctx, id)?)?;
        round.after = Some(id);
    }
    goes_on(ctx, figure, round)
}

pub(crate) fn refused(ctx: &ExecCtx, figure: &String, refused: RunRefused) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    ctx.sent_by(&scheduler)?;
    let Some(mut round) = DUE.get(ctx, figure)? else {
        return Ok(());
    };
    if let Some(id) = next(ctx, figure, round.after)? {
        let mut trigger = trigger(ctx, id)?;
        trigger.stuck = Some(refused.refusal.sentence);
        TRIGGERS.put(ctx, &id, &trigger);
        round.after = Some(id);
    }
    goes_on(ctx, figure, round)
}

/// What one judging changed of what is taken for crossed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Turned {
    pub crossed: Vec<Crossing>,
    /// Each with the first reading that said it is back.
    pub back: Vec<(String, u64)>,
}

fn judge_one(ctx: &ExecCtx, mut trigger: Trigger) -> Result<(), Error> {
    let weighed = weigh(ctx, &trigger.terms)?;
    let there: Vec<&String> = weighed.iter().map(|one| &one.thing).collect();
    trigger.absent = trigger.terms.absent_from(&there);
    JUDGED.remove(ctx, &(trigger.judged, trigger.id));
    trigger.judged = ctx.env().time;
    JUDGED.insert(ctx, &(trigger.judged, trigger.id));
    trigger.stuck = None;
    let turned = turned(ctx, &trigger, weighed)?;
    firing::turned(ctx, &mut trigger, turned)?;
    TRIGGERS.put(ctx, &trigger.id, &trigger);
    Ok(())
}

fn turned(ctx: &ExecCtx, trigger: &Trigger, weighed: Vec<Weighed>) -> Result<Turned, Error> {
    let of_it = WATCHED.scan(ctx, WATCHED.prefix_of(&trigger.id))?;
    let mut watched: BTreeMap<String, Watched> = of_it
        .into_iter()
        .map(|((_, thing), row)| (thing, row))
        .collect();
    let mut turned = Turned::default();
    for one in weighed {
        let row = watched.get(&one.thing).cloned().unwrap_or_default();
        let is_back = row.crossed && one.says == Says::Gone;
        if is_back {
            continue;
        }
        watched.remove(&one.thing);
        looked_at(ctx, trigger, row, one, &mut turned);
    }
    for (thing, gone) in watched {
        WATCHED.remove(ctx, &(trigger.id, thing.clone()));
        if gone.crossed {
            turned.back.push((thing, trigger.judged));
        }
    }
    Ok(turned)
}

/// Takes one more reading of a thing into account: as many in a row as the trigger asks for turn it, and
/// one that says otherwise begins the count anew.
fn looked_at(
    ctx: &ExecCtx,
    trigger: &Trigger,
    before: Watched,
    Weighed { thing, read, says }: Weighed,
    turned: &mut Turned,
) {
    let is_new = read > before.read;
    let says_nothing = matches!(says, Says::Unread | Says::Gone);
    if !is_new || says_nothing {
        return;
    }
    let key = (trigger.id, thing);
    let says_otherwise = matches!(says, Says::Beyond(_)) != before.crossed;
    let mut row = before.clone();
    if says_otherwise {
        row.read = read;
        row.otherwise += 1;
        if row.otherwise == 1 {
            row.since = read;
        }
    } else {
        row.otherwise = 0;
    }
    if row.otherwise >= trigger.terms.readings {
        row.crossed = !before.crossed;
        row.otherwise = 0;
        let (thing, since) = (key.1.clone(), row.since);
        match says {
            Says::Beyond(stood) => turned.crossed.push(Crossing {
                thing,
                since,
                stood,
                back: None,
            }),
            Says::Within | Says::Unread | Says::Gone => turned.back.push((thing, since)),
        }
    }
    if row == before {
        return;
    }
    let is_plainly_within = !row.crossed && row.otherwise == 0;
    match is_plainly_within {
        true => WATCHED.remove(ctx, &key),
        false => WATCHED.put(ctx, &key, &row),
    }
}

/// Lets go of what was watched for a trigger that ended.
pub(crate) fn let_go(ctx: &ExecCtx, trigger: TriggerId) -> Result<(), Error> {
    for (key, _) in WATCHED.scan(ctx, WATCHED.prefix_of(&trigger))? {
        WATCHED.remove(ctx, &key);
    }
    Ok(())
}
