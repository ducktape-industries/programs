//! Committing a gesture: resolve its names, check the read set and write set, then publish
//! together.
use crate::{state::*, *};
use program::{already_exists, invalid, not_found, stale, wrong_state};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Changes = BTreeMap<u64, Delta>;

fn next(n: u64) -> Result<u64, Error> {
    n.checked_add(1)
        .ok_or_else(|| wrong_state("number space exhausted"))
}

pub(crate) fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let request = match &op {
        Op::Create { request, .. } | Op::Edit { request, .. } | Op::Reverse { request, .. } => {
            request.clone()
        }
    };
    if request.trim().is_empty() {
        return Err(invalid("name this request"));
    }
    if RECEIPTS.has(ctx, &(by, request.clone())) {
        return Err(already_exists("read the receipt of this request"));
    }
    let tick = next(CLOCK.get(ctx)?.unwrap_or_default())?;
    let previous = match &op {
        Op::Create { .. } => None,
        Op::Edit { edit, .. } => TOUCHED.get(ctx, &(by, edit.board))?,
        Op::Reverse { board, .. } => TOUCHED.get(ctx, &(by, *board))?,
    };
    let receipt = match op {
        Op::Create { title, .. } => create(ctx, title)?,
        Op::Edit { edit, .. } => apply(ctx, by, &request, edit)?,
        Op::Reverse { board, action, .. } => {
            history::reverse(ctx, by, &request, read::board(ctx, board)?, action)?
        }
    };
    if let Some(was) = previous {
        MINE.remove(ctx, &(by, was, receipt.board));
    }
    CLOCK.put(ctx, &tick);
    let newest_first = u64::MAX - tick;
    MINE.insert(ctx, &(by, newest_first, receipt.board));
    TOUCHED.put(ctx, &(by, receipt.board), &newest_first);
    RECEIPTS.put(ctx, &(by, request), &receipt);
    ctx.set_return_data(abi::encode(&receipt));
    Ok(())
}

fn create(ctx: &ExecCtx, title: String) -> Result<Receipt, Error> {
    let id = next(LAST.get(ctx)?.unwrap_or_default())?;
    LAST.put(ctx, &id);
    BOARDS.put(
        ctx,
        &id,
        &Board {
            id,
            title,
            titled: 0,
            title_origin: 0,
            change: 0,
            last: 0,
        },
    );
    Ok(Receipt {
        board: id,
        change: 0,
        added: Vec::new(),
    })
}

pub(crate) fn object(ctx: &QueryCtx, board: u64, id: u64) -> Result<Object, Error> {
    OBJECTS
        .get(ctx, &(board, id))?
        .ok_or_else(|| not_found(format!("no object {id} on sketch {board}")))
}

fn check(obj: &Object, since: u64, fields: &[Field]) -> Result<(), Error> {
    if !obj.alive() {
        return Err(stale(format!("object {} was deleted", obj.id)));
    }
    for cell in &obj.cells {
        let field = cell.value.field();
        let relevant = field == Field::Life || fields.is_empty() || fields.contains(&field);
        let conflict = relevant && cell.version > since;
        if conflict {
            return Err(stale(format!(
                "object {} {field:?} changed at {}",
                obj.id, cell.version
            )));
        }
    }
    Ok(())
}

pub(crate) fn guards(ctx: &QueryCtx, board: &Board, guards: &[Guard]) -> Result<(), Error> {
    for guard in guards {
        past(board, guard.since)?;
        check(
            &object(ctx, board.id, guard.object)?,
            guard.since,
            &guard.fields,
        )?;
    }
    Ok(())
}

fn past(board: &Board, since: u64) -> Result<(), Error> {
    if since > board.change {
        return Err(invalid("the referenced change does not exist"));
    }
    Ok(())
}

fn resolve(value: &mut Value, names: &BTreeMap<String, u64>) -> Result<(), Error> {
    let (Value::Start(End::Bound { target, .. }) | Value::End(End::Bound { target, .. })) = value
    else {
        return Ok(());
    };
    if let Target::New(name) = target {
        *target = Target::Object(
            *names
                .get(name)
                .ok_or_else(|| invalid("unknown name in this edit"))?,
        );
    }
    Ok(())
}

fn validate(kind: Kind, value: &Value) -> Result<(), Error> {
    let allowed = kind.takes(value)
        && match value {
            Value::Links(_) | Value::Life(_) => false,
            Value::Area(area) => {
                area.origin.x.checked_add_unsigned(area.width).is_some()
                    && area.origin.y.checked_add_unsigned(area.height).is_some()
            }
            Value::Weight(n) | Value::Size(n) => *n != 0,
            Value::Group(Some(key)) => !key.is_empty(),
            _ => true,
        };
    if !allowed {
        return Err(invalid(format!("invalid {:?} on {kind:?}", value.field())));
    }
    Ok(())
}

fn write(
    obj: &mut Object,
    mut values: Vec<Value>,
    seq: u64,
    names: &BTreeMap<String, u64>,
) -> Result<(), Error> {
    let mut written = BTreeSet::new();
    for mut value in values.drain(..) {
        if let Value::Rough(rough) = value {
            value = Value::Dash(if rough { Dash::Draw } else { Dash::Solid });
        }
        validate(obj.kind, &value)?;
        resolve(&mut value, names)?;
        let field = value.field();
        if !written.insert(field) {
            return Err(invalid("set each field only once"));
        }
        if obj.value(field) != Some(&value) {
            obj.write(Cell {
                value,
                version: seq,
                origin: seq,
            });
        }
    }
    Ok(())
}

fn add(
    id: u64,
    kind: Kind,
    values: Vec<Value>,
    points: u64,
    seq: u64,
    names: &BTreeMap<String, u64>,
) -> Result<Delta, Error> {
    if (kind == Kind::Stroke) != (points > 0) {
        return Err(invalid(
            "only a stroke has points and it needs at least one",
        ));
    }
    let mut after = Object {
        id,
        kind,
        points,
        cells: Vec::new(),
    };
    after.write(Cell {
        value: Value::Life(true),
        version: seq,
        origin: seq,
    });
    for value in [
        Value::Text(String::new()),
        Value::Color(Color::Ink),
        Value::Fill(None),
        Value::Weight(1),
        Value::Dash(Dash::Draw),
        Value::Size(1),
        Value::Layer(0),
        Value::Group(None),
        Value::Links(0),
    ] {
        after.write(Cell {
            value,
            version: seq,
            origin: seq,
        });
    }
    write(&mut after, values, seq, names)?;
    let complete = if kind.connector() {
        after.ends().count() == 2
    } else {
        after.area().is_some()
    };
    if !complete {
        return Err(invalid(
            "supply both ends for a connector or an area for a shape",
        ));
    }
    Ok(Delta {
        before: None,
        after,
    })
}

fn apply(ctx: &ExecCtx, by: u64, request: &str, edit: Edit) -> Result<Receipt, Error> {
    let mut board = read::board(ctx, edit.board)?;
    guards(ctx, &board, &edit.guards)?;
    let seq = next(board.change)?;
    let mut names = BTreeMap::new();
    for action in &edit.actions {
        if let Action::Add { name, .. } = action {
            board.last = next(board.last)?;
            let duplicate = names.insert(name.clone(), board.last).is_some();
            let bad_name = name.is_empty() || duplicate;
            if bad_name {
                return Err(invalid("give each new object a distinct nonempty name"));
            }
        }
    }
    let mut title = None;
    let mut changes = Changes::new();
    let mut strokes = Vec::new();
    for action in edit.actions {
        let change = match action {
            Action::Rename {
                title: after,
                since,
            } => {
                past(&board, since)?;
                if board.titled > since {
                    return Err(stale("title changed"));
                }
                if title.is_some() {
                    return Err(invalid("rename only once"));
                }
                if board.title != after {
                    title = Some(Title {
                        before: board.title.clone(),
                        origin: board.title_origin,
                        after,
                    });
                }
                continue;
            }
            Action::Add {
                name,
                kind,
                values,
                points,
            } => {
                let id = names[&name];
                let delta = add(id, kind, values, points.len() as u64, seq, &names)?;
                if !points.is_empty() {
                    strokes.push((id, points))
                }
                delta
            }
            Action::Set {
                object: id,
                since,
                values,
            } => {
                past(&board, since)?;
                let before = object(ctx, board.id, id)?;
                let fields: Vec<_> = values.iter().map(Value::field).collect();
                check(&before, since, &fields)?;
                let mut after = before.clone();
                write(&mut after, values, seq, &names)?;
                if before == after {
                    continue;
                }
                Delta {
                    before: Some(before),
                    after,
                }
            }
            Action::Delete { object: id, since } => {
                past(&board, since)?;
                let before = object(ctx, board.id, id)?;
                check(&before, since, &[])?;
                let mut after = before.clone();
                after.write(Cell {
                    value: Value::Life(false),
                    version: seq,
                    origin: seq,
                });
                Delta {
                    before: Some(before),
                    after,
                }
            }
        };
        if changes.insert(change.after.id, change).is_some() {
            return Err(invalid("combine changes to one object"));
        }
    }
    let empty = changes.is_empty() && title.is_none();
    if empty {
        return Err(invalid("nothing changed"));
    }
    board.change = seq;
    reconnect(ctx, &board, &mut changes, &Reason::Edit)?;
    history::push(ctx, board.id, by, seq)?;
    if let Some(title) = title {
        board.title = title.after.clone();
        board.title_origin = seq;
        board.titled = seq;
        TITLES.put(ctx, &(board.id, seq), &title);
    }
    for (id, points) in strokes {
        INK.put(ctx, &(board.id, id), &points);
    }
    let mut receipt = publish(ctx, board, by, request, Reason::Edit, changes);
    receipt.added = names.into_iter().collect();
    Ok(receipt)
}

fn targets(object: Option<&Object>) -> BTreeSet<u64> {
    object
        .filter(|o| o.alive())
        .into_iter()
        .flat_map(Object::ends)
        .filter_map(End::bound)
        .collect()
}

pub(crate) fn reconnect(
    ctx: &QueryCtx,
    board: &Board,
    changes: &mut Changes,
    reason: &Reason,
) -> Result<(), Error> {
    let mut links: BTreeMap<u64, (Vec<u64>, Vec<u64>)> = BTreeMap::new();
    for (&edge, delta) in changes.iter() {
        let old = targets(delta.before.as_ref());
        let new = targets(Some(&delta.after));
        let connected = delta.after.alive() && delta.after.kind.connector();
        if connected {
            for field in [Field::Start, Field::End] {
                let value = delta.after.value(field);
                if delta.before.as_ref().and_then(|o| o.value(field)) == value {
                    continue;
                }
                let Some(Value::Start(end) | Value::End(end)) = value else {
                    continue;
                };
                if let Some(id) = end.bound().filter(|id| old.contains(id)) {
                    let alive = match changes.get(&id) {
                        Some(d) => d.after.alive(),
                        None => object(ctx, board.id, id)?.alive(),
                    };
                    if !alive {
                        return Err(stale(format!("cannot attach to object {id}")));
                    }
                }
            }
        }
        for id in old.difference(&new) {
            links.entry(*id).or_default().0.push(edge);
        }
        for id in new.difference(&old) {
            links.entry(*id).or_default().1.push(edge);
        }
    }
    for (id, (detach, attach)) in links {
        if let std::collections::btree_map::Entry::Vacant(slot) = changes.entry(id) {
            let was = object(ctx, board.id, id)?;
            slot.insert(Delta {
                before: Some(was.clone()),
                after: was,
            });
        }
        let target = &mut changes
            .get_mut(&id)
            .ok_or_else(|| not_found("anchor"))?
            .after;
        let invalid_target = !target.kind.anchor() || (!target.alive() && !attach.is_empty());
        if invalid_target {
            return Err(stale(format!("cannot attach to object {id}")));
        }
        let count = target
            .links()
            .checked_sub(detach.len() as u64)
            .and_then(|n| n.checked_add(attach.len() as u64))
            .ok_or_else(|| wrong_state("inconsistent link count"))?;
        target.write(Cell {
            value: Value::Links(count),
            origin: board.change,
            version: board.change,
        });
    }
    if let Reason::Undo(number) = reason {
        for delta in changes.values() {
            let o = &delta.after;
            let created = o.cell(Field::Life).is_some_and(|c| c.origin == *number);
            let removing = created && !o.alive() && o.links() != 0;
            if removing {
                return Err(stale(format!("another connection needs object {}", o.id)));
            }
        }
    }
    Ok(())
}

fn words(s: &str) -> BTreeSet<String> {
    s.split_whitespace().map(str::to_lowercase).collect()
}

fn reindex(ctx: &ExecCtx, board: u64, delta: &Delta) {
    let old = delta.before.as_ref().filter(|o| o.alive());
    let new = delta.after.alive().then_some(&delta.after);
    let id = delta.after.id;
    let from = targets(old);
    let to = targets(new);
    for target in from.difference(&to) {
        ATTACHED.remove(ctx, &(board, *target, id));
    }
    for target in to.difference(&from) {
        ATTACHED.insert(ctx, &(board, *target, id));
    }
    let before = old.map(Object::text).unwrap_or_default();
    let after = new.map(Object::text).unwrap_or_default();
    if before != after {
        for word in words(before) {
            WORDS.remove(ctx, &(board, word, id));
        }
        for word in words(after) {
            WORDS.insert(ctx, &(board, word, id));
        }
    }
    let from = old.and_then(Object::group);
    let to = new.and_then(Object::group);
    if from != to {
        if let Some(group) = from {
            GROUPS.remove(ctx, &(board, group.to_owned(), id));
        }
        if let Some(group) = to {
            GROUPS.insert(ctx, &(board, group.to_owned(), id));
        }
    }
    match (old, new) {
        (None, Some(_)) => VISIBLE.insert(ctx, &(board, id)),
        (Some(_), None) => VISIBLE.remove(ctx, &(board, id)),
        _ => {}
    }
}

pub(crate) fn publish(
    ctx: &ExecCtx,
    board: Board,
    by: u64,
    request: &str,
    reason: Reason,
    changes: Changes,
) -> Receipt {
    let id = board.id;
    let number = board.change;
    let change = Change {
        number,
        by,
        request: request.to_owned(),
        reason,
        objects: changes.len() as u64,
        title: (board.titled == number).then(|| board.title.clone()),
    };
    for (i, (key, delta)) in changes.into_iter().enumerate() {
        reindex(ctx, id, &delta);
        OBJECTS.put(ctx, &(id, key), &delta.after);
        DELTAS.put(ctx, &(id, number, i as u64), &delta);
    }
    CHANGES.put(ctx, &(id, number), &change);
    BOARDS.put(ctx, &id, &board);
    Receipt {
        board: id,
        change: number,
        added: Vec::new(),
    }
}
