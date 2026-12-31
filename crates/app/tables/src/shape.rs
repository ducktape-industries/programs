//! What a table is made of: its name, its columns and its saved views. Each op answers what it changed as
//! pieces, before and after, so that any can be turned back.
use abi::open::{Later, Open};
use program::{Error, ExecCtx, invalid, not_found};
use words::Index;

use crate::people::People;
use crate::pick::Names;
use crate::screen::is_there;
use crate::sheet::{Sheet, choice_named};
use crate::state::*;
use crate::turn::{Turn, day_asked};
use crate::{
    Choice, Column, ColumnEdit, Drawn, Group, Kind, Landed, Made, NewColumn, Pick, Shown, Total,
    View, What, kinds, workspace,
};

pub(crate) const CALLED: Index<u64> = Index::new(NAMES, &[]);

fn currency(code: &str) -> Result<String, Error> {
    let code = code.trim().to_uppercase();
    let is_a_code = code.len() == 3;
    let is_plain = code.bytes().all(|byte| byte.is_ascii_uppercase());
    match is_a_code & is_plain {
        true => Ok(code),
        false => Err(invalid(format!(
            "{code} is no currency: write the three letters it goes by, such as NZD or EUR"
        ))),
    }
}

/// What the cells of a column are kept as, and the kind somebody made where it is of one.
fn kind_of(ctx: &ExecCtx, names: Names, kind: Kind) -> Result<(Kind, Option<Made>), Error> {
    match kind {
        Kind::Made(number) => {
            let made = kinds::made(ctx, number)?;
            Ok((made.kind.clone(), Some(made)))
        }
        kind => Ok((kind_kept(names, kind)?, None)),
    }
}

/// A kind as it is kept: a formula with its columns by number.
pub(crate) fn kind_kept(names: Names, kind: Kind) -> Result<Kind, Error> {
    Ok(match kind {
        Kind::Money { currency: code } => Kind::Money {
            currency: currency(&code)?,
        },
        Kind::Calculates { formula, shown } => {
            let read = names.formula_numbered(&formula);
            let formula =
                read.map_err(|why| invalid(format!("the formula {formula} does not read: {why}")))?;
            let shown = match shown {
                Some(Shown::Money { currency: code }) => Some(Shown::Money {
                    currency: currency(&code)?,
                }),
                shown => shown,
            };
            Kind::Calculates { formula, shown }
        }
        kind => kind,
    })
}

fn offer(column: &mut Column, choices: Option<Vec<String>>) {
    for name in choices.unwrap_or_default() {
        let name = name.trim();
        let known = choice_named(&column.choices, name).map(|choice| choice.choice);
        let standing = (column.choices.iter_mut()).find(|choice| Some(choice.choice) == known);
        match standing {
            Some(choice) => choice.removed = false,
            None if name.is_empty() => {}
            None => {
                let last = column.choices.iter().map(|choice| choice.choice).max();
                column.choices.push(Choice {
                    choice: last.unwrap_or(0) + 1,
                    name: name.to_owned(),
                    ..Choice::default()
                });
            }
        }
    }
}

/// The name of a column, refused where another one that stands has it.
fn free_name(head: &Head, name: &str, column: u32) -> Result<String, Error> {
    let name = match name.trim() {
        "" => format!("Column {column}"),
        name => name.to_owned(),
    };
    match head.names().is_taken(&name, Some(column)) {
        true => Err(invalid(format!(
            "this table has a column {name} already: a formula and a filter find a column by its name, so give this one another"
        ))),
        false => Ok(name),
    }
}

/// Puts new columns last, whose formulas may read each other.
fn append(ctx: &ExecCtx, head: &mut Head, new: Vec<NewColumn>) -> Result<(), Error> {
    let first = head.last_column + 1;
    let mut kinds = Vec::new();
    for NewColumn {
        name,
        kind,
        choices,
        total,
    } in new
    {
        let number = head.last_column + 1;
        let mut column = Column {
            column: number,
            name: free_name(head, &name, number)?,
            ..Column::default()
        };
        offer(&mut column, choices);
        head.last_column = number;
        head.columns.push(column);
        kinds.push((kind.unwrap_or_default(), total));
    }
    for (number, (kind, total)) in (first..).zip(kinds) {
        let (kind, made) = kind_of(ctx, head.names(), kind)?;
        let usual = match kind {
            Kind::Money { .. } => Total::Sum,
            _ => Total::None,
        };
        let column = head.columns.iter_mut().find(|one| one.column == number);
        if let Some(column) = column {
            column.kind = kind;
            column.made = Later(made.as_ref().map(Open::of));
            column.total = total.unwrap_or(usual);
        }
    }
    Ok(())
}

/// Keeps what a table is made of now, and tells whoever lists it.
pub(crate) fn keep(turn: &Turn, was: &Head, pieces: &Vec<Piece>) {
    let (ctx, table, now) = (turn.ctx, turn.table, &turn.head);
    HEADS.put(ctx, &table, now);
    if !pieces.is_empty() {
        PIECES.put(ctx, &(table, turn.change), pieces);
    }
    let listed = |head: &Head| match head.removed {
        Some(_) => String::new(),
        None => head.name.clone(),
    };
    CALLED.keep(ctx, &table, Some(&listed(was)), &listed(now));
    let place = newest_first(table);
    match (was.removed, now.removed) {
        (None, Some(_)) => {
            STANDING.remove(ctx, &place);
            REMOVED.insert(ctx, &place);
            workspace::ended(ctx, table);
        }
        (Some(_), None) => {
            REMOVED.remove(ctx, &place);
            STANDING.insert(ctx, &place);
            workspace::brought_back(ctx, table);
        }
        _ => {}
    }
}

pub(crate) fn create(
    ctx: &ExecCtx,
    name: String,
    columns: Vec<NewColumn>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let table = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &table);
    let mut turn = Turn::on(ctx, table, from, Head::default(), Stand::default())?;
    let columns = match columns.is_empty() {
        true => vec![NewColumn {
            name: "Name".to_owned(),
            ..NewColumn::default()
        }],
        false => columns,
    };
    turn.head = Head {
        name: name.trim().to_owned(),
        by: turn.by,
        made: ctx.env().time,
        ..Head::default()
    };
    append(ctx, &mut turn.head, columns)?;
    STANDING.insert(ctx, &newest_first(table));
    workspace::made(ctx, table, turn.by);
    keep(&turn, &Head::default(), &Vec::new());
    turn.land(What::Made)
}

pub(crate) fn rename(
    ctx: &ExecCtx,
    table: u64,
    name: String,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let name = name.trim().to_owned();
    if name == turn.head.name {
        return Ok(turn.landed);
    }
    let head = turn.head.clone();
    turn.head.name = name.clone();
    let was = head.name.clone();
    let piece = Piece::Name {
        was: was.clone(),
        now: name.clone(),
    };
    keep(&turn, &head, &vec![piece]);
    turn.land(What::Named { was, name })
}

pub(crate) fn remove(ctx: &ExecCtx, table: u64, from: Option<String>) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    turn.head.removed = Some(turn.change);
    keep(&turn, &head, &vec![Piece::Removed { was: false }]);
    turn.land(What::Removed)
}

fn place_of(head: &Head, column: u32) -> Option<u32> {
    let place = head.columns.iter().position(|one| one.column == column);
    place.map(|place| place as u32)
}

fn place_before(head: &Head, before: Option<&str>) -> Result<u32, Error> {
    let last = head.columns.len() as u32;
    let Some(before) = before else {
        return Ok(last);
    };
    let column = head.names().standing(before).map_err(invalid)?.column;
    Ok(place_of(head, column).unwrap_or(last))
}

pub(crate) fn add_column(
    ctx: &ExecCtx,
    table: u64,
    column: NewColumn,
    before: Option<String>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let place = place_before(&turn.head, before.as_deref())?;
    append(ctx, &mut turn.head, vec![column])?;
    let number = turn.head.last_column;
    turn.head.move_to(number, Some(place));
    let name = turn.head.called(number);
    let piece = Piece::Place {
        column: number,
        was: None,
        now: Some(place),
    };
    keep(&turn, &head, &vec![piece]);
    turn.landed.made = Some(number.into());
    turn.land(What::ColumnMade {
        column: number,
        name,
    })
}

pub(crate) fn remove_column(
    ctx: &ExecCtx,
    table: u64,
    column: String,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let column = head.names().standing(&column).map_err(invalid)?;
    let Some(place) = place_of(&head, column.column) else {
        return Ok(turn.landed);
    };
    turn.head.move_to(column.column, None);
    let piece = Piece::Place {
        column: column.column,
        was: Some(place),
        now: None,
    };
    keep(&turn, &head, &vec![piece]);
    turn.land(What::ColumnRemoved {
        column: column.column,
        name: column.name.clone(),
    })
}

fn edited(ctx: &ExecCtx, head: &Head, column: &Column, edit: ColumnEdit) -> Result<Column, Error> {
    let mut column = column.clone();
    let choice = |column: &Column, name: &str| {
        let found = choice_named(&column.choices, name);
        let place = found.and_then(|found| column.choices.iter().position(|one| one == found));
        place.ok_or_else(|| {
            let names: Vec<&str> = (column.choices.iter())
                .filter(|choice| !choice.removed)
                .map(|choice| choice.name.as_str())
                .collect();
            not_found(format!(
                "{} has no choice {name}: it has {}",
                column.name,
                names.join(", ")
            ))
        })
    };
    match edit {
        ColumnEdit::Name(name) => column.name = free_name(head, &name, column.column)?,
        ColumnEdit::Kind { kind, choices } => {
            let (kind, made) = kind_of(ctx, head.names(), kind)?;
            column.kind = kind;
            column.made = Later(made.as_ref().map(Open::of));
            offer(&mut column, choices);
        }
        ColumnEdit::AddChoice(name) => offer(&mut column, Some(vec![name])),
        ColumnEdit::NameChoice { choice: of, name } => {
            let place = choice(&column, &of)?;
            let name = name.trim().to_owned();
            let is_taken = choice_named(&column.choices, &name)
                .is_some_and(|other| *other != column.choices[place]);
            if is_taken {
                return Err(invalid(format!(
                    "{} has a choice {name} already: write that one into the rows that say {of}",
                    column.name
                )));
            }
            let choice = &mut column.choices[place];
            let was = std::mem::replace(&mut choice.name, name);
            let is_new = (choice.name != was) & !choice.was.contains(&was);
            if is_new {
                choice.was.push(was);
            }
        }
        ColumnEdit::RemoveChoice(name) => {
            let place = choice(&column, &name)?;
            column.choices[place].removed = true;
        }
        ColumnEdit::Total(total) => column.total = total,
        ColumnEdit::Width(width) => column.width = width,
        ColumnEdit::Before(_) => {}
    }
    Ok(column)
}

pub(crate) fn edit_column(
    ctx: &ExecCtx,
    table: u64,
    named: String,
    edit: ColumnEdit,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let was = head.names().standing(&named).map_err(invalid)?;
    let number = was.column;
    let piece = match edit {
        ColumnEdit::Before(before) => {
            let stood = place_of(&head, number);
            let before = place_before(&head, before.as_deref())?;
            let is_from_the_left = stood.is_some_and(|stood| stood < before);
            let now = Some(before - u32::from(is_from_the_left));
            turn.head.move_to(number, now);
            (stood != now).then_some(Piece::Place {
                column: number,
                was: stood,
                now,
            })
        }
        edit => {
            let now = edited(ctx, &head, was, edit)?;
            turn.head.put(now.clone());
            (*was != now).then(|| Piece::Column {
                was: Open::of(was),
                now: Open::of(&now),
            })
        }
    };
    let Some(piece) = piece else {
        return Ok(turn.landed);
    };
    keep(&turn, &head, &vec![piece]);
    let name = was.name.clone();
    turn.land(What::ColumnChanged {
        column: number,
        name,
    })
}

/// A saved view as somebody gave it: which one, its name, its rows, its groups and its columns.
pub(crate) struct Asked {
    pub(crate) view: Option<u64>,
    pub(crate) name: String,
    pub(crate) pick: Option<Pick>,
    pub(crate) group: Option<Group>,
    pub(crate) columns: Option<Vec<String>>,
    pub(crate) drawn: Option<Drawn>,
}

pub(crate) fn save_view(
    ctx: &ExecCtx,
    table: u64,
    asked: Asked,
    from: Option<String>,
) -> Result<Landed, Error> {
    let turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let names = head.names();
    let was = view_over(&head, table, asked.view)?;
    let view = asked.view.unwrap_or(head.last_view + 1);
    let pick = People::in_pick(ctx, names, asked.pick.unwrap_or_default())?;
    let sheet = Sheet::of(head.all_columns(), day_asked(ctx, None)?);
    sheet.picked(names, &[&pick]).map_err(invalid)?;
    let columns = asked.columns.unwrap_or_default();
    let columns: Result<Vec<String>, String> =
        columns.iter().map(|one| names.numbered(one)).collect();
    let group = asked.group.map(|group| {
        Ok(Group {
            column: names.numbered(&group.column)?,
            every: group.every,
        })
    });
    let group = group.transpose().map_err(|why: String| invalid(why))?;
    let drawn: Open<Drawn> = match (asked.drawn, was) {
        (Some(drawn), _) => names.drawn_numbered(drawn).map_err(invalid)?.into(),
        (None, Some(was)) => was.drawn.clone(),
        (None, None) => Drawn::Rows.into(),
    };
    let is_a_board = drawn.read() == Some(Drawn::Board);
    if is_a_board & group.is_none() {
        return Err(invalid(
            "a board has a column for each thing its rows say in one column of the table: group says which",
        ));
    }
    let now = View {
        view,
        name: name_of_view(&asked.name, view),
        pick: names.pick_numbered(&pick).map_err(invalid)?,
        group,
        columns: columns.map_err(invalid)?,
        by: was.map_or(turn.by, |was| was.by),
        drawn,
    };
    is_there(ctx, table, &now)?;
    land_view(turn, &head, now)
}

/// The view that is saved over, and none for a new one.
pub(crate) fn view_over(
    head: &Head,
    table: u64,
    view: Option<u64>,
) -> Result<Option<&View>, Error> {
    let Some(view) = view else {
        return Ok(None);
    };
    let held = head.views.iter().find(|one| one.view == view);
    held.map(Some).ok_or_else(|| no_view(table, view))
}

pub(crate) fn name_of_view(name: &str, view: u64) -> String {
    match name.trim() {
        "" => format!("View {view}"),
        name => name.to_owned(),
    }
}

/// Lands a view that was saved, new or over the one its table had by that number.
pub(crate) fn land_view(mut turn: Turn, head: &Head, now: View) -> Result<Landed, Error> {
    let view = now.view;
    let was = head.views.iter().find(|one| one.view == view);
    turn.landed.made = Some(view);
    if was == Some(&now) {
        return Ok(turn.landed);
    }
    turn.head.last_view = head.last_view.max(view);
    turn.head.put_view(view, Some(now.clone()));
    let piece = Piece::View {
        view,
        was: was.map(Open::of),
        now: Some(Open::of(&now)),
    };
    keep(&turn, head, &vec![piece]);
    let name = now.name;
    turn.land(What::ViewSaved { view, name })
}

fn no_view(table: u64, view: u64) -> Error {
    not_found(format!(
        "table {table} has no saved view {view}: table answers the ones it has"
    ))
}

pub(crate) fn remove_view(
    ctx: &ExecCtx,
    table: u64,
    view: u64,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let held = head.views.iter().find(|one| one.view == view);
    let was = held.ok_or_else(|| no_view(table, view))?;
    turn.head.put_view(view, None);
    let piece = Piece::View {
        view,
        was: Some(Open::of(was)),
        now: None,
    };
    keep(&turn, &head, &vec![piece]);
    turn.land(What::ViewRemoved {
        view,
        name: was.name.clone(),
    })
}

impl Head {
    fn called(&self, column: u32) -> String {
        let column = self.all_columns().find(|one| one.column == column);
        column.map(|one| one.name.clone()).unwrap_or_default()
    }

    /// Puts a column at a place among those that stand, or among the removed ones.
    fn move_to(&mut self, column: u32, place: Option<u32>) {
        let standing = self.columns.iter().position(|one| one.column == column);
        let gone = self.gone.iter().position(|one| one.column == column);
        let taken = match (standing, gone) {
            (Some(at), _) => self.columns.remove(at),
            (None, Some(at)) => self.gone.remove(at),
            (None, None) => return,
        };
        match place {
            Some(place) => {
                let place = self.columns.len().min(place as usize);
                self.columns.insert(place, taken);
            }
            None => self.gone.push(taken),
        }
    }

    fn put(&mut self, column: Column) {
        let mut all = self.columns.iter_mut().chain(self.gone.iter_mut());
        if let Some(held) = all.find(|one| one.column == column.column) {
            *held = column;
        }
    }

    fn put_view(&mut self, view: u64, now: Option<View>) {
        self.views.retain(|one| one.view != view);
        self.views.extend(now);
        self.views.sort_by_key(|one| one.view);
    }

    /// Puts a piece back as it was before a change, and answers what this changes in turn. None where
    /// it stands otherwise than that change left it.
    pub(crate) fn turn_back(&mut self, piece: Piece, change: u64) -> Option<Piece> {
        match piece {
            Piece::Name { was, now } => {
                let is_as_left = self.name == now;
                is_as_left.then(|| {
                    self.name = was.clone();
                    Piece::Name { was: now, now: was }
                })
            }
            Piece::Place { column, was, now } => {
                let is_as_left = place_of(self, column).is_some() == now.is_some();
                is_as_left.then(|| {
                    let stood = place_of(self, column);
                    self.move_to(column, was);
                    self.own_name(column);
                    Piece::Place {
                        column,
                        was: stood,
                        now: place_of(self, column),
                    }
                })
            }
            Piece::Column { was, now } => self.column_back(was.read()?, now.read()?),
            Piece::View { view, was, now } => {
                let stands = self.views.iter().find(|one| one.view == view);
                let is_as_left = stands.map(Open::of) == now;
                is_as_left.then(|| {
                    self.put_view(view, was.as_ref().and_then(Open::read));
                    Piece::View {
                        view,
                        was: now,
                        now: was,
                    }
                })
            }
            Piece::Removed { was } => {
                let is = self.removed.is_some();
                self.removed = was.then_some(change);
                Some(Piece::Removed { was: is })
            }
        }
    }

    /// Each part of a column that stands as a change left it goes back to what it was.
    fn column_back(&mut self, was: Column, now: Column) -> Option<Piece> {
        let stands = (self.all_columns())
            .find(|one| one.column == was.column)?
            .clone();
        let mut back = stands.clone();
        if stands.name == now.name {
            back.name = was.name;
        }
        if (&stands.kind, &stands.made) == (&now.kind, &now.made) {
            (back.kind, back.made) = (was.kind, was.made);
        }
        if stands.choices == now.choices {
            back.choices = was.choices;
        }
        if stands.total == now.total {
            back.total = was.total;
        }
        if stands.width == now.width {
            back.width = was.width;
        }
        if back == stands {
            return None;
        }
        self.put(back);
        self.own_name(was.column);
        let back = self.all_columns().find(|one| one.column == was.column)?;
        Some(Piece::Column {
            was: Open::of(&stands),
            now: Open::of(back),
        })
    }

    /// A column that came back to a name another one has taken since is called that and a number.
    fn own_name(&mut self, column: u32) {
        let name = self.called(column);
        let is_taken = |name: &str| {
            let wanted = name.to_lowercase();
            (self.columns.iter())
                .any(|one| (one.column != column) & (one.name.to_lowercase() == wanted))
        };
        if !is_taken(&name) {
            return;
        }
        let free = (2..)
            .map(|n| format!("{name} {n}"))
            .find(|name| !is_taken(name));
        let mut standing = self.columns.iter_mut();
        if let (Some(held), Some(free)) = (standing.find(|one| one.column == column), free) {
            held.name = free;
        }
    }
}
