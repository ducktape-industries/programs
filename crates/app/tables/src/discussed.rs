//! The talk about a table and about each of its rows: everyone reads it and posts there, and whoever made
//! the table hears what is said.
use program::{AccountNumber, Error, QueryCtx};
use resource_trait::{
    Access, Address as Place, Described, Hearing, Label, Leaves, Level, Part, Posting, Readers,
    Removal, Resource, Resources, What,
};

use crate::address::{ROW, TABLE};
use crate::links::{row_label, table_name};
use crate::state::*;
use crate::{Address, Op, Tables};

fn table_of(kind: &str, id: &str) -> Option<u64> {
    (kind == TABLE).then(|| id.parse().ok()).flatten()
}

fn named(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<(u64, Head)>, Error> {
    let Some(table) = table_of(kind, id) else {
        return Ok(None);
    };
    Ok(HEADS.get(ctx, &table)?.map(|head| (table, head)))
}

fn row_of(part: &[Part]) -> Option<u64> {
    match part {
        [row] if row.kind == ROW => row.id.parse().ok(),
        _ => None,
    }
}

fn label(ctx: &QueryCtx, kind: &str, id: &str, part: &[Part]) -> Result<Option<Label>, Error> {
    let Some((table, head)) = named(ctx, kind, id)? else {
        return Ok(None);
    };
    if part.is_empty() {
        return Ok(Some(Label {
            title: table_name(table, &head),
            path: Address::Table(table).path(),
        }));
    }
    let Some(row) = row_of(part) else {
        return Ok(None);
    };
    let title = row_label(ctx, table, row)?;
    Ok(title.map(|title| Label {
        title,
        path: Address::Row { table, row }.path(),
    }))
}

impl Resources for Tables {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        let named = named(ctx, kind, id)?;
        Ok(named.map(|(_, head)| Access {
            readers: Readers::Anyone,
            posting: match head.removed {
                Some(_) => Posting::Closed,
                None => Posting::Anyone,
            },
            hearing: Some(Hearing {
                owner: Some(head.by),
                level: Level::All,
            }),
            apart: false,
            threads: false,
            tells_around: true,
            rules: None,
        }))
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let program = ctx.env().program.clone();
        let of = |id: &str| Resource::new(program.as_str(), TABLE, id);
        Ok(match what {
            What::Object { kind, id, part } => {
                label(ctx, &kind, &id, &part)?.map(|label| Described {
                    at: Place::at(of(&id), part),
                    seq: None,
                    label: Some(label),
                })
            }
            What::Link { tail } => Address::read(&tail).map(|address| {
                let table = address.table().to_string();
                let at = match address {
                    Address::Row { row, .. } | Address::Cell { row, .. } => {
                        let part = Part {
                            kind: ROW.to_owned(),
                            id: row.to_string(),
                        };
                        Place::at(of(&table), vec![part])
                    }
                    Address::Table(_) | Address::View { .. } | Address::Dates { .. } => {
                        Place::of(of(&table))
                    }
                };
                Described {
                    at,
                    seq: None,
                    label: None,
                }
            }),
            What::Item { .. } => None,
        })
    }

    /// Anyone takes a table off its lists, and it can be brought back.
    fn removal(
        ctx: &QueryCtx,
        tail: &[String],
        _by: AccountNumber,
    ) -> Result<Option<Removal>, Error> {
        let Some(Address::Table(table)) = Address::read(tail) else {
            return Ok(None);
        };
        let stands = HEADS
            .get(ctx, &table)?
            .filter(|head| head.removed.is_none());
        Ok(stands.map(|_| Removal {
            op: abi::encode(&Op::Remove { table, from: None }),
            leaves: Leaves::AWayBack,
        }))
    }
}
