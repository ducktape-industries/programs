//! What the readings say of each thing a trigger is about: that it is beyond the limits, that it is
//! within them, nothing, where one of the values was not read, or that it is gone. A figure whose things are held against
//! another's is asked first, and the other only for those that are still in question. Where one of its
//! figures ended or is not read now, nothing is said of any.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};

use crate::figures::{self, DAY, Standing};
use crate::{Is, MILLION, Part, Span, Stood, Terms, Than};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Says {
    Beyond(Vec<Stood>),
    Within,
    Unread,
    /// Nothing came of it for a day, though metrics lists it still.
    Gone,
}

impl Says {
    fn is_settled(&self) -> bool {
        matches!(self, Says::Within | Says::Gone)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Weighed {
    pub thing: String,
    /// When it was read last.
    pub read: u64,
    pub says: Says,
}

type OfThings = BTreeMap<String, Standing>;

/// The figures a trigger reads, each asked once.
struct Read<'c> {
    ctx: &'c QueryCtx,
    figures: BTreeMap<String, OfThings>,
}

impl Read<'_> {
    fn figure(&mut self, figure: &str, things: &[String]) -> Result<&OfThings, Error> {
        if !self.figures.contains_key(figure) {
            let standings = figures::standings(self.ctx, figure, things)?.into_iter();
            let of_things = standings.map(|standing| (standing.series.thing.clone(), standing));
            self.figures.insert(figure.to_owned(), of_things.collect());
        }
        Ok(&self.figures[figure])
    }
}

fn over(standing: &Standing, span: Span) -> Option<u64> {
    match span {
        Span::Reading => standing.newest,
        Span::Hour => standing.hour,
        Span::Day => standing.day,
    }
}

fn a_week_before(standing: &Standing, span: Span) -> Option<u64> {
    match span {
        Span::Reading => None,
        Span::Hour => standing.hour_a_week_before,
        Span::Day => standing.day_a_week_before,
    }
}

/// What a value is held against, and how many millionths of it.
#[derive(Clone, Copy, Debug)]
struct Limit {
    of: u64,
    millionths: u64,
}

impl Limit {
    fn in_millionths(self) -> u128 {
        u128::from(self.of) * u128::from(self.millionths)
    }

    fn whole(self) -> u64 {
        let whole = self.in_millionths() / u128::from(MILLION);
        u64::try_from(whole).unwrap_or(u64::MAX)
    }
}

fn is_beyond(is: &Is, value: u64, limit: Limit) -> bool {
    let value = u128::from(value) * u128::from(MILLION);
    match is {
        Is::Over(_) => value > limit.in_millionths(),
        Is::Under(_) => value < limit.in_millionths(),
    }
}

/// What a part of a trigger comes to for one thing; none where a value was not read.
fn stood(
    read: &mut Read,
    part: &Part,
    thing: &str,
    asked: &[String],
) -> Result<Option<(bool, Stood)>, Error> {
    let Some(standing) = read.figure(&part.figure, asked)?.get(thing).cloned() else {
        return Ok(None);
    };
    let limit = match part.is.than() {
        Than::Number(number) => Some(Limit {
            of: *number,
            millionths: MILLION,
        }),
        Than::WeekBefore(millionths) => a_week_before(&standing, part.span).map(|of| Limit {
            of,
            millionths: *millionths,
        }),
        Than::ShareOf { figure, millionths } => {
            let whole = read.figure(figure, asked)?.get(thing);
            let whole = whole.and_then(|whole| over(whole, part.span));
            whole.map(|of| Limit {
                of,
                millionths: *millionths,
            })
        }
    };
    let (Some(value), Some(limit)) = (over(&standing, part.span), limit) else {
        return Ok(None);
    };
    let stood = Stood {
        value,
        limit: limit.whole(),
    };
    Ok(Some((is_beyond(&part.is, value, limit), stood)))
}

/// Whether nothing came of a thing for a day up to `now`: it was not read, or read with no value. What
/// it was over an hour or a day is up to its last reading, so the values of one that is read no more stay.
fn is_gone(standing: &Standing, now: u64) -> bool {
    let is_read = now < standing.read.saturating_add(DAY);
    let spans = [standing.newest, standing.hour, standing.day];
    let has_a_value = spans.iter().any(Option::is_some);
    !(is_read && has_a_value)
}

/// Every thing there is that the trigger is about, and what the newest reading says of it.
pub(crate) fn weigh(ctx: &QueryCtx, terms: &Terms) -> Result<Vec<Weighed>, Error> {
    let Some(first) = terms.when.first() else {
        return Ok(Vec::new());
    };
    figures::are_read(ctx, terms)?;
    let mut read = Read {
        ctx,
        figures: BTreeMap::new(),
    };
    let of_things = read.figure(&first.figure, &terms.things)?.values();
    let about = of_things.filter(|standing| terms.is_about(&standing.series.thing));
    let now = ctx.env().time;
    let mut weighed: Vec<Weighed> = about
        .map(|standing| Weighed {
            thing: standing.series.thing.clone(),
            read: standing.read,
            says: match is_gone(standing, now) {
                true => Says::Gone,
                false => Says::Beyond(Vec::new()),
            },
        })
        .collect();
    for part in &terms.when {
        let in_question = weighed.iter().filter(|one| !one.says.is_settled());
        let asked: Vec<String> = in_question.map(|one| one.thing.clone()).collect();
        if asked.is_empty() {
            break;
        }
        for one in weighed.iter_mut().filter(|one| !one.says.is_settled()) {
            match stood(&mut read, part, &one.thing, &asked)? {
                Some((false, _)) => one.says = Says::Within,
                Some((true, stood)) => {
                    if let Says::Beyond(all) = &mut one.says {
                        all.push(stood);
                    }
                }
                None => one.says = Says::Unread,
            }
        }
    }
    Ok(weighed)
}

#[test]
fn a_thing_is_gone_a_day_after_its_last_value_whatever_that_was() {
    let read = 2 * DAY;
    let full = Standing {
        series: figures::Series {
            figure: "disk-free".into(),
            thing: "ab12".into(),
        },
        read,
        newest: Some(9),
        hour: Some(9),
        hour_a_week_before: None,
        day: Some(9),
        day_a_week_before: None,
    };
    assert!(!is_gone(&full, read + DAY - 1));
    assert!(is_gone(&full, read + DAY), "its computer went off");
    let quiet = Standing {
        newest: None,
        hour: None,
        ..full
    };
    assert!(!is_gone(&quiet, read), "something came within the day");
    let ended = Standing { day: None, ..quiet };
    assert!(is_gone(&ended, read), "it is read, and nothing comes");
}
