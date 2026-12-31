//! What tables answers: the tables there are, one of them whole, its rows as words for whoever reads a
//! few, its rows as they are kept for a client that holds them all, and what was done to it.
use std::borrow::Cow;
use std::collections::BTreeMap;

use abi::open::{Later, Open};
use program::{Error, QueryCtx, Range, capacity, invalid, not_found, stale};
use store::{Listing, PageRequest, PageResponse, PageRows};

use crate::people::{People, names_in};
use crate::pick::{Picked, group_said, group_shown};
use crate::sheet::{Line, Sheet, person, text};
use crate::state::*;
use crate::turn::{Held, day_asked, head, stand};
use crate::{
    Cell, Change, Column, Found, Kind, Listed, News, Pick, Query, Read, Reply, Row, RowChange,
    RowText, RowWhole, Spot, Sum, Sums, Table, Tally, Total,
};

/// How many rows are read from the store at a time.
const AT_A_TIME: u64 = 1000;
/// How many cells one question reads through: about three quarters of what it may cost.
pub(crate) const CELLS_READ: u64 = 1_000_000;

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Tables { removed, page } => {
            Reply::Tables(listed(ctx, removed.unwrap_or(false), &page)?)
        }
        Query::Table { table } => Reply::Table(whole_head(ctx, table)?.map(Open::from)),
        Query::Rows {
            table,
            view,
            pick,
            columns,
            today,
            page,
        } => {
            let asked = Asked {
                table,
                view,
                pick,
                today,
            };
            Reply::Rows(rows(ctx, asked, columns, Words::Typed, &page)?.into())
        }
        Query::RowsShown {
            table,
            view,
            pick,
            columns,
            today,
            page,
        } => {
            let asked = Asked {
                table,
                view,
                pick,
                today,
            };
            Reply::Rows(rows(ctx, asked, columns, Words::Shown, &page)?.into())
        }
        Query::Sums {
            table,
            view,
            pick,
            group,
            sums,
            today,
            page,
        } => {
            let asked = Asked {
                table,
                view,
                pick,
                today,
            };
            Reply::Sums(sums_by(ctx, asked, group, &sums, &page)?.into())
        }
        Query::Row { table, row, today } => {
            let today = day_asked(ctx, today.as_deref())?;
            Reply::Row(row_whole(ctx, table, row, today)?.map(Open::from))
        }
        Query::Cell {
            table,
            row,
            column,
            today,
        } => {
            let today = day_asked(ctx, today.as_deref())?;
            Reply::Cell(cell(ctx, (table, row), &column, today)?.map(Open::from))
        }
        Query::Changes { table, asked, page } => Reply::Changes(changes(ctx, table, asked, &page)?),
        Query::RowChanges { table, row, page } => {
            Reply::RowChanges(row_changes(ctx, table, row, &page)?)
        }
        Query::Whole { table, page } => {
            head(ctx, table)?;
            let rows = ROWS.range_of(ctx, &table, &page)?;
            Reply::Whole(rows.map(|((_, row), kept)| (row, Open::from(kept))).into())
        }
        Query::Since { table, since, page } => Reply::News(news(ctx, table, since, &page)?.into()),
        Query::LinkPreviews(ask) => Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| {
            crate::links::label(ctx, path)
        })?),
        Query::LinkThings(ask) => Reply::LinkThings(store::things::answer(ctx, ask, |path| {
            crate::links::thing(ctx, path)
        })?),
        Query::LinksListed(ask) => Reply::LinksListed(store::things::listing(ask, |page| {
            crate::links::listed(ctx, &page)
        })?),
        Query::LinksFound(ask) => {
            Reply::LinksFound(store::found::answer(ctx, ask, |typed, page| {
                crate::links::found(ctx, typed, &page)
            })?)
        }
        Query::LinksInside(ask) => Reply::LinksInside(crate::links::inside(ctx, &ask)?),
        Query::Screen { table, view } => Reply::Screen(crate::screen::screen(ctx, table, view)?),
        Query::Kinds { offered, page } => {
            let offered = offered.unwrap_or(true);
            Reply::Kinds(crate::kinds::listed(ctx, offered, &page)?)
        }
    })
}

/// A page of the tables that stand, or of those taken off, the one made last first.
pub(crate) fn newest(
    ctx: &QueryCtx,
    removed: bool,
    page: &PageRequest,
) -> Result<PageResponse<(u64, Head)>, Error> {
    let of = match removed {
        true => REMOVED,
        false => STANDING,
    };
    of.range(ctx, page)?.try_map(|place| {
        let table = newest_first(place);
        Ok((table, head(ctx, table)?))
    })
}

fn listed(
    ctx: &QueryCtx,
    removed: bool,
    page: &PageRequest,
) -> Result<PageRows<Open<Listed>>, Error> {
    let listed = newest(ctx, removed, page)?.try_map(|(table, head)| {
        let stand = stand(ctx, table)?;
        Ok(Open::from(Listed {
            table,
            name: head.name,
            by: head.by,
            rows: stand.rows,
            change: stand.change,
            changed: stand.at,
            changed_by: stand.by,
        }))
    })?;
    Ok(listed.into())
}

/// A formula with its columns as they are called.
fn as_called(head: &Head, columns: &[Column]) -> Vec<Column> {
    let called = columns.iter().map(|column| Column {
        kind: head.names().kind_named(&column.kind),
        ..column.clone()
    });
    called.collect()
}

pub(crate) fn whole_head(ctx: &QueryCtx, table: u64) -> Result<Option<Table>, Error> {
    let Some(head) = HEADS.get(ctx, &table)? else {
        return Ok(None);
    };
    let stand = stand(ctx, table)?;
    let views = head.views.iter().map(|view| head.names().view_named(view));
    Ok(Some(Table {
        table,
        name: head.name.clone(),
        by: head.by,
        made: head.made,
        columns: as_called(&head, &head.columns).into(),
        gone: as_called(&head, &head.gone).into(),
        views: views.collect(),
        rows: stand.rows,
        change: stand.change,
        changed: stand.at,
        changed_by: stand.by,
        removed: head.removed,
    }))
}

/// Which rows of which table somebody asks for, and the day it is where they are.
#[derive(borsh::BorshSerialize)]
struct Asked {
    table: u64,
    view: Option<u64>,
    pick: Option<Pick>,
    today: Option<String>,
}

/// The same with its names looked up.
struct Question<'h> {
    sheet: Sheet<'h>,
    picked: Picked,
    cells: u64,
}

fn question<'h>(ctx: &QueryCtx, head: &'h Head, asked: Asked) -> Result<Question<'h>, Error> {
    let Asked {
        table,
        view,
        pick,
        today,
    } = asked;
    let of_view = match view {
        Some(view) => {
            let saved = head.views.iter().find(|one| one.view == view);
            Some(saved.ok_or_else(|| {
                not_found(format!(
                    "table {table} has no saved view {view}: table answers the ones it has"
                ))
            })?)
        }
        None => None,
    };
    let pick = People::in_pick(ctx, head.names(), pick.unwrap_or_default())?;
    let picks: Vec<&Pick> = std::iter::once(&pick)
        .chain(of_view.map(|view| &view.pick))
        .collect();
    let sheet = Sheet::of(head.all_columns(), day_asked(ctx, today.as_deref())?);
    let picked = sheet.picked(head.names(), &picks).map_err(invalid)?;
    let of_a_row = u64::from(head.last_column.max(1));
    Ok(Question {
        sheet,
        picked,
        cells: stand(ctx, table)?.rows.saturating_mul(of_a_row),
    })
}

/// The rows of a table from one on, in the order of their numbers, until `each` has enough.
pub(crate) fn walk(
    ctx: &QueryCtx,
    table: u64,
    after: u64,
    mut each: impl FnMut(u64, Row) -> Result<bool, Error>,
) -> Result<(), Error> {
    let mut after = after;
    loop {
        let of_table = ROWS.prefix_of(&table);
        let some = of_table.after(ROWS.key(&(table, after))).limit(AT_A_TIME);
        let rows = ROWS.scan(ctx, some)?;
        let is_last = (rows.len() as u64) < AT_A_TIME;
        for ((_, number), row) in rows {
            after = number;
            if !each(number, row)? {
                return Ok(());
            }
        }
        if is_last {
            return Ok(());
        }
    }
}

/// Where a page of rows ended: what its last row was sorted by, and its number. Without the first the
/// rows come by their numbers.
type Place = (Vec<Cell>, u64);

fn place<T: borsh::BorshDeserialize>(listing: &Listing) -> Result<Option<T>, Error> {
    let read = listing.after().map(abi::decode::<T>).transpose();
    read.map_err(|_| invalid("after is no place in this answer: give the next of the page before"))
}

/// Which words a cell is answered in: those that write it again, or those the table shows.
#[derive(Clone, Copy, PartialEq)]
enum Words {
    Typed,
    Shown,
}

/// Rows as words, for the columns asked for.
struct Said<'h> {
    columns: Vec<&'h Column>,
    words: Words,
    rows: Vec<RowText>,
    not_found: Vec<Spot>,
}

impl Said<'_> {
    fn says(&mut self, row: u64, line: &Line) {
        let mut cells = Vec::new();
        for column in &self.columns {
            cells.push(match self.words {
                Words::Typed => line.text(column.column),
                Words::Shown => line.shown(column.column),
            });
            if let Cell::Missing(words) = line.settled(column.column).as_ref() {
                self.not_found.push(Spot {
                    row,
                    column: column.name.clone(),
                    text: words.clone(),
                });
            }
        }
        self.rows.push(RowText { row, cells });
    }

    fn found(
        mut self,
        ctx: &QueryCtx,
        found: Option<u64>,
        next: Option<Vec<u8>>,
    ) -> Result<Found, Error> {
        if self.words == Words::Shown {
            self.call_people_by_name(ctx)?;
        }
        Ok(Found {
            columns: self.columns.iter().map(|one| one.name.clone()).collect(),
            rows: self.rows.into(),
            not_found: self.not_found,
            found,
            next,
        })
    }

    fn call_people_by_name(&mut self, ctx: &QueryCtx) -> Result<(), Error> {
        let cells = self.rows.iter().flat_map(|row| &row.cells);
        let names = names_in(ctx, cells.map(String::as_str))?;
        for cell in self.rows.iter_mut().flat_map(|row| &mut row.cells) {
            if let Some(name) = person(cell).and_then(|account| names.get(&account)) {
                cell.clone_from(name);
            }
        }
        Ok(())
    }
}

fn rows(
    ctx: &QueryCtx,
    asked: Asked,
    columns: Option<Vec<String>>,
    words: Words,
    page: &PageRequest,
) -> Result<Found, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("rows", &asked, &columns)))?;
    let table = asked.table;
    let head = head(ctx, table)?;
    let question = question(ctx, &head, asked)?;
    let columns = match columns {
        Some(named) => named
            .iter()
            .map(|name| head.names().find(name).map_err(invalid))
            .collect::<Result<Vec<_>, _>>()?,
        None => head.columns.iter().collect(),
    };
    let said = Said {
        columns,
        words,
        rows: Vec::new(),
        not_found: Vec::new(),
    };
    let place = place::<Place>(&listing)?;
    let sorts = question.picked.sorts.len();
    let is_long = question.cells > CELLS_READ;
    match place {
        Some((keys, _)) if is_long & !keys.is_empty() => Err(stale(format!(
            "table {table} has grown past what one question sorts since the page before: ask again without after, and its rows come by their numbers"
        ))),
        Some((keys, after)) if is_long | (keys.len() < sorts) => {
            by_number(ctx, table, &question, said, &listing, after)
        }
        None if is_long => by_number(ctx, table, &question, said, &listing, 0),
        place => sorted(ctx, table, &question, said, &listing, place),
    }
}

/// A page of the rows as they are numbered, as far as one question reads.
fn by_number(
    ctx: &QueryCtx,
    table: u64,
    question: &Question,
    mut said: Said,
    listing: &Listing,
    after: u64,
) -> Result<Found, Error> {
    let Question { sheet, picked, .. } = question;
    let rows = stand(ctx, table)?.rows.max(1);
    let mut left = CELLS_READ / (question.cells / rows).max(1);
    let mut next = None;
    walk(ctx, table, after, |number, row| {
        let line = sheet.line(&row.cells);
        if sheet.takes(picked, &line) {
            said.says(number, &line);
        }
        left = left.saturating_sub(1);
        let goes_on = (left > 0) & ((said.rows.len() as u64) < listing.limit());
        next = (!goes_on).then(|| abi::encode::<Place>(&(Vec::new(), number)));
        Ok(goes_on)
    })?;
    let next = listing.page(Vec::<()>::new(), next).next;
    said.found(ctx, None, next)
}

/// A page of the rows in the order that was asked for, the ones that come after a place in it: a row
/// that was written since the page before moves, and no other is passed over for it.
fn sorted(
    ctx: &QueryCtx,
    table: u64,
    question: &Question,
    mut said: Said,
    listing: &Listing,
    place: Option<Place>,
) -> Result<Found, Error> {
    let Question { sheet, picked, .. } = question;
    let order = |left: (&[Cell], u64), right: (&[Cell], u64)| {
        let by_keys = sheet.sorted(&picked.sorts, left.0, right.0);
        by_keys.then(left.1.cmp(&right.1))
    };
    let mut count = 0;
    let mut found: Vec<(Vec<Cell>, u64, Row)> = Vec::new();
    walk(ctx, table, 0, |number, row| {
        let line = sheet.line(&row.cells);
        if !sheet.takes(picked, &line) {
            return Ok(true);
        }
        count += 1;
        let keys = sheet.keys(picked, &line);
        let comes_after =
            (place.as_ref()).is_none_or(|(of, after)| order((&keys, number), (of, *after)).is_gt());
        if comes_after {
            found.push((keys, number, row));
        }
        Ok(true)
    })?;
    found.sort_by(|left, right| order((&left.0, left.1), (&right.0, right.1)));
    let limit = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let is_more = found.len() > limit;
    found.truncate(limit);
    for (_, number, row) in &found {
        said.says(*number, &sheet.line(&row.cells));
    }
    let last = found.pop().filter(|_| is_more);
    let next = last.map(|(keys, number, _)| abi::encode::<Place>(&(keys, number)));
    let next = listing.page(Vec::<()>::new(), next).next;
    said.found(ctx, Some(count), next)
}

/// The rows of one group: what they share, how many there are, and the cells to add up.
struct Together {
    is: Cell,
    rows: u64,
    held: Vec<Vec<Cell>>,
}

/// A group whose cells are added up, and where it stands among the others.
struct Tallied {
    place: PlaceOfGroup,
    is: Cell,
    rows: u64,
    sums: Vec<Cell>,
}

/// What a group is sorted by, and what its rows share, which no other group has.
type PlaceOfGroup = (Vec<Cell>, Vec<u8>);

fn sums_by(
    ctx: &QueryCtx,
    asked: Asked,
    group: Option<crate::Group>,
    sums: &[Sum],
    page: &PageRequest,
) -> Result<Sums, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("sums", &asked, &group, sums)))?;
    let table = asked.table;
    let head = head(ctx, table)?;
    let Question {
        sheet,
        picked,
        cells,
    } = question(ctx, &head, asked)?;
    if cells > CELLS_READ {
        return Err(capacity(format!(
            "table {table} holds {cells} cells, more than one question reads through: read whole, page by page, and add it up yourself"
        )));
    }
    let find = |name: &str| head.names().find(name).map_err(invalid);
    let by = match &group {
        Some(group) => Some((find(&group.column)?, group.every)),
        None => None,
    };
    let columns = sums
        .iter()
        .map(|sum| Ok((find(&sum.column)?.column, sum.total)))
        .collect::<Result<Vec<_>, Error>>()?;
    let mut groups: BTreeMap<Vec<u8>, Together> = BTreeMap::new();
    walk(ctx, table, 0, |_, row| {
        let line = sheet.line(&row.cells);
        if !sheet.takes(&picked, &line) {
            return Ok(true);
        }
        let is = by.map_or(Cell::Empty, |(column, every)| {
            sheet.under(column.column, every, &line)
        });
        let none = || Together {
            is: is.clone(),
            rows: 0,
            held: vec![Vec::new(); columns.len()],
        };
        let group = groups.entry(abi::encode(&is)).or_insert_with(none);
        group.rows += 1;
        for (held, (column, _)) in group.held.iter_mut().zip(&columns) {
            held.push(line.settled(*column).into_owned());
        }
        Ok(true)
    })?;
    let count = groups.len() as u64;
    let is_shared = |column: u32| by.is_some_and(|(shared, _)| shared.column == column);
    let summed = |column: u32| columns.iter().position(|(one, _)| *one == column);
    let says_of_groups = |column: u32| is_shared(column) | summed(column).is_some();
    let mut sorts = picked.sorts.clone();
    sorts.retain(|(column, _)| says_of_groups(*column));
    sorts.extend(by.map(|(shared, _)| (shared.column, false)));
    let tallied = |(shares, group): (Vec<u8>, Together)| {
        let Together { is, rows, held } = group;
        let sums = columns.iter().zip(held).map(|((column, total), held)| {
            sheet.total(*column, *total, held.into_iter().map(Cow::Owned))
        });
        let sums: Vec<Cell> = sums.collect();
        let key = |(column, _): &(u32, bool)| match summed(*column) {
            Some(at) if !is_shared(*column) => sums[at].clone(),
            _ => is.clone(),
        };
        Tallied {
            place: (sorts.iter().map(key).collect(), shares),
            is,
            rows,
            sums,
        }
    };
    let mut groups: Vec<Tallied> = groups.into_iter().map(tallied).collect();
    let order = |left: &PlaceOfGroup, right: &PlaceOfGroup| {
        let by_keys = sheet.sorted(&sorts, &left.0, &right.0);
        by_keys.then_with(|| left.1.cmp(&right.1))
    };
    if let Some(last) = place::<PlaceOfGroup>(&listing)? {
        groups.retain(|group| order(&group.place, &last).is_gt());
    }
    groups.sort_by(|left, right| order(&left.place, &right.place));
    let limit = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let is_more = groups.len() > limit;
    groups.truncate(limit);
    let last = groups.last().filter(|_| is_more);
    let last = last.map(|group| abi::encode(&group.place));
    let named = |is: &Cell| {
        by.map_or(String::new(), |(column, every)| {
            group_said(column, every, is)
        })
    };
    let are: Vec<String> = groups.iter().map(|group| named(&group.is)).collect();
    let names = names_in(ctx, are.iter().map(String::as_str))?;
    let said = are.into_iter().zip(groups).map(|(is, group)| {
        let account = match group.is {
            Cell::Person(account) => Some(account),
            _ => None,
        };
        let name = account.and_then(|account| names.get(&account).cloned());
        let by_rule = || sheet.rulebook.shown(by?.0, &group.is);
        let in_figures = || by.map(|(column, every)| group_shown(column, every, &group.is));
        let shown = name.or_else(by_rule).or_else(in_figures);
        let shown = shown.unwrap_or_default();
        let shown_and_bare = |((column, total), comes_to): (&(u32, Total), Cell)| {
            let figure = match comes_to {
                Cell::Number(number) => number.to_string(),
                _ => String::new(),
            };
            (sheet.total_shown(*column, *total, &comes_to), figure)
        };
        let (sums, figures) = (columns.iter().zip(group.sums)).map(shown_and_bare).unzip();
        Tally {
            said: Later(shown),
            is,
            rows: group.rows,
            sums,
            figures: Later(figures),
            account: Later(account),
        }
    });
    Ok(Sums {
        groups: said.collect(),
        found: count,
        next: listing.page(Vec::<()>::new(), last).next,
    })
}

/// What a row is called: what its first filled cell shows.
pub(crate) fn row_name(head: &Head, line: &Line) -> String {
    let mut said = head.columns.iter().map(|column| line.shown(column.column));
    said.find(|said| !said.trim().is_empty())
        .unwrap_or_default()
}

fn row_whole(ctx: &QueryCtx, table: u64, row: u64, today: i32) -> Result<Option<RowWhole>, Error> {
    let head = head(ctx, table)?;
    let Some(kept) = ROWS.get(ctx, &(table, row))? else {
        return Ok(None);
    };
    let sheet = Sheet::of(head.all_columns(), today);
    let line = sheet.line(&kept.cells);
    let made = change(ctx, table, kept.made)?;
    let changed = change(ctx, table, kept.changed)?;
    Ok(Some(RowWhole {
        row,
        name: row_name(&head, &line),
        cells: (head.columns.iter())
            .map(|column| (column.name.clone(), line.text(column.column)))
            .collect(),
        not_found: (head.columns.iter())
            .filter_map(|column| match line.settled(column.column).as_ref() {
                Cell::Missing(words) => Some((column.name.clone(), words.clone())),
                _ => None,
            })
            .collect(),
        made: made.at,
        made_by: made.by,
        changed: changed.at,
        changed_by: changed.by,
    }))
}

fn change(ctx: &QueryCtx, table: u64, number: u64) -> Result<Change, Error> {
    let kept = CHANGES.get(ctx, &(table, newest_first(number)))?;
    kept.ok_or_else(|| {
        let key = CHANGES.key(&(table, newest_first(number)));
        program::corrupt(
            CHANGES.prefix(),
            &key,
            "a row names a change that is not kept",
        )
    })
}

fn cell(
    ctx: &QueryCtx,
    (table, row): (u64, u64),
    named: &str,
    today: i32,
) -> Result<Option<Read>, Error> {
    let head = head(ctx, table)?;
    let column = head.names().find(named).map_err(invalid)?;
    let Some(held) = Held::read(ctx, table, row)? else {
        return Ok(None);
    };
    let sheet = Sheet::of(head.all_columns(), today);
    let said = sheet.line(&held.row.cells).text(column.column);
    let is_worked_out = matches!(column.kind, Kind::Calculates { .. });
    let written = match is_worked_out {
        true => None,
        false => WROTE.get(ctx, &(table, row, column.column))?,
    };
    let was = match written {
        Some(number) => held_before(ctx, (table, row), column, number)?,
        None => None,
    };
    let number = written.unwrap_or(held.row.made);
    let change = change(ctx, table, number)?;
    Ok(Some(Read {
        text: said,
        by: change.by,
        at: change.at,
        change: number,
        from: change.from,
        note: held.notes.get(&column.column).map(Open::of),
        was,
    }))
}

/// What a cell held before a change wrote it.
fn held_before(
    ctx: &QueryCtx,
    (table, row): (u64, u64),
    column: &Column,
    change: u64,
) -> Result<Option<String>, Error> {
    let before = BEFORE.get(ctx, &(table, change, row))?;
    let mut cells = before.into_iter().flat_map(|before| before.cells);
    let was = cells.find(|was| was.column == column.column);
    Ok(was.map(|was| text(column, &was.cell)))
}

fn changes(
    ctx: &QueryCtx,
    table: u64,
    asked: Option<String>,
    page: &PageRequest,
) -> Result<PageRows<Open<Change>>, Error> {
    head(ctx, table)?;
    let Some(asked) = asked else {
        let newest = CHANGES.range_of(ctx, &table, page)?;
        return Ok(newest.map(|(_, change)| Open::from(change)).into());
    };
    let of_it = ASKED.range_of(ctx, &(table, asked), page)?;
    let changes = of_it.try_map(|(_, _, at)| {
        let kept = change(ctx, table, newest_first(at))?;
        Ok(Open::from(kept))
    })?;
    Ok(changes.into())
}

fn row_changes(
    ctx: &QueryCtx,
    table: u64,
    row: u64,
    page: &PageRequest,
) -> Result<PageRows<Open<RowChange>>, Error> {
    let head = head(ctx, table)?;
    let of_row = OF_ROW.range_of(ctx, &(table, row), page)?;
    let mut changes = of_row.try_map(|(_, _, at)| {
        let number = newest_first(at);
        let before = BEFORE.get(ctx, &(table, number, row))?;
        let was = before.into_iter().flat_map(|before| before.cells);
        let was = was.map(|was| {
            let column = head.all_columns().find(|one| one.column == was.column);
            let said = column.map(|column| text(column, &was.cell));
            (was.column, said.unwrap_or_default())
        });
        Ok(Open::from(RowChange {
            was: was.collect(),
            change: Open::of(&change(ctx, table, number)?),
        }))
    })?;
    let stands = ROWS.get(ctx, &(table, row))?;
    let came_by = stands
        .filter(|_| changes.next.is_none())
        .map(|row| row.made);
    let is_told = |number: u64| OF_ROW.has(ctx, &(table, row, newest_first(number)));
    if let Some(number) = came_by.filter(|number| !is_told(*number)) {
        changes.items.push(Open::from(RowChange {
            change: Open::of(&change(ctx, table, number)?),
            was: Vec::new(),
        }));
    }
    Ok(changes.into())
}

/// The rows each change after `since` touched, change by change, as they stand now. A change that is
/// read counts for a page as a row does, since one row may have been written thousands of times.
fn news(ctx: &QueryCtx, table: u64, since: u64, page: &PageRequest) -> Result<News, Error> {
    let newest = {
        head(ctx, table)?;
        stand(ctx, table)?.change
    };
    let listing = page.listing(ctx, PageRequest::scope_of(&("since", table, since)))?;
    let (mut number, mut after) = match listing.after() {
        Some(after) => {
            abi::decode(after).map_err(|_| invalid("a cursor of since is a place in it"))?
        }
        None => (since + 1, 0),
    };
    let mut news = News {
        through: number - 1,
        ..News::default()
    };
    let mut told = std::collections::BTreeSet::new();
    let mut next = None;
    while number <= newest {
        let read = (told.len() + news.by.len()) as u64;
        let left = listing.limit().saturating_sub(read);
        if left == 0 {
            next = Some(abi::encode(&(number, after)));
            break;
        }
        let change = change(ctx, table, number)?;
        news.by.push((number, change.by));
        let some = touched(ctx, table, &change, after, left)?;
        let goes_on = some.len() as u64 == left;
        let last = some.last().copied();
        told.extend(some);
        (number, after) = match (goes_on, last) {
            (true, Some(last)) => (number, last),
            _ => {
                news.through = number;
                (number + 1, 0)
            }
        };
    }
    for row in told {
        let kept = ROWS.get(ctx, &(table, row))?;
        news.rows.push((row, kept.map(Open::from)));
    }
    news.next = listing.page(Vec::<()>::new(), next).next;
    Ok(news)
}

/// The numbers of the rows a change touched, past one of them.
fn touched(
    ctx: &QueryCtx,
    table: u64,
    change: &Change,
    after: u64,
    limit: u64,
) -> Result<Vec<u64>, Error> {
    if let crate::What::Added { first, rows } = change.what {
        let from = first.max(after + 1);
        let end = (first + rows).min(from.saturating_add(limit));
        return Ok((from..end).collect());
    }
    let start = BEFORE.key(&(table, change.change, after + 1));
    let end = BEFORE.prefix_of(&(table, change.change)).end;
    let some = BEFORE.scan(ctx, Range::new(start, end).limit(limit))?;
    Ok(some.into_iter().map(|((_, _, row), _)| row).collect())
}
