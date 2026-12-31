//! Who the words in a column of people stand for, which identity alone knows: an account by the number in
//! `<@18>`, and a person by their whole name.
use std::collections::{BTreeMap, BTreeSet};

use identity_role::{Reference, ask};
use program::{AccountNumber, Error, QueryCtx};

use crate::pick::Names;
use crate::sheet::{self, Rulebook};
use crate::{Cell, Column, Filter, Kind, Pick};

/// What each account that stands in some cells is called.
pub(crate) fn names_in<'c>(
    ctx: &QueryCtx,
    cells: impl Iterator<Item = &'c str>,
) -> Result<BTreeMap<AccountNumber, String>, Error> {
    let accounts: BTreeSet<AccountNumber> = cells.filter_map(sheet::person).collect();
    if accounts.is_empty() {
        return Ok(BTreeMap::new());
    }
    let are = accounts.iter().copied().map(Reference::Account).collect();
    let known = ctx.ask_role(ask::Who { are })?;
    let known = known.into_iter().filter_map(|known| known?.read());
    Ok(known.map(|known| (known.number, known.name)).collect())
}

/// The accounts there are, by the words that stand for them.
pub(crate) struct People(BTreeMap<String, AccountNumber>);

fn bare(typed: &str) -> &str {
    let typed = typed.trim();
    match sheet::person(typed) {
        Some(_) => typed,
        None => typed.trim_start_matches('@'),
    }
}

impl People {
    /// Asks once for everybody that `typed` names in columns of people.
    pub(crate) fn named<'t>(
        ctx: &QueryCtx,
        typed: impl Iterator<Item = (&'t Column, &'t str)>,
    ) -> Result<People, Error> {
        let words: BTreeSet<&str> = typed
            .filter(|(column, _)| column.kind == Kind::Person)
            .map(|(_, typed)| bare(typed))
            .filter(|typed| !typed.is_empty())
            .collect();
        if words.is_empty() {
            return Ok(People(BTreeMap::new()));
        }
        let reference = |words: &&str| match sheet::person(words) {
            Some(account) => Reference::Account(account),
            None => Reference::Name((*words).to_owned()),
        };
        let are = words.iter().map(reference).collect();
        let known = ctx.ask_role(ask::Who { are })?;
        let there_are = words.into_iter().zip(known);
        Ok(People(
            there_are
                .filter_map(|(words, known)| Some((words.to_owned(), known?.read()?.number)))
                .collect(),
        ))
    }

    pub(crate) fn read(
        &self,
        rulebook: &Rulebook,
        column: &Column,
        typed: &str,
        today: Option<i32>,
    ) -> Cell {
        match column.kind {
            Kind::Person => self.who(typed),
            _ => rulebook.read(column, typed, today),
        }
    }

    fn who(&self, typed: &str) -> Cell {
        match (self.0.get(bare(typed)), typed.trim().is_empty()) {
            (Some(account), _) => Cell::Person(*account),
            (None, true) => Cell::Empty,
            (None, false) => Cell::Text(typed.to_owned()),
        }
    }

    /// A pick with everybody its filters name by the number of their account, which is how a row has
    /// them.
    pub(crate) fn in_pick(ctx: &QueryCtx, names: Names, pick: Pick) -> Result<Pick, Error> {
        let of_filter = |filter: &Filter| names.find(&filter.column).ok();
        let filters = pick.filters.unwrap_or_default();
        let typed = filters.iter().flat_map(|filter| {
            let column = of_filter(filter);
            let values = filter.values.iter().flatten();
            values.filter_map(move |value| Some((column?, value.as_str())))
        });
        let people = People::named(ctx, typed)?;
        let by_number = |filter: Filter| {
            let column = of_filter(&filter).filter(|column| column.kind == Kind::Person);
            let Some(column) = column else {
                return filter;
            };
            let values = filter.values.map(|values| {
                let said = values
                    .iter()
                    .map(|value| sheet::text(column, &people.who(value)));
                said.collect()
            });
            Filter { values, ..filter }
        };
        Ok(Pick {
            filters: Some(filters.into_iter().map(by_number).collect()),
            ..pick
        })
    }
}
