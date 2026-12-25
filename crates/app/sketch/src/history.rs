//! Per-author undo order. Inverting a change touches only its fields, not the rest of the board.
use crate::{
    edit::{Changes, author, object, publish},
    state::*,
    *,
};
use program::{not_found, stale, wrong_state};

pub(crate) fn entry(ctx: &QueryCtx, board: u64, number: u64) -> Result<Entry, Error> {
    ENTRIES
        .get(ctx, &(board, number))?
        .ok_or_else(|| not_found(format!("sketch {board} has no edit {number} to undo")))
}

fn append(ctx: &ExecCtx, board: u64, cursor: &mut Cursor, number: u64) -> Result<(), Error> {
    if let Some(id) = cursor.undo {
        let mut last = entry(ctx, board, id)?;
        last.next = Some(number);
        ENTRIES.put(ctx, &(board, id), &last);
    }
    ENTRIES.put(
        ctx,
        &(board, number),
        &Entry {
            previous: cursor.undo,
            next: None,
            undone: false,
        },
    );
    cursor.undo = Some(number);
    Ok(())
}

pub(crate) fn push(ctx: &ExecCtx, board: u64, by: u64, number: u64) -> Result<(), Error> {
    let mut cursor = CURSORS.get(ctx, &(board, by))?.unwrap_or_default();
    cursor.redo = None;
    append(ctx, board, &mut cursor, number)?;
    CURSORS.put(ctx, &(board, by), &cursor);
    Ok(())
}

fn remove(ctx: &ExecCtx, board: u64, cursor: &mut Cursor, number: u64) -> Result<(), Error> {
    let slot = entry(ctx, board, number)?;
    let neighbor = |n| entry(ctx, board, n).map(|row| (n, row));
    let left = slot.previous.map(neighbor).transpose()?;
    let right = slot.next.map(neighbor).transpose()?;
    if let Some((n, mut prev)) = left {
        prev.next = slot.next;
        ENTRIES.put(ctx, &(board, n), &prev);
    }
    if let Some((n, mut next)) = right {
        next.previous = slot.previous;
        ENTRIES.put(ctx, &(board, n), &next);
    } else {
        cursor.undo = slot.previous;
    }
    ENTRIES.put(
        ctx,
        &(board, number),
        &Entry {
            previous: cursor.redo,
            next: None,
            undone: true,
        },
    );
    cursor.redo = Some(number);
    Ok(())
}

fn restore(
    ctx: &QueryCtx,
    board: &Board,
    delta: Delta,
    number: u64,
    redo: bool,
) -> Result<Option<Delta>, Error> {
    let id = delta.after.id;
    let before = object(ctx, board.id, id)?;
    let mut after = before.clone();
    let conflict = || {
        stale(format!(
            "change {number} cannot be taken back or brought back: object {id} was changed since; set the values you want with an Edit"
        ))
    };
    if let Some(initial) = delta.before {
        let touched = delta
            .after
            .cells
            .iter()
            .filter(|c| c.version == number && c.value.field() != Field::Links);
        for cell in touched {
            let field = cell.value.field();
            let old = initial.cell(field);
            let expected = if redo { old } else { Some(cell) };
            let replacement = if redo { Some(cell) } else { old };
            let origin = |c: &Cell| c.origin;
            if before.cell(field).map(origin) != expected.map(origin) {
                return Err(conflict());
            }
            let changing_life = field == Field::Life;
            let missing = !changing_life && !before.alive();
            if missing {
                return Err(conflict());
            }
            let deleting = changing_life && redo;
            if deleting {
                let modified = before
                    .cells
                    .iter()
                    .filter(|v| v.value.field() != Field::Links)
                    .any(|v| initial.cell(v.value.field()).map(origin) != Some(v.origin));
                let extra =
                    before.cell(Field::Links).map(origin) != initial.cell(Field::Links).map(origin);
                let changed = modified || extra;
                if changed {
                    return Err(conflict());
                }
            }
            if let Some(value) = replacement {
                after.write(Cell {
                    version: board.change,
                    ..value.clone()
                });
            } else {
                after.cells.retain(|c| c.value.field() != field);
            }
        }
    } else {
        let modified = before
            .cells
            .iter()
            .any(|v| v.value.field() != Field::Links && v.origin != number);
        let blocked = modified || before.alive() == redo;
        if blocked {
            return Err(conflict());
        }
        after.write(Cell {
            value: Value::Life(redo),
            version: board.change,
            origin: number,
        });
    }
    Ok((before != after).then_some(Delta {
        before: Some(before),
        after,
    }))
}

pub(crate) fn reverse(
    ctx: &ExecCtx,
    by: u64,
    request: &str,
    mut board: Board,
    action: Reversal,
) -> Result<Receipt, Error> {
    let id = board.id;
    let mut cursor = CURSORS.get(ctx, &(id, by))?.unwrap_or_default();
    let (number, redo, next) = match action {
        Reversal::Latest(n) => (n, false, cursor.undo),
        Reversal::Specific(n) => (n, false, Some(n)),
        Reversal::Redo(n) => (n, true, cursor.redo),
    };
    let change = read::change(ctx, id, number)?;
    let own = change.by == by && change.reason == Reason::Edit;
    if !own {
        return Err(wrong_state(format!(
            "change {number} is not an edit of your own: Reverse takes back what you drew, never another account's change nor an undo"
        )));
    }
    let undone = entry(ctx, id, number)?.undone;
    let stands = undone != redo;
    if stands {
        return Ok(Receipt {
            board: id,
            change: 0,
            added: Vec::new(),
        });
    }
    if next != Some(number) {
        let verb = if redo { "redone" } else { "undone" };
        return Err(stale(match next {
            Some(next) => {
                format!("change {number} is not the next of yours to be {verb}: change {next} is")
            }
            None => format!("an edit of yours since change {number} leaves nothing to be {verb}"),
        }));
    }
    board.change = board
        .change
        .checked_add(1)
        .ok_or_else(|| wrong_state("number space exhausted"))?;
    let mut changes = Changes::new();
    let mut restored_links = std::collections::BTreeMap::new();
    for i in 0..change.objects {
        let row = read::delta(ctx, id, number, i)?;
        let changed_links = row
            .after
            .cell(Field::Links)
            .is_some_and(|c| c.version == number);
        if let Some(initial) = row
            .before
            .as_ref()
            .and_then(|o| o.cell(Field::Links))
            .filter(|_| changed_links)
        {
            let pair = if redo {
                (initial.origin, number)
            } else {
                (number, initial.origin)
            };
            restored_links.insert(row.after.id, pair);
        }
        if let Some(delta) = restore(ctx, &board, row, number, redo)? {
            changes.insert(delta.after.id, delta);
        }
    }
    if let Some(title) = TITLES.get(ctx, &(id, number))? {
        let (expected, replacement, text) = if redo {
            (title.origin, number, title.after)
        } else {
            (number, title.origin, title.before)
        };
        if board.title_origin != expected {
            let who = author(ctx, id, board.titled)?;
            return Err(stale(format!(
                "{who} renamed the board at change {}, after change {number}",
                board.titled
            )));
        }
        board.title = text;
        board.title_origin = replacement;
        board.titled = board.change;
    }
    let reason = if redo {
        Reason::Redo(number)
    } else {
        Reason::Undo(number)
    };
    edit::reconnect(ctx, &board, &mut changes, &reason)?;
    for (key, (from, to)) in restored_links {
        let Some(delta) = changes.get_mut(&key) else {
            continue;
        };
        let reversing_same_links = delta
            .before
            .as_ref()
            .and_then(|o| o.cell(Field::Links))
            .is_some_and(|c| c.origin == from)
            && delta
                .after
                .cell(Field::Links)
                .is_some_and(|c| c.version == board.change);
        if reversing_same_links {
            delta.after.write(Cell {
                value: Value::Links(delta.after.links()),
                origin: to,
                version: board.change,
            });
        }
    }
    if redo {
        cursor.redo = entry(ctx, id, number)?.previous;
        append(ctx, id, &mut cursor, number)?;
    } else {
        remove(ctx, id, &mut cursor, number)?;
    }
    CURSORS.put(ctx, &(id, by), &cursor);
    Ok(publish(ctx, board, by, request, reason, changes))
}
