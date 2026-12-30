//! One time a trigger was met: it opens with the first thing that crosses it and is over once the last is
//! back or the trigger ends. What crosses it again before anybody wrote down what it was opens the same
//! time again: nobody has said that its cause is gone, and one agent looks for it and not two. Whoever is
//! woken stays with it while the trigger can wake them, and it goes to the next once it cannot.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};

use crate::judging::Turned;
use crate::state::{BEGAN, CROSSED, FIRINGS, firing, trigger};
use crate::{
    Crossing, Firing, Found, Over, Trigger, TriggerId, accounts, saying, set, talked, telling,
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
    let holder = stays_with(ctx, trigger, &firing)?;
    if holder != firing.holder {
        firing.holder = holder;
        talked::changed(ctx, &firing);
    }
    for crossing in &crossed {
        crosses(ctx, &mut firing, crossing);
    }
    trigger.open = Some(firing.n);
    telling::crossed(ctx, trigger, &firing);
    hands(ctx, trigger, &mut firing, &crossed, was_over)?;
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

/// Who has it from now on: whoever had it, while the trigger can wake them.
fn stays_with(ctx: &QueryCtx, trigger: &Trigger, firing: &Firing) -> Result<AccountNumber, Error> {
    match accounts::first_woken(ctx, &[firing.holder], trigger.set.by)? {
        Some(holder) => Ok(holder),
        None => woken(ctx, trigger),
    }
}

/// Wakes whoever holds it, with all there is to know.
fn hands(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &mut Firing,
    crossed: &[Crossing],
    was_over: Option<Over>,
) -> Result<(), Error> {
    let said = saying::asked(ctx, trigger, firing, crossed, was_over)?;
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
    let next = stays_with(ctx, trigger, firing)?;
    if next != firing.holder {
        firing.holder = next;
        let still = still_crossed(ctx, firing)?;
        talked::changed(ctx, firing);
        return hands(ctx, trigger, firing, &still, None);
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
    FIRINGS.put(ctx, &(id, n), &firing);
    if firing.is_settled() && !was_settled {
        settled(ctx, &trigger, &firing);
    }
    Ok(())
}
