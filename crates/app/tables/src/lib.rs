//! Tables that people and agents fill in and read together. `turn` lands an op as one change of a table,
//! `rows` and `shape` are what is done to its rows and to its columns and views, `screen` keeps the views
//! that somebody drew themselves, `kinds` the kinds of column somebody made for every table, `back` takes
//! a change back, `people` knows whom words stand for, `queries` and `links` answer, `discussed` is the
//! talk about it, and `dated` is what a calendar is told of the dates in it. How a cell is read and a row
//! is picked stands in the contract, which the view goes by too.
mod back;
mod dated;
mod discussed;
mod kinds;
mod links;
mod people;
mod queries;
mod rows;
mod screen;
mod shape;
pub mod state;
#[cfg(test)]
mod tests;
mod turn;
mod workspace;

use program::live;
use program::requires::Requires;
use program::schema::Table as Stored;
use program::tools::Tools;
use program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
pub use tables_contract::*;

pub struct Tables;

impl Program for Tables {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[abi::role::IDENTITY, abi::role::PROGRAMS],
        halo: None,
    };

    // the interface of a program that a screen asks
    const LANDS_AFTER: &'static [&'static str] = &["programs"];

    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Tables: resource_trait, dated_trait));
    const ASKS: program::implements::Traits = program::asks!();

    const TABLES: &'static [Stored] = state::TABLES;

    fn calls() -> Option<program::schema::Calls> {
        program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(_: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    /// What it tells the hierarchy may be refused, and what it wrote stands.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        let landed = match op {
            Op::Create {
                name,
                columns,
                from,
            } => shape::create(ctx, name, columns, from),
            Op::Rename { table, name, from } => shape::rename(ctx, table, name, from),
            Op::Remove { table, from } => shape::remove(ctx, table, from),
            Op::AddColumn {
                table,
                column,
                before,
                from,
            } => shape::add_column(ctx, table, column, before, from),
            Op::EditColumn {
                table,
                column,
                edit,
                from,
            } => shape::edit_column(ctx, table, column, edit, from),
            Op::RemoveColumn {
                table,
                column,
                from,
            } => shape::remove_column(ctx, table, column, from),
            Op::Add {
                table,
                columns,
                rows,
                today,
                from,
            } => rows::add(ctx, table, columns, rows, today, from),
            Op::Write {
                table,
                rows,
                since,
                today,
                from,
            } => rows::write(ctx, table, rows, since, today, from),
            Op::Delete { table, rows, from } => rows::delete(ctx, table, rows, from),
            Op::TakeBack {
                table,
                changes,
                from,
            } => back::take_back(ctx, table, changes, from),
            Op::SaveView {
                table,
                view,
                name,
                pick,
                group,
                columns,
                drawn,
                from,
            } => {
                let asked = shape::Asked {
                    view,
                    name,
                    pick,
                    group,
                    columns,
                    drawn,
                };
                shape::save_view(ctx, table, asked, from)
            }
            Op::RemoveView { table, view, from } => shape::remove_view(ctx, table, view, from),
            Op::SaveScreen {
                table,
                view,
                name,
                screen,
                from,
            } => screen::save_screen(ctx, table, view, (name, screen), from),
            Op::MakeKind {
                name,
                icon,
                kind,
                takes,
                shows,
                opens,
                offers,
                whom,
                from,
            } => {
                let made = kinds::make(
                    ctx,
                    Made {
                        name,
                        icon,
                        kind,
                        takes,
                        shows,
                        opens,
                        offers: offers.unwrap_or_default(),
                        whom,
                        from,
                        ..Made::default()
                    },
                )?;
                ctx.set_return_data(abi::encode(&made));
                return Ok(());
            }
            Op::OfferKind { kind, offered } => {
                let offered = kinds::offer(ctx, kind, offered)?;
                ctx.set_return_data(abi::encode(&offered));
                return Ok(());
            }
            Op::PrepareLive { table } => {
                turn::Turn::begin(ctx, table, None)?;
                live::grant(ctx, &presence::room(table), None, presence::grant());
                return Ok(());
            }
        }?;
        ctx.set_return_data(abi::encode(&landed));
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let of = |table: &u64| field("table", Value::count(*table));
    let named = |name: &str| field("name", Value::text(name));
    let rows = |rows: usize| field("rows", Value::count(rows as u64));
    let column = |column: &str| field("column", Value::text(column));
    let (title, fields) = match op {
        Op::Create { name, columns, .. } => {
            let columns = columns.iter().map(|one| one.name.as_str());
            let columns = columns.collect::<Vec<_>>().join(", ");
            let columns = field("columns", Value::text(columns));
            ("Make a table", vec![named(name), columns])
        }
        Op::Rename { table, name, .. } => ("Rename a table", vec![of(table), named(name)]),
        Op::Remove { table, .. } => ("Take a table off the lists", vec![of(table)]),
        Op::AddColumn {
            table, column: new, ..
        } => ("Add a column", vec![of(table), column(&new.name)]),
        Op::EditColumn {
            table,
            column: named,
            ..
        } => ("Change a column", vec![of(table), column(named)]),
        Op::RemoveColumn {
            table,
            column: named,
            ..
        } => ("Take a column off a table", vec![of(table), column(named)]),
        Op::Add {
            table, rows: new, ..
        } => ("Add rows", vec![of(table), rows(new.len())]),
        Op::Write {
            table,
            rows: written,
            ..
        } => ("Write cells", vec![of(table), rows(written.len())]),
        Op::Delete {
            table, rows: gone, ..
        } => ("Take rows away", vec![of(table), rows(gone.len())]),
        Op::TakeBack { table, changes, .. } => {
            let changes = changes.iter().map(u64::to_string).collect::<Vec<_>>();
            let changes = field("changes", Value::text(changes.join(", ")));
            ("Take changes back", vec![of(table), changes])
        }
        Op::SaveView { table, name, .. } => ("Save a view", vec![of(table), named(name)]),
        Op::RemoveView { table, view, .. } => {
            let view = field("view", Value::count(*view));
            ("Take a saved view off a table", vec![of(table), view])
        }
        Op::SaveScreen { table, name, .. } => ("Save a screen", vec![of(table), named(name)]),
        Op::MakeKind { name, .. } => ("Make a kind of column", vec![named(name)]),
        Op::OfferKind { kind, offered } => {
            let kind = field("kind", Value::count(*kind));
            let title = match offered {
                true => "Offer a kind of column",
                false => "Offer a kind of column no more",
            };
            (title, vec![kind])
        }
        Op::PrepareLive { table } => ("Open who is writing in a table", vec![of(table)]),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
