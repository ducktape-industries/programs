//! What whoever is woken is told: which things crossed which limits, who set them and why, how each went
//! until then, what went live around that time, what else is met now, and what was found before. How
//! long ago something was is said in place of when, since no reader's clock is known here.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};
use identity_role::{AsksAccount as _, CallsAccount as _};
use messaging_trait::{mentioned, parse_message};
use programs_role::{Came, Change, Open, Which, ask};

use crate::figures::{self, DAY, EVERY, Figure, HOUR, Of, Series, Unit};
use crate::state::{BEGAN, FIRINGS, TRIGGERS};
use crate::talked::Words;
use crate::{
    Crossing, Firing, Is, MILLION, Over, PageRequest, Part, Span, Stood, Terms, Than, Trigger,
    TriggerId, telling,
};

const WEEK: u64 = 7 * DAY;
/// As many things that crossed as one message names, and as it draws the course of.
const NAMED: usize = 10;
const DRAWN: usize = 3;
const EARLIER: usize = 5;
const EXCERPT_BYTES: usize = 256;
const LOOKED_AT: u64 = 20;
/// As many programs that went live as it reads, the last first.
const WENT_LIVE: u64 = 200;

type Figures = BTreeMap<String, Figure>;

fn figures(ctx: &QueryCtx, terms: &Terms) -> Result<Figures, Error> {
    let read = terms.figures().map(|id| {
        let mut figure = figures::figure(ctx, id)?;
        figure.title = quoted(ctx, &figure.title)?;
        Ok((id.clone(), figure))
    });
    read.collect()
}

/// What somebody wrote, with whom it mentions named in place of mentioned: said again it calls nobody.
fn quoted(ctx: &QueryCtx, text: &str) -> Result<String, Error> {
    let mut said = text.trim().to_owned();
    for account in mentioned(&parse_message(text)) {
        let called = ctx.called(account)?;
        said = said.replace(&format!("<@{account}>"), &called);
    }
    Ok(said)
}

/// A number of these with at most one decimal.
fn tenths(value: u64, one: u64) -> String {
    let tenths = (u128::from(value) * 10 + u128::from(one) / 2) / u128::from(one);
    match tenths % 10 {
        0 => (tenths / 10).to_string(),
        tenth => format!("{}.{tenth}", tenths / 10),
    }
}

fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        let is_apart = at > 0 && (digits.len() - at).is_multiple_of(3);
        if is_apart {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// Millionths as a share of a whole.
pub(crate) fn share(millionths: u64) -> String {
    format!("{}%", tenths(millionths, MILLION / 100))
}

/// The largest of these units there is at least one of, or the last.
fn in_units(value: u64, units: &[(u64, &str)]) -> String {
    let fits = units.iter().find(|(one, _)| value >= *one);
    let (one, unit) = fits.or(units.last()).copied().unwrap_or((1, ""));
    format!("{} {unit}", tenths(value, one))
}

fn amount(unit: Unit, value: u64) -> String {
    const MICROS: &[(u64, &str)] = &[
        (86_400_000_000, "d"),
        (3_600_000_000, "h"),
        (60_000_000, "min"),
        (1_000_000, "s"),
        (1_000, "ms"),
        (1, "µs"),
    ];
    const BYTES: &[(u64, &str)] = &[
        (1_000_000_000_000, "TB"),
        (1_000_000_000, "GB"),
        (1_000_000, "MB"),
        (1_000, "kB"),
        (1, "bytes"),
    ];
    match unit {
        Unit::Count => grouped(value),
        Unit::Millionths => share(value),
        Unit::Microseconds => in_units(value, MICROS),
        Unit::Bytes => in_units(value, BYTES),
    }
}

/// How long so many milliseconds are.
fn lasting(time: u64) -> String {
    let (count, unit) = match time {
        0..60_000 => return "less than a minute".to_owned(),
        60_000..3_600_000 => (time / 60_000, "minute"),
        3_600_000..86_400_000 => (time / 3_600_000, "hour"),
        _ => (time / DAY, "day"),
    };
    match count {
        1 => format!("1 {unit}"),
        count => format!("{count} {unit}s"),
    }
}

fn named(ctx: &QueryCtx, of: &Of, thing: &str) -> Result<String, Error> {
    let account = match of {
        Of::Accounts => thing.parse().ok(),
        _ => None,
    };
    match account {
        Some(account) => {
            let called = ctx.called(account)?;
            Ok(format!("{called} (account {account})"))
        }
        None => Ok(format!("`{thing}`")),
    }
}

/// What a value is of: which figure, of which thing, over what time.
fn value_of(ctx: &QueryCtx, part: &Part, figure: &Figure, thing: &str) -> Result<String, Error> {
    let of = match thing {
        "" => String::new(),
        thing => format!(" of {}", named(ctx, &figure.of, thing)?),
    };
    let span = match part.span {
        Span::Reading => "",
        Span::Hour => " over the last hour",
        Span::Day => " over the last day",
    };
    Ok(format!("{}{of}{span}", figure.title))
}

fn limit(figures: &Figures, part: &Part, stood: Stood) -> String {
    let side = match part.is {
        Is::Over(_) => "over",
        Is::Under(_) => "under",
    };
    let unit = |figure: &str| {
        figures
            .get(figure)
            .map_or(Unit::Count, |figure| figure.unit)
    };
    let limit = amount(unit(&part.figure), stood.limit);
    match part.is.than() {
        Than::Number(_) => format!("{side} {limit}"),
        Than::WeekBefore(millionths) => format!(
            "{side} {} of what it was a week before ({limit})",
            share(*millionths)
        ),
        Than::ShareOf { figure, millionths } => {
            let whole = figures.get(figure).map_or(figure, |whole| &whole.title);
            format!("{side} {} of {whole} ({limit})", share(*millionths))
        }
    }
}

/// What stands against which limits for one thing: a value held against two of them is said once.
fn crossed(
    ctx: &QueryCtx,
    terms: &Terms,
    figures: &Figures,
    crossing: &Crossing,
) -> Result<String, Error> {
    let mut said = String::new();
    let mut before: Option<&Part> = None;
    for (part, stood) in terms.when.iter().zip(&crossing.stood) {
        let limit = limit(figures, part, *stood);
        let is_the_same =
            before.is_some_and(|before| before.figure == part.figure && before.span == part.span);
        before = Some(part);
        if is_the_same {
            said.push_str(&format!(" and {limit}"));
            continue;
        }
        let Some(figure) = figures.get(&part.figure) else {
            continue;
        };
        let value = amount(figure.unit, stood.value);
        let of = value_of(ctx, part, figure, &crossing.thing)?;
        if !said.is_empty() {
            said.push_str("; ");
        }
        said.push_str(&format!("{of}: {value}, {limit}"));
    }
    Ok(said)
}

fn listed(items: impl IntoIterator<Item = String>) -> String {
    let lines = items.into_iter().map(|item| format!("- {item}"));
    lines.collect::<Vec<String>>().join("\n")
}

/// Each thing that crossed, the first few by name.
fn all_crossed(
    ctx: &QueryCtx,
    terms: &Terms,
    figures: &Figures,
    crossings: &[Crossing],
) -> Result<Vec<String>, Error> {
    let first = crossings.iter().take(NAMED);
    let first = first.map(|crossing| crossed(ctx, terms, figures, crossing));
    let mut said = first.collect::<Result<Vec<String>, Error>>()?;
    let left = crossings.len().saturating_sub(NAMED);
    if left > 0 {
        said.push(format!("and {left} more, which triggers crossings lists"));
    }
    Ok(said)
}

/// The first of them, and how many more there are.
fn at_a_glance(said: &[String], crossings: &[Crossing]) -> String {
    let first = said.first().cloned().unwrap_or_default();
    match crossings.len() {
        0 | 1 => first,
        many => format!("{first}, and {} more", many - 1),
    }
}

/// How the first few went until now, in steps of what the trigger looks at, and where hours are kept as long,
/// at the same time a week before.
fn course(
    ctx: &QueryCtx,
    terms: &Terms,
    figures: &Figures,
    crossings: &[Crossing],
) -> Result<Option<String>, Error> {
    let part = terms.when.first();
    let Some((part, figure)) = part.zip(part.and_then(|part| figures.get(&part.figure))) else {
        return Ok(None);
    };
    let (step, steps, each) = match part.span {
        Span::Reading => (EVERY, 24, "reading"),
        Span::Hour => (HOUR, 12, "hour"),
        Span::Day => (DAY, 8, "day"),
    };
    let now = ctx.env().time;
    let from = now.saturating_sub(step * steps);
    let series = crossings.iter().take(DRAWN).map(|crossing| Series {
        figure: part.figure.clone(),
        thing: crossing.thing.clone(),
    });
    let series: Vec<Series> = series.collect();
    let drawn = |values: &[Option<u64>]| {
        let values = values.iter().map(|value| match value {
            Some(value) => amount(figure.unit, *value),
            None => "not read".to_owned(),
        });
        values.collect::<Vec<String>>().join(" · ")
    };
    let went = figures::lines(ctx, series.clone(), (from, now), step)?;
    let before = match part.span {
        Span::Hour => {
            let a_week_before = (from.saturating_sub(WEEK), now.saturating_sub(WEEK));
            figures::lines(ctx, series, a_week_before, step)?
        }
        Span::Reading | Span::Day => Vec::new(),
    };
    let mut said = Vec::new();
    for (at, line) in went.iter().enumerate() {
        let mut one = drawn(&line.values);
        if !line.series.thing.is_empty() {
            let thing = named(ctx, &figure.of, &line.series.thing)?;
            one = format!("{thing}: {one}");
        }
        let before = before.get(at).map(|line| &line.values);
        let before = before.filter(|values| values.iter().any(Option::is_some));
        if let Some(values) = before {
            one.push_str(&format!("; a week before: {}", drawn(values)));
        }
        said.push(one);
    }
    Ok(Some(format!(
        "How {} went, each {each} up to now:\n{}",
        figure.title,
        listed(said)
    )))
}

/// The figures by the ids that metrics takes.
fn by_id(figures: &Figures) -> String {
    let ids = figures.iter();
    let ids = ids.map(|(id, figure)| format!("`{id}` ({})", figure.title));
    let ids: Vec<String> = ids.collect();
    format!("Metrics lines shows more of it, by id: {}.", ids.join(", "))
}

/// What went live from then on, each with when, the last first, and whether that is all of it.
fn landed(ctx: &QueryCtx, from: u64) -> Result<(Vec<(u64, Change)>, bool), Error> {
    let page = PageRequest::first(WENT_LIVE);
    let of = Which::Landed;
    let (_, landed) = ctx.ask_role(ask::Changes { of, page })?;
    let courses = landed.items.iter().filter_map(Open::read);
    let live = courses.filter_map(|course| match course.came {
        Came::Landed { time, .. } => Some((time, course.change)),
        _ => None,
    });
    let live: Vec<(u64, Change)> = live.collect();
    let reaches_back = live.iter().any(|(time, _)| *time < from);
    let is_all = reaches_back || landed.next.is_none();
    let since = live.into_iter().filter(|(time, _)| *time >= from);
    Ok((since.collect(), is_all))
}

/// How long before it crossed the cause may lie.
fn a_while(terms: &Terms) -> u64 {
    match terms.when.first().map(|part| part.span) {
        Some(Span::Day) => 2 * DAY,
        Some(Span::Reading | Span::Hour) | None => 3 * HOUR,
    }
}

fn beside_it(since: u64, time: u64) -> String {
    match since.checked_sub(time) {
        Some(before) => format!("{} before it crossed", lasting(before)),
        None => format!("{} after it crossed", lasting(time - since)),
    }
}

/// Which of its figures are read otherwise since then: what crossed may be the reading alone.
fn read_otherwise(
    ctx: &QueryCtx,
    terms: &Terms,
    figures: &Figures,
    since: u64,
) -> Result<Option<String>, Error> {
    let from = since.saturating_sub(a_while(terms));
    let mut said = Vec::new();
    for figure in figures.values() {
        let changed = figure.changed.filter(|changed| changed.at >= from);
        let Some(changed) = changed else {
            continue;
        };
        let by = match changed.by {
            Some(by) => ctx.called(by)?,
            None => "the program's own code".to_owned(),
        };
        let when = beside_it(since, changed.at);
        said.push(format!("{}, {when}, by {by}", figure.title));
    }
    Ok((!said.is_empty()).then(|| {
        format!(
            "How this is read was changed around then, so see first whether anything moved but the reading:\n{}",
            listed(said)
        )
    }))
}

/// What went live from a while before it crossed until now: each program once in the line of its time.
fn went_live(ctx: &QueryCtx, terms: &Terms, since: u64) -> Result<Option<String>, Error> {
    let a_while = a_while(terms);
    let from = since.saturating_sub(a_while);
    let (landed, is_all) = landed(ctx, from)?;
    let mut by_time: Vec<(String, Vec<String>)> = Vec::new();
    for (time, change) in landed {
        let when = beside_it(since, time);
        let program = format!("`{}`", change.lands().unwrap_or(change.program()));
        match by_time.last_mut().filter(|(at, _)| *at == when) {
            Some((_, programs)) if programs.contains(&program) => {}
            Some((_, programs)) => programs.push(program),
            None => by_time.push((when, vec![program])),
        }
    }
    let by_time = by_time.into_iter();
    let said = by_time.map(|(when, programs)| format!("{when}: {}", programs.join(", ")));
    let mut said: Vec<String> = said.collect();
    if !is_all {
        said.push("and more before that, which programs changes lists".to_owned());
    }
    Ok(match said.is_empty() {
        true => Some(format!(
            "No program changed in the {} before it crossed, nor since.",
            lasting(a_while)
        )),
        false => Some(format!(
            "What went live around then (programs changes says what each brought):\n{}",
            listed(said)
        )),
    })
}

/// What else is met now: two at once most often have one cause.
fn also_met(ctx: &QueryCtx, this: &Firing) -> Result<Option<String>, Error> {
    let newest = BEGAN.prefix_of(&()).reverse().limit(LOOKED_AT);
    let mut said = Vec::new();
    for (_, trigger, n) in BEGAN.scan(ctx, newest)? {
        let is_this = (trigger, n) == (this.trigger, this.n);
        let firing = FIRINGS.get(ctx, &(trigger, n))?;
        let is_met = firing.is_some_and(|firing| firing.over.is_none());
        let is_another = is_met && !is_this;
        if !is_another {
            continue;
        }
        if let Some(trigger) = TRIGGERS.get(ctx, &trigger)? {
            let words = quoted(ctx, &trigger.terms.words)?;
            let words = match telling::link(ctx, trigger.id, n) {
                Some(link) => format!("[{words}]({link})"),
                None => words,
            };
            let set_by = ctx.called(trigger.set.by)?;
            said.push(format!("{words}, a trigger {set_by} set"));
        }
    }
    Ok((!said.is_empty()).then(|| {
        format!(
            "Met as well now, maybe of the same cause:\n{}",
            listed(said)
        )
    }))
}

fn excerpt(mut text: String) -> String {
    let excess = text.len().saturating_sub(EXCERPT_BYTES);
    store::progress::cut(&mut text, excess);
    text
}

fn report(ctx: &QueryCtx, before: Firing) -> Result<String, Error> {
    let age = lasting(ctx.env().time.saturating_sub(before.since));
    let when = match telling::link(ctx, before.trigger, before.n) {
        Some(link) => format!("[{age} ago]({link})"),
        None => format!("{age} ago"),
    };
    let Some(found) = before.found else {
        return Ok(format!("{when}: nobody wrote down what it was."));
    };
    let who = excerpt(ctx.called(found.at.by)?).replace("<@", "< @");
    let line = excerpt(found.what).replace(['\r', '\n'], " ");
    let what = excerpt(quoted(ctx, &line)?.replace("<@", "< @"));
    Ok(format!("{when}, {who}: {what}"))
}

fn at_first_reading(trigger: &Trigger, since: u64) -> bool {
    since <= trigger.set.time + EVERY
}

fn met_from_the_start(ctx: &QueryCtx, trigger: &Trigger, last: &Firing) -> Result<bool, Error> {
    if trigger.in_place_of.is_none() {
        return Ok(false);
    }
    if last.n == 1 {
        return Ok(at_first_reading(trigger, last.since));
    }
    let first = FIRINGS.get(ctx, &(trigger.id, 1))?;
    Ok(first.is_some_and(|first| at_first_reading(trigger, first.since)))
}

fn before_this(
    ctx: &QueryCtx,
    id: TriggerId,
    number: u64,
    reports: &mut Vec<String>,
) -> Result<(), Error> {
    let room = EARLIER - reports.len();
    for n in (1..number).rev().take(room) {
        if let Some(before) = FIRINGS.get(ctx, &(id, n))? {
            reports.push(report(ctx, before)?);
        }
    }
    Ok(())
}

fn earlier(
    ctx: &QueryCtx,
    trigger: &Trigger,
    firing: &Firing,
) -> Result<(u64, Option<String>), Error> {
    let mut reports = Vec::new();
    before_this(ctx, trigger.id, firing.n, &mut reports)?;
    let mut times = firing.n;
    let mut previous = trigger.in_place_of;
    let mut at_start = met_from_the_start(ctx, trigger, firing)?;
    for _ in 0..LOOKED_AT {
        let Some(id) = previous else { break };
        let Some(before) = TRIGGERS.get(ctx, &id)? else {
            break;
        };
        previous = before.in_place_of;
        if before.firings == 0 {
            at_start &= before.judged == before.set.time;
            continue;
        }
        let Some(last) = FIRINGS.get(ctx, &(id, before.firings))? else {
            previous = Some(id);
            break;
        };
        let same = at_start && matches!(last.over, Some(Over::Ended { .. }));
        times += before.firings - u64::from(same);
        at_start = met_from_the_start(ctx, &before, &last)?;
        if reports.len() < EARLIER {
            let lead = if same {
                "Same occurrence, before the trigger was changed: "
            } else {
                ""
            };
            reports.push(format!("{lead}{}", report(ctx, last)?));
            before_this(ctx, id, before.firings, &mut reports)?;
        }
    }
    if reports.is_empty() {
        return Ok((times, None));
    }
    let at_least = if previous.is_some() { "at least " } else { "" };
    let count = match times {
        1 => format!("This counts as {at_least}one occurrence."),
        _ => format!("This has happened {at_least}{times} times, including this one."),
    };
    let history = format!("{count} Earlier alerts, newest first:\n{}", listed(reports));
    Ok((times, Some(history)))
}

/// It had been over, and crosses again before anybody wrote down what it was.
fn again(was_over: Option<Over>, since: u64) -> Option<String> {
    match was_over? {
        Over::Back { time } => Some(format!(
            "It was back for {}, and nobody had written down what it was, so this is the same time still.",
            lasting(since.saturating_sub(time))
        )),
        Over::Ended { .. } => None,
    }
}

/// Where it was so at the first reading after it was set, nothing says since when.
fn from_the_start(trigger: &Trigger, since: u64) -> Option<String> {
    at_first_reading(trigger, since).then(|| {
        "The trigger was set just before that, so it may have been so for longer, and what went live may have come after it began.".to_owned()
    })
}

fn set_by(ctx: &QueryCtx, trigger: &Trigger, firing: &Firing) -> Result<String, Error> {
    let who = match trigger.set.by == firing.holder {
        true => "You".to_owned(),
        false => ctx.called(trigger.set.by)?,
    };
    let why = quoted(ctx, &trigger.terms.why)?;
    Ok(match why.is_empty() {
        true => format!("{who} set this trigger."),
        false => format!("{who} set this trigger: {why}"),
    })
}

/// The op that writes down what it was, ready to be sent.
fn to_write_down(ctx: &QueryCtx, firing: &Firing) -> String {
    format!(
        "`{}` `{{\"found\": {{\"trigger\": {}, \"firing\": {}, \"what\": \"…\"}}}}`",
        ctx.env().program,
        firing.trigger,
        firing.n
    )
}

fn what_now(ctx: &QueryCtx, firing: &Firing, times: u64) -> Result<String, Error> {
    let first = if times >= 3 {
        "What do these cases have in common? Find the cause of this one and fix any shared cause. If that is too much to do now, open a separate task for it. Record the fix or the task when you write down what you found. "
    } else {
        "Find what causes this and mend that. "
    };
    if !ctx.is_an_agent(firing.holder)? {
        return Ok(format!(
            "{first}You are told here once it is back. Write down what you find on its page for the next person."
        ));
    }
    Ok(format!(
        "{first}Do unasked what your own account may, what can be undone and what costs nothing more; ask once for the rest, of whoever decides it, with the cause and what you recommend. You are told here once it is back, and again if it crosses before what it was is written down. Write that down when nothing is left for you to do about it, as the last thing here, for whoever is woken the next time: {}",
        to_write_down(ctx, firing)
    ))
}

/// What only helps to see to it: where it cannot be read, whoever is woken is woken without it.
fn if_it_reads(helps: Result<Option<String>, Error>) -> Option<String> {
    helps.unwrap_or_default()
}

/// The first reading that said so of any of them.
pub(crate) fn first_of(crossed: &[Crossing]) -> Option<u64> {
    crossed.iter().map(|crossing| crossing.since).min()
}

/// Everything there is to know as somebody is woken.
pub(crate) fn asked(
    ctx: &QueryCtx,
    trigger: &Trigger,
    firing: &Firing,
    crossings: &[Crossing],
    was_over: Option<Over>,
    silent: Option<crate::AccountNumber>,
    next: Option<crate::AccountNumber>,
) -> Result<Words, Error> {
    let terms = &trigger.terms;
    let figures = figures(ctx, terms)?;
    let crossed = all_crossed(ctx, terms, &figures, crossings)?;
    let since = first_of(crossings).unwrap_or(firing.since);
    let opening = format!(
        "{}\n\nFor {} now:\n{}",
        quoted(ctx, &terms.words)?,
        lasting(ctx.env().time.saturating_sub(since)),
        listed(crossed.iter().cloned())
    );
    let (times, history) = earlier(ctx, trigger, firing)?;
    let passed = silent
        .map(|who| ctx.called(who))
        .transpose()?
        .map(|name| name.replace("<@", "< @"));
    let taking = match next {
        Some(who) => format!(
            "Reply here to keep this alarm. If it still stands after {} without a reply or work here, {} is next.",
            lasting(crate::answer::TIME_TO_ANSWER),
            ctx.called(who)?.replace("<@", "< @")
        ),
        None => "Reply here so others know you have taken this alarm.".to_owned(),
    };
    let paragraphs = [
        Some(opening),
        passed.map(|who| format!("{who} did not answer here, so this alarm has come to you.")),
        Some(taking),
        again(was_over, since),
        from_the_start(trigger, since),
        Some(set_by(ctx, trigger, firing)?),
        if_it_reads(course(ctx, terms, &figures, crossings)),
        Some(by_id(&figures)),
        if_it_reads(read_otherwise(ctx, terms, &figures, since)),
        if_it_reads(went_live(ctx, terms, since)),
        if_it_reads(also_met(ctx, firing)),
        history,
        Some(what_now(ctx, firing, times)?),
    ];
    let paragraphs: Vec<String> = paragraphs.into_iter().flatten().collect();
    Ok(Words {
        glance: at_a_glance(&crossed, crossings),
        whole: paragraphs.join("\n\n"),
    })
}

/// More things crossed it while it is met.
pub(crate) fn more(
    ctx: &QueryCtx,
    trigger: &Trigger,
    crossings: &[Crossing],
) -> Result<Words, Error> {
    let figures = figures(ctx, &trigger.terms)?;
    let crossed = all_crossed(ctx, &trigger.terms, &figures, crossings)?;
    Ok(Words {
        glance: at_a_glance(&crossed, crossings),
        whole: format!(
            "More has crossed it since:\n{}",
            listed(crossed.iter().cloned())
        ),
    })
}

/// It is over, and what it was is not written down yet.
pub(crate) fn over(ctx: &QueryCtx, firing: &Firing, how: Over) -> Words {
    let glance = match how {
        Over::Back { time } => {
            let lasted = lasting(time.saturating_sub(firing.since));
            format!("Everything is back, {lasted} after it first crossed")
        }
        Over::Ended { .. } => "The trigger was ended, so this is over".to_owned(),
    };
    let whole = format!(
        "{glance}. If you were still at it, finish what keeps it from coming again. Then write down what it was, or that you could not find it: {}",
        to_write_down(ctx, firing)
    );
    Words { glance, whole }
}

#[cfg(test)]
mod tests {
    use metrics_contract::MINUTE;

    use super::*;

    #[test]
    fn an_amount_reads_in_its_unit() {
        assert_eq!(amount(Unit::Count, 41_203), "41,203");
        assert_eq!(amount(Unit::Count, 203), "203");
        assert_eq!(amount(Unit::Millionths, 126_000), "12.6%");
        assert_eq!(amount(Unit::Microseconds, 1_250_000), "1.3 s");
        assert_eq!(amount(Unit::Microseconds, 640), "640 µs");
        assert_eq!(amount(Unit::Microseconds, 0), "0 µs");
        assert_eq!(amount(Unit::Bytes, 18_400_000_000), "18.4 GB");
        assert_eq!(share(2 * MILLION), "200%");
    }

    #[test]
    fn a_time_is_as_long_as_it_is_said() {
        assert_eq!(lasting(59_999), "less than a minute");
        assert_eq!(lasting(60_000), "1 minute");
        assert_eq!(lasting(35 * MINUTE), "35 minutes");
        assert_eq!(lasting(17 * DAY), "17 days");
    }
}
