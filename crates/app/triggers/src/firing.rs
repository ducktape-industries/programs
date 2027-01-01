//! One time a trigger was met: it opens with the first thing that crosses it and is over once the last is
//! back or the trigger ends. What crosses it again before anybody wrote down what it was opens the same
//! time again. At each judging, pass it on if whoever has it cannot be woken or has not answered.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};

use crate::judging::Turned;
use crate::state::{BEGAN, CROSSED, FIRINGS, firing, trigger};
use crate::{
    Crossing, Firing, Found, Over, Trigger, TriggerId, accounts, answer, saying, set, talked,
    telling,
};

pub(crate) fn turned(ctx: &ExecCtx, trigger: &mut Trigger, turned: Turned) -> Result<(), Error> {
    let Some(n) = trigger.open else {
        return match turned.crossed.is_empty() {
            true => Ok(()),
            false => opens(ctx, trigger, turned.crossed),
        };
    };
    let mut firing = firing(ctx, trigger.id, n)?;
    let as_it_was = firing.clone();
    for (thing, time) in turned.back {
        is_back(ctx, &mut firing, thing, time)?;
    }
    for crossing in &turned.crossed {
        crosses(ctx, &mut firing, crossing);
    }
    if firing.still == 0 {
        let time = ctx.env().time;
        over(ctx, trigger, &mut firing, Over::Back { time });
    } else {
        goes_on(ctx, trigger, &mut firing, turned.crossed)?;
    }
    if firing != as_it_was {
        FIRINGS.put(ctx, &(trigger.id, n), &firing);
    }
    Ok(())
}

fn key(firing: &Firing, thing: &str) -> (TriggerId, u64, String) {
    (firing.trigger, firing.n, thing.to_owned())
}

fn crosses(ctx: &ExecCtx, firing: &mut Firing, crossing: &Crossing) {
    let key = key(firing, &crossing.thing);
    if !CROSSED.has(ctx, &key) {
        firing.crossed += 1;
    }
    firing.still += 1;
    CROSSED.put(ctx, &key, crossing);
}

fn is_back(ctx: &ExecCtx, firing: &mut Firing, thing: String, time: u64) -> Result<(), Error> {
    let key = key(firing, &thing);
    if let Some(mut crossing) = CROSSED.get(ctx, &key)? {
        crossing.back = Some(time);
        CROSSED.put(ctx, &key, &crossing);
        firing.still = firing.still.saturating_sub(1);
    }
    Ok(())
}

fn opens(ctx: &ExecCtx, trigger: &mut Trigger, crossed: Vec<Crossing>) -> Result<(), Error> {
    let mut firing = match unsettled(ctx, trigger)? {
        Some(firing) => firing,
        None => begins(ctx, trigger, &crossed)?,
    };
    let was_over = firing.over.take();
    let turn = match was_over {
        Some(_) => offer(ctx, trigger, &mut firing)?,
        None => Turn::Same,
    };
    for crossing in &crossed {
        crosses(ctx, &mut firing, crossing);
    }
    trigger.open = Some(firing.n);
    telling::crossed(ctx, trigger, &firing);
    hands(ctx, trigger, &mut firing, &crossed, was_over, turn)?;
    FIRINGS.put(ctx, &(trigger.id, firing.n), &firing);
    Ok(())
}

/// The last time it was met, where nobody has written down yet what that was.
fn unsettled(ctx: &QueryCtx, trigger: &Trigger) -> Result<Option<Firing>, Error> {
    let last = FIRINGS.get(ctx, &(trigger.id, trigger.firings))?;
    Ok(last.filter(|last| !last.is_settled()))
}

fn begins(ctx: &ExecCtx, trigger: &mut Trigger, crossed: &[Crossing]) -> Result<Firing, Error> {
    let since = saying::first_of(crossed).unwrap_or(ctx.env().time);
    let n = trigger.firings + 1;
    trigger.firings = n;
    BEGAN.insert(ctx, &(since, trigger.id, n));
    Ok(Firing {
        trigger: trigger.id,
        n,
        since,
        crossed: 0,
        still: 0,
        holder: woken(ctx, trigger)?,
        over: None,
        found: None,
        said: 0,
    })
}

fn woken(ctx: &QueryCtx, trigger: &Trigger) -> Result<AccountNumber, Error> {
    let set_by = trigger.set.by;
    let first = accounts::first_woken(ctx, &trigger.terms.wake, set_by)?;
    Ok(first.unwrap_or(set_by))
}

enum Turn {
    Same,
    Unavailable,
    Silent(AccountNumber),
}

fn offer(ctx: &ExecCtx, trigger: &Trigger, firing: &mut Firing) -> Result<Turn, Error> {
    let holder = firing.holder;
    let awake = accounts::first_woken(ctx, &[holder], trigger.set.by)?;
    let (next, turn) = match awake {
        Some(_) => {
            let Some(next) = answer::passes(ctx, trigger, firing)? else {
                return Ok(Turn::Same);
            };
            (next, Turn::Silent(holder))
        }
        None => {
            let next = match answer::available(ctx, trigger, firing)? {
                Some(next) => next,
                None => woken(ctx, trigger)?,
            };
            (next, Turn::Unavailable)
        }
    };
    if next == holder {
        return Ok(Turn::Same);
    }
    firing.holder = next;
    talked::changed(ctx, firing);
    Ok(turn)
}

/// Wakes whoever holds it, with all there is to know.
fn hands(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &mut Firing,
    crossed: &[Crossing],
    was_over: Option<Over>,
    turn: Turn,
) -> Result<(), Error> {
    let next = answer::ask(ctx, trigger, firing)?;
    let silent = match turn {
        Turn::Silent(previous) => Some(previous),
        Turn::Same | Turn::Unavailable => None,
    };
    let said = saying::asked(ctx, trigger, firing, crossed, was_over, silent, next)?;
    talked::asks(ctx, trigger, firing, said);
    talked::is_with(ctx, trigger, firing, Some(firing.holder));
    Ok(())
}

fn goes_on(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &mut Firing,
    crossed: Vec<Crossing>,
) -> Result<(), Error> {
    let turn = offer(ctx, trigger, firing)?;
    if !matches!(turn, Turn::Same) {
        let still = still_crossed(ctx, firing)?;
        return hands(ctx, trigger, firing, &still, None, turn);
    }
    if !crossed.is_empty() {
        let said = saying::more(ctx, trigger, &crossed)?;
        talked::tells(ctx, trigger, firing, said);
    }
    Ok(())
}

fn still_crossed(ctx: &QueryCtx, firing: &Firing) -> Result<Vec<Crossing>, Error> {
    let of_it = CROSSED.prefix_of(&(firing.trigger, firing.n));
    let crossed = CROSSED.scan(ctx, of_it)?.into_iter();
    let still = crossed.filter(|(_, crossing)| crossing.back.is_none());
    Ok(still.map(|(_, crossing)| crossing).collect())
}

/// It is over. Whoever has it is asked once what it was, unless that is written down already.
fn over(ctx: &ExecCtx, trigger: &mut Trigger, firing: &mut Firing, how: Over) {
    firing.over = Some(how);
    trigger.open = None;
    telling::over(ctx, trigger, firing, how);
    if firing.is_settled() {
        settled(ctx, trigger, firing);
        return;
    }
    let said = saying::over(ctx, firing, how);
    talked::tells(ctx, trigger, firing, said);
}

fn settled(ctx: &ExecCtx, trigger: &Trigger, firing: &Firing) {
    talked::is_with(ctx, trigger, firing, None);
    talked::changed(ctx, firing);
}

/// The trigger itself ended.
pub(crate) fn ends(ctx: &ExecCtx, trigger: &mut Trigger, time: u64) -> Result<(), Error> {
    crate::state::ASKED.remove(ctx, &(trigger.id, trigger.firings));
    let Some(n) = trigger.open else {
        return Ok(());
    };
    let mut firing = firing(ctx, trigger.id, n)?;
    over(ctx, trigger, &mut firing, Over::Ended { time });
    FIRINGS.put(ctx, &(trigger.id, n), &firing);
    Ok(())
}

pub(crate) fn found(ctx: &ExecCtx, id: TriggerId, n: u64, what: String) -> Result<(), Error> {
    if what.trim().is_empty() {
        return Err(invalid(
            "what it was is told to whoever is woken the next time, so say it in what",
        ));
    }
    let trigger = trigger(ctx, id)?;
    let mut firing = firing(ctx, id, n)?;
    let was_settled = firing.is_settled();
    firing.found = Some(Found {
        what,
        at: set::stamp(ctx)?,
    });
    crate::state::ASKED.remove(ctx, &(id, n));
    FIRINGS.put(ctx, &(id, n), &firing);
    if firing.is_settled() && !was_settled {
        settled(ctx, &trigger, &firing);
    }
    Ok(())
}
