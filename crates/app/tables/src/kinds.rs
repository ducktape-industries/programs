//! Kinds of column that somebody made here, which a column of any table takes. None is ever changed: a
//! column keeps a copy of its own, and one that is mended is made anew.
use abi::open::{Later, Open};
use program::{Error, ExecCtx, QueryCtx, invalid, not_found};
use store::{PageRequest, PageRows};

use crate::made::Rules;
use crate::pick::Names;
use crate::shape::kind_kept;
use crate::sheet::Rulebook;
use crate::state::*;
use crate::{Column, Kind, KindMade, Made, Offered};

/// What the cells of one can be kept as: a value that says all it is by itself, and leans on no choices,
/// no account and no other cell.
fn kept_as(kind: Kind) -> Result<Kind, Error> {
    let no_columns = Names {
        columns: &[],
        gone: &[],
    };
    match kind {
        Kind::Text
        | Kind::Number { .. }
        | Kind::Percent { .. }
        | Kind::Money { .. }
        | Kind::Date { .. }
        | Kind::Time
        | Kind::YesNo
        | Kind::Link => kind_kept(no_columns, kind),
        Kind::Choice | Kind::Person | Kind::File | Kind::Calculates { .. } | Kind::Made(_) => {
            Err(invalid(
                "a kind is kept as text, number, percent, money, date, time, yes_no or link: what its rules read is the one value of a cell",
            ))
        }
    }
}

/// Refuses a value that the kind has in its list and would not take or show itself.
fn takes_its_offers(made: &Made) -> Result<(), Error> {
    let column = Column {
        kind: made.kind.clone(),
        made: Later(Some(Open::of(made))),
        ..Column::default()
    };
    let rulebook = Rulebook::of([&column]);
    for Offered { value, .. } in &made.offers {
        let cell = rulebook.read(&column, value, None);
        let shows_nothing = made.shows.is_some() & rulebook.shown(&column, &cell).is_none();
        if rulebook.is_unread(&column, &cell) {
            return Err(invalid(format!(
                "the kind offers {value}, and by its own rule it does not take it"
            )));
        }
        if shows_nothing {
            return Err(invalid(format!(
                "the kind offers {value}, and for it shows comes to nothing"
            )));
        }
    }
    Ok(())
}

pub(crate) fn make(ctx: &ExecCtx, asked: Made) -> Result<KindMade, Error> {
    let name = asked.name.trim().to_owned();
    if name.is_empty() {
        return Err(invalid("people pick a kind by its name, so it needs one"));
    }
    let is_odd = |letter: char| !matches!(letter, 'a'..='z' | '0'..='9' | '-');
    let icon = asked.icon.as_deref().unwrap_or_default();
    if icon.contains(is_odd) {
        return Err(invalid(format!(
            "the icon {icon} is none of Lucide's, whose names are small letters, digits and dashes, like circle-check"
        )));
    }
    let kind = LAST_KIND.get(ctx)?.unwrap_or(0) + 1;
    let made = Made {
        number: kind,
        name,
        kind: kept_as(asked.kind)?,
        by: ctx.sender_account()?,
        at: ctx.env().time,
        ..asked
    };
    Rules::read(&made).map_err(invalid)?;
    takes_its_offers(&made)?;
    LAST_KIND.put(ctx, &kind);
    KINDS.put(ctx, &kind, &made);
    OFFERED.insert(ctx, &newest_first(kind));
    Ok(KindMade { kind })
}

pub(crate) fn made(ctx: &QueryCtx, kind: u64) -> Result<Made, Error> {
    let made = KINDS.get(ctx, &kind)?;
    made.ok_or_else(|| {
        not_found(format!(
            "nobody made a kind {kind} here: kinds lists those there are"
        ))
    })
}

pub(crate) fn offer(ctx: &ExecCtx, kind: u64, offered: bool) -> Result<KindMade, Error> {
    made(ctx, kind)?;
    let place = newest_first(kind);
    let (into, out_of) = match offered {
        true => (OFFERED, WITHDRAWN),
        false => (WITHDRAWN, OFFERED),
    };
    out_of.remove(ctx, &place);
    into.insert(ctx, &place);
    Ok(KindMade { kind })
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    offered: bool,
    page: &PageRequest,
) -> Result<PageRows<Open<Made>>, Error> {
    let of = match offered {
        true => OFFERED,
        false => WITHDRAWN,
    };
    let kinds = of.range(ctx, page)?;
    let kinds = kinds.try_map(|place| Ok(Open::from(made(ctx, newest_first(place))?)))?;
    Ok(kinds.into())
}
