//! A folder deleted with what is in it, or without. This program deletes nothing of another's: it
//! tells what is in the folder, at any depth and each before what holds it, and asks each program for
//! the op of its own by which the account takes each thing away (`resource_trait::removals`). That
//! account signs those ops, so nobody's things go on another program's word. What still stands after its
//! own program took it away, or is another's, is taken out by an op of this one, so that the folder
//! holds nothing as it goes.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, QueryCtx, Range};
use resource_trait::Leaves;
use store::{PageRequest, PageResponse, PageRows};

use crate::keep::keeper;
use crate::names::{NAMES, shown};
use crate::rules::{filed_under, holder, reading};
use crate::state::{Holder, KEPT_FOLDERS, LEVELS, ORDER, OVER};
use crate::{Child, Fate, FolderId, Leaving, Op, Parent, Sends, address, levels};

const WITHIN: u8 = 0;
const ITSELF: u8 = 1;

/// Where a thing that stays goes as the folder is deleted.
enum Outside {
    Ungrouped,
    /// To the top of the Personal Workspace the folder is within, so it is still one account's alone.
    InItsPersonalWorkspace,
    /// Nowhere: the folder is a Personal Workspace, and everyone would read it outside.
    Nowhere,
}

struct Removed {
    sends: Sends,
    leaves: Leaves,
}

pub(crate) fn emptying(
    ctx: &QueryCtx,
    folder: FolderId,
    by: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Leaving>, Error> {
    reading(ctx, &Parent::Folder(folder))?;
    let outside = match keeper(ctx, &Parent::Folder(folder))? {
        None => Outside::Ungrouped,
        Some(_) if KEPT_FOLDERS.has(ctx, &folder) => Outside::Nowhere,
        Some(_) => Outside::InItsPersonalWorkspace,
    };
    let page = whole(ctx, &Child::Folder(folder), page)?;
    let mut removals = removals(ctx, &page.items, by)?;
    page.try_map(|child| match child {
        Child::Folder(folder) => Ok(folder_leaving(ctx, folder)),
        Child::Entry(filed) => {
            let removed = removals.remove(&filed);
            entry_leaving(ctx, filed, removed, &outside)
        }
    })
}

fn folder_leaving(ctx: &QueryCtx, folder: FolderId) -> Leaving {
    let deletes = Some(vec![sent_here(ctx, &Op::DeleteFolder { folder })]);
    Leaving {
        child: Child::Folder(folder),
        fate: Fate::Gone,
        with_all: deletes.clone(),
        alone: deletes,
    }
}

fn entry_leaving(
    ctx: &QueryCtx,
    filed: String,
    removed: Option<Removed>,
    outside: &Outside,
) -> Result<Leaving, Error> {
    let is_right_in_a_folder = matches!(filed_under(ctx, &filed)?, Some(Parent::Folder(_)));
    let is_over = OVER.has(ctx, &address::read(&filed)?.key());
    let fate = match removed.as_ref().map(|removed| removed.leaves) {
        Some(Leaves::Nothing) => Fate::Gone,
        Some(Leaves::AWayBack) => Fate::Recoverable,
        Some(Leaves::Itself) => Fate::Ended,
        None if is_over => Fate::OverAlready,
        None => Fate::Stays,
    };
    let address = shown(ctx, filed)?;
    let addresses = vec![address.clone()];
    let comes_out = match outside {
        Outside::Ungrouped => Some(Op::Unfile { addresses }),
        Outside::InItsPersonalWorkspace => Some(Op::UnfileKept { addresses }),
        Outside::Nowhere => None,
    };
    let comes_out = comes_out.map(|op| vec![sent_here(ctx, &op)]);
    let alone = match is_right_in_a_folder {
        true => comes_out.clone(),
        false => Some(Vec::new()),
    };
    let still_stands = match outside {
        Outside::Ungrouped => alone.clone(),
        Outside::InItsPersonalWorkspace | Outside::Nowhere => comes_out,
    };
    let then = match fate {
        Fate::Gone | Fate::Recoverable => Some(Vec::new()),
        Fate::Ended | Fate::OverAlready | Fate::Stays => still_stands,
    };
    let taken_away = removed.map(|removed| removed.sends);
    Ok(Leaving {
        child: Child::Entry(address),
        fate,
        with_all: then.map(|then| taken_away.into_iter().chain(then).collect()),
        alone,
    })
}

fn sent_here(ctx: &QueryCtx, op: &Op) -> Sends {
    Sends {
        program: ctx.env().program.to_string(),
        payload: abi::encode(op),
    }
}

fn whole(ctx: &QueryCtx, child: &Child, page: &PageRequest) -> Result<PageResponse<Child>, Error> {
    let held_by = holder(&match child {
        Child::Folder(folder) => Parent::Folder(*folder),
        Child::Entry(filed) => Parent::Entry(filed.clone()),
    })?;
    let listing = page.listing(ctx, abi::encode(child))?;
    listing.each([(WITHIN, ()), (ITSELF, ())], |part, (), page| {
        Ok(match *part {
            WITHIN => within(ctx, &held_by, page)?.into(),
            _ => PageRows {
                items: vec![child.clone()],
                next: None,
            },
        })
    })
}

fn within(
    ctx: &QueryCtx,
    held_by: &Holder,
    page: &PageRequest,
) -> Result<PageResponse<Child>, Error> {
    let listing = page.listing(ctx, ORDER.key(held_by))?;
    listing.each_from(
        |from, most| {
            let rows = stretch(ORDER.prefix_of(held_by), from, most);
            let rows = levels::scan(ctx, rows, LEVELS.prefix_of(held_by))?.into_iter();
            Ok(rows.map(|row| (ORDER.key(&row), row.2)).collect())
        },
        |_, child, page| whole(ctx, &child, page).map(PageRows::from),
    )
}

/// `whole` from a key on, and never from before it: a cursor is whatever its sender made it.
fn stretch(whole: Range, from: Option<Vec<u8>>, most: u64) -> Range {
    let start = from.unwrap_or_default().max(whole.start);
    Range { start, ..whole }.limit(most)
}

/// Each program is asked once, for all of its own among them.
fn removals(
    ctx: &QueryCtx,
    children: &[Child],
    by: AccountNumber,
) -> Result<BTreeMap<String, Removed>, Error> {
    let mut asked: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
    for child in children {
        let Child::Entry(filed) = child else {
            continue;
        };
        if let Some((_, tail)) = ducklink::parts(filed) {
            let program = address::read(filed)?.program;
            asked
                .entry(program)
                .or_default()
                .push((filed.clone(), tail));
        }
    }
    let mut ops = BTreeMap::new();
    for (program, things) in asked {
        let program = NAMES.now(ctx, &program)?;
        let (filed, tails): (Vec<_>, Vec<_>) = things.into_iter().unzip();
        let removals = resource_trait::removals(ctx, &program, tails, by)?;
        for (filed, removal) in filed.into_iter().zip(removals) {
            let program = program.to_string();
            ops.extend(removal.map(|removal| {
                let sends = Sends {
                    program,
                    payload: removal.op,
                };
                let leaves = removal.leaves;
                (filed, Removed { sends, leaves })
            }));
        }
    }
    Ok(ops)
}
