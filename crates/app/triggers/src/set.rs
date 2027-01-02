//! What people and agents do with a trigger: set one, set one in place of another, put it in a group, and
//! end one. One that stands goes on under the new id of a program it names.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use identity_role::AsksAccount as _;
use ownership_role::operates;
use subscriptions_trait::{Hears, seated, subscribe, unsubscribe};

use crate::figures::{self, are_of_the_same};
use crate::state::{
    ENDED, GROUPS, JUDGED, ON, QUESTIONS, STANDING, TRIGGERS, group_of, numbered, trigger,
};
use crate::{
    Ended, Filed, LONGEST_GROUP, Part, Question, Span, Stamp, Terms, Than, Trigger, TriggerId,
    WasSet, accounts, firing, judging, telling,
};

pub(crate) fn stamp(ctx: &ExecCtx) -> Result<Stamp, Error> {
    let env = ctx.env();
    Ok(Stamp {
        by: ctx.sender_account()?,
        height: env.height,
        time: env.time,
    })
}

/// Sets a trigger. It stays in the group of the one it stands in for, and where it says no question it
/// answers that one's.
pub(crate) fn set(
    ctx: &ExecCtx,
    terms: Terms,
    in_place_of: Option<TriggerId>,
    question: Option<Question>,
) -> Result<(), Error> {
    let at = stamp(ctx)?;
    may_stand(ctx, &terms, at.by)?;
    let absent = absent(ctx, &terms)?;
    let before = in_place_of.map(|before| standing(ctx, before));
    let before = before.transpose()?;
    if let Some(before) = &before {
        may_end(ctx, before)?;
    }
    let question = match (question, in_place_of) {
        (None, Some(before)) => QUESTIONS.get(ctx, &before)?,
        (question, _) => question,
    };
    let filed = in_place_of.map(|before| GROUPS.get(ctx, &before));
    let filed = filed.transpose()?.flatten();
    let id = numbered(ctx)?;
    if let Some(question) = question {
        QUESTIONS.put(ctx, &id, &question);
    }
    if let Some(filed) = filed {
        GROUPS.put(ctx, &id, &filed);
    }
    let trigger = Trigger {
        id,
        terms,
        set: at,
        in_place_of,
        ended: None,
        judged: at.time,
        stuck: None,
        absent: absent.clone(),
        firings: 0,
        open: None,
    };
    stands_on(ctx, &trigger)?;
    TRIGGERS.put(ctx, &id, &trigger);
    STANDING.insert(ctx, &id);
    JUDGED.insert(ctx, &(trigger.judged, id));
    telling::set(ctx, &trigger);
    if let Some(before) = before {
        ends(ctx, before, at, Some(id))?;
    }
    let trigger = id;
    ctx.set_return_data(abi::encode(&WasSet { trigger, absent }));
    Ok(())
}

/// The figure whose readings it is judged by.
fn judged_on(trigger: &Trigger) -> Option<String> {
    let first = trigger.terms.when.first();
    first.map(|part| figures::read_for(&part.figure))
}

fn is_heard(ctx: &QueryCtx, figure: &String) -> Result<bool, Error> {
    let first = ON.prefix_of(figure).limit(1);
    Ok(!ON.scan(ctx, first)?.is_empty())
}

fn hear(ctx: &ExecCtx, figure: &String) -> Result<(), Error> {
    if is_heard(ctx, figure)? {
        return Ok(());
    }
    if seated(ctx).is_none() {
        return Err(wrong_state(
            "no program fills the subscriptions role, so nothing would tell that a figure was read",
        ));
    }
    if let Some(address) = figures::address(ctx, figure)? {
        subscribe(ctx, address, Hears::WhatAnyoneMayRead)?;
    }
    Ok(())
}

fn hear_no_more(ctx: &ExecCtx, figure: &String) -> Result<(), Error> {
    if is_heard(ctx, figure)? {
        return Ok(());
    }
    if let Some(address) = figures::address(ctx, figure)? {
        unsubscribe(ctx, address);
    }
    Ok(())
}

fn stands_on(ctx: &ExecCtx, trigger: &Trigger) -> Result<(), Error> {
    if let Some(figure) = judged_on(trigger) {
        hear(ctx, &figure)?;
        ON.insert(ctx, &(figure, trigger.id));
    }
    Ok(())
}

fn stops_on(ctx: &ExecCtx, trigger: &Trigger) -> Result<(), Error> {
    if let Some(figure) = judged_on(trigger) {
        ON.remove(ctx, &(figure.clone(), trigger.id));
        hear_no_more(ctx, &figure)?;
    }
    Ok(())
}

fn may_stand(ctx: &QueryCtx, terms: &Terms, set_by: AccountNumber) -> Result<(), Error> {
    if terms.words.trim().is_empty() {
        return Err(invalid(
            "a trigger with no words tells nobody what happened: say in words what it means once it is met",
        ));
    }
    let Some(first) = terms.when.first() else {
        return Err(invalid(
            "a trigger with nothing in when is never met: name a figure and what it is over or under",
        ));
    };
    if terms.readings == 0 {
        return Err(invalid(
            "readings is for how many readings in a row it has to be so: 1 takes the first that says so",
        ));
    }
    if terms.wake.is_empty() {
        return Err(invalid(
            "a trigger with nobody in wake would be met and nobody would hear: name who can mend it",
        ));
    }
    accounts::may_be_woken(ctx, &terms.wake, set_by)?;
    for part in &terms.when {
        may_be_read(part)?;
    }
    let of_the_first = figures::of(ctx, &first.figure)?;
    for other in terms.figures() {
        let of_this = figures::of(ctx, other)?;
        if !are_of_the_same(&of_the_first, &of_this) {
            return Err(invalid(format!(
                "`{}` and `{other}` are figures of different things, so nothing is ever both: set a trigger on each, or make a figure of the same things with metrics define",
                first.figure
            )));
        }
    }
    Ok(())
}

fn may_be_read(part: &Part) -> Result<(), Error> {
    let is_of_a_reading =
        part.span == Span::Reading && matches!(part.is.than(), Than::WeekBefore(_));
    match is_of_a_reading {
        true => Err(invalid(format!(
            "a single reading of `{}` has none a week before it to be held against: take span hour or day",
            part.figure
        ))),
        false => Ok(()),
    }
}

fn absent(ctx: &QueryCtx, terms: &Terms) -> Result<Vec<String>, Error> {
    let first = terms.when.first().filter(|_| !terms.things.is_empty());
    let Some(first) = first else {
        return Ok(Vec::new());
    };
    let standings = match figures::has_come(ctx, &first.figure)? {
        true => figures::standings(ctx, &first.figure, &terms.things)?,
        false => Vec::new(),
    };
    let there: Vec<&String> = standings.iter().map(|one| &one.series.thing).collect();
    Ok(terms.absent_from(&there))
}

fn standing(ctx: &QueryCtx, id: TriggerId) -> Result<Trigger, Error> {
    let trigger = trigger(ctx, id)?;
    match trigger.ended {
        None => Ok(trigger),
        Some(ended) => Err(wrong_state(match ended.replaced_by {
            Some(by) => format!("trigger {id} ended already: trigger {by} stands in its place"),
            None => format!("trigger {id} ended already"),
        })),
    }
}

fn may_end(ctx: &ExecCtx, trigger: &Trigger) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let is_its_own = trigger.set.by == by || trigger.terms.wake.contains(&by);
    if is_its_own || operates(ctx, by)? {
        return Ok(());
    }
    Err(unauthorized(format!(
        "trigger {} is ended by whoever set it, those it wakes and the network's owners. {}",
        trigger.id,
        ctx.ask_account_to_sign(trigger.set.by, "this op")?
    )))
}

pub(crate) fn end(ctx: &ExecCtx, id: TriggerId) -> Result<(), Error> {
    let trigger = standing(ctx, id)?;
    may_end(ctx, &trigger)?;
    ends(ctx, trigger, stamp(ctx)?, None)
}

/// The name of a group as it is kept.
fn named(group: &str) -> Result<String, Error> {
    let group = group.trim();
    let breaks_line = |c: char| c.is_control() | matches!(c, '\u{2028}' | '\u{2029}');
    let is_one_line =
        !group.is_empty() & !group.contains(breaks_line) & (group.chars().count() <= LONGEST_GROUP);
    match is_one_line {
        true => Ok(group.to_owned()),
        false => Err(invalid(format!(
            "the name of a group is one line of 1 to {LONGEST_GROUP} letters: send group null to take triggers out of theirs"
        ))),
    }
}

/// Files triggers in a group, or in none. One that is there already stays as it was filed, so that it goes
/// on saying where it came from.
pub(crate) fn group(
    ctx: &ExecCtx,
    triggers: &[TriggerId],
    group: Option<String>,
) -> Result<(), Error> {
    let at = stamp(ctx)?;
    let group = group.as_deref().map(named).transpose()?;
    for id in triggers {
        trigger(ctx, *id)?;
        let before = group_of(ctx, *id)?;
        if before == group {
            continue;
        }
        let group = group.clone();
        GROUPS.put(ctx, id, &Filed { group, before, at });
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    for id in STANDING.scan(ctx, STANDING.prefix_of(&()))? {
        let before = trigger(ctx, id)?;
        let mut now = before.clone();
        figures::follow(ctx, &mut now.terms, from, to);
        if now == before {
            continue;
        }
        if judged_on(&now) != judged_on(&before) {
            stops_on(ctx, &before)?;
            stands_on(ctx, &now)?;
        }
        TRIGGERS.put(ctx, &id, &now);
    }
    Ok(())
}

fn ends(
    ctx: &ExecCtx,
    mut trigger: Trigger,
    at: Stamp,
    replaced_by: Option<TriggerId>,
) -> Result<(), Error> {
    let id = trigger.id;
    trigger.ended = Some(Ended { at, replaced_by });
    trigger.stuck = None;
    stops_on(ctx, &trigger)?;
    STANDING.remove(ctx, &id);
    JUDGED.remove(ctx, &(trigger.judged, id));
    ENDED.insert(ctx, &id);
    judging::let_go(ctx, id)?;
    firing::ends(ctx, &mut trigger, at.time)?;
    TRIGGERS.put(ctx, &id, &trigger);
    telling::ended(ctx, &trigger, at);
    Ok(())
}
