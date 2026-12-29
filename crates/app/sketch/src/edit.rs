//! Committing a gesture: resolve its names, check the read set and write set, then publish
//! together.
use crate::{state::*, *};
use identity_contract::CallsAccount as _;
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
        return Err(invalid(
            "request is blank: give this op a name you have not used on any sketch, so one sent twice lands once",
        ));
    }
    if RECEIPTS.has(ctx, &(by, request.clone())) {
        return Err(already_exists(format!(
            "you sent a request named {request:?} before, so nothing was done now: Receipt answers what that one did, and a new action takes a new name"
        )));
    }
    let tick = next(CLOCK.get(ctx)?.unwrap_or_default())?;
    let creates = matches!(op, Op::Create { .. });
    let previous = match &op {
        Op::Create { .. } => None,
        Op::Edit { edit, .. } => TOUCHED.get(ctx, &(by, edit.board))?,
        Op::Reverse { board, .. } => TOUCHED.get(ctx, &(by, *board))?,
    };
    let receipt = match op {
        Op::Create { title, .. } => create(ctx, by, title)?,
        Op::Edit { edit, .. } => apply(ctx, by, &request, edit)?,
        Op::Reverse { board, action, .. } => {
            history::reverse(ctx, by, &request, read::board(ctx, board)?, action)?
        }
    };
    let wrote = creates || receipt.change != 0;
    if wrote {
        if let Some(was) = previous {
            MINE.remove(ctx, &(by, was, receipt.board));
        }
        CLOCK.put(ctx, &tick);
        let newest_first = u64::MAX - tick;
        MINE.insert(ctx, &(by, newest_first, receipt.board));
        TOUCHED.put(ctx, &(by, receipt.board), &newest_first);
    }
    RECEIPTS.put(ctx, &(by, request), &receipt);
    ctx.set_return_data(abi::encode(&receipt));
    Ok(())
}

fn create(ctx: &ExecCtx, by: u64, title: String) -> Result<Receipt, Error> {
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
    crate::workspace::made(ctx, id, by);
    Ok(Receipt {
        board: id,
        change: 0,
        added: Vec::new(),
    })
}

pub(crate) fn object(ctx: &QueryCtx, board: u64, id: u64) -> Result<Object, Error> {
    OBJECTS.get(ctx, &(board, id))?.ok_or_else(|| {
        not_found(format!(
            "sketch {board} has no object {id}: Objects lists the ones it has"
        ))
    })
}

/// The account that made a change of a board, as a refusal names it.
pub(crate) fn author(ctx: &QueryCtx, board: u64, change: u64) -> Result<String, Error> {
    ctx.called(read::change(ctx, board, change)?.by)
}

fn standing(ctx: &QueryCtx, board: u64, obj: &Object) -> Result<(), Error> {
    if obj.alive() {
        return Ok(());
    }
    let deleted = obj.cell(Field::Life).map_or(0, |life| life.version);
    let who = author(ctx, board, deleted)?;
    Err(stale(format!(
        "{who} deleted object {} at change {deleted}",
        obj.id
    )))
}

fn unchanged<'a>(
    ctx: &QueryCtx,
    board: u64,
    obj: &Object,
    since: u64,
    cells: impl IntoIterator<Item = &'a Cell>,
) -> Result<(), Error> {
    let Some(newer) = cells.into_iter().find(|cell| cell.version > since) else {
        return Ok(());
    };
    let (id, version) = (obj.id, newer.version);
    let who = author(ctx, board, version)?;
    Err(stale(match newer.value.field() {
        Field::Life => format!("{who} brought object {id} back at change {version}"),
        field => format!(
            "{who} changed the {} of object {id} at change {version}",
            field.words()
        ),
    }))
}

/// `deletes` are the objects the same edit deletes: one gone already is as that edit wants it.
pub(crate) fn guards(
    ctx: &QueryCtx,
    board: &Board,
    guards: &[Guard],
    deletes: &BTreeSet<u64>,
) -> Result<(), Error> {
    for guard in guards {
        past(board, guard.since)?;
        let obj = object(ctx, board.id, guard.object)?;
        let gone_already = !obj.alive() && deletes.contains(&obj.id);
        if gone_already {
            continue;
        }
        standing(ctx, board.id, &obj)?;
        let whole = guard.fields.is_empty();
        let guarded = obj.cells.iter().filter(|cell| {
            let field = cell.value.field();
            whole || field == Field::Life || guard.fields.contains(&field)
        });
        unchanged(ctx, board.id, &obj, guard.since, guarded)?;
    }
    Ok(())
}

fn past(board: &Board, since: u64) -> Result<(), Error> {
    if since > board.change {
        return Err(invalid(format!(
            "since {since} is past sketch {}'s last change, {}: name the change you read it at",
            board.id, board.change
        )));
    }
    Ok(())
}

fn resolve(value: &mut Value, names: &BTreeMap<String, u64>) -> Result<(), Error> {
    let (Value::Start(End::Bound { target, .. }) | Value::End(End::Bound { target, .. })) = value
    else {
        return Ok(());
    };
    if let Target::New(name) = target {
        let added = names.get(name).copied().ok_or_else(|| {
            invalid(format!(
                "no Add of this edit is named {name:?}: New points at an object the same edit adds, Object at one the sketch has"
            ))
        })?;
        *target = Target::Object(added);
    }
    Ok(())
}

fn validate(kind: Kind, value: &Value) -> Result<(), Error> {
    let field = value.field();
    if !kind.takes(value) {
        return Err(invalid(format!(
            "{kind:?} takes no {field:?}: a Line or an Arrow lies between its Start and End, any other kind in an Area, and Shade goes on a shape, a note or a text"
        )));
    }
    let wrong = match value {
        Value::Links(_) => Some("is counted by the sketch, never set"),
        Value::Life(_) => Some("is not set: Add makes an object and Delete takes it away"),
        Value::Area(area) => {
            let ends = area.origin.x.checked_add_unsigned(area.width).is_some()
                && area.origin.y.checked_add_unsigned(area.height).is_some();
            (!ends).then_some("ends past the largest coordinate")
        }
        Value::Weight(0) | Value::Size(0) => Some("is a multiplier of at least 1"),
        Value::Group(Some(key)) if key.is_empty() => Some("is null or a name, never blank"),
        _ => None,
    };
    match wrong {
        Some(wrong) => Err(invalid(format!("{field:?} {wrong}"))),
        None => Ok(()),
    }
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
            return Err(invalid(format!(
                "{field:?} is named twice for one object: give each field one value"
            )));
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
        return Err(invalid(match kind {
            Kind::Stroke => "a Stroke needs its points, at least one",
            _ => "only a Stroke has points: leave them empty for every other kind",
        }));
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
        return Err(invalid(format!(
            "{kind:?} needs {} among its values",
            match kind.connector() {
                true => "Start and End",
                false => "an Area",
            }
        )));
    }
    Ok(Delta {
        before: None,
        after,
    })
}

/// What one action on a standing object writes to it, or none where that already stands.
fn change(
    before: Object,
    values: Vec<Value>,
    seq: u64,
    names: &BTreeMap<String, u64>,
) -> Result<Option<Delta>, Error> {
    let mut after = before.clone();
    write(&mut after, values, seq, names)?;
    Ok((before != after).then_some(Delta {
        before: Some(before),
        after,
    }))
}

fn words_at(ctx: &QueryCtx, board: u64, obj: &Object, since: u64) -> Result<String, Error> {
    let mut seen = obj.clone();
    while let Some(newer) = seen.cell(Field::Text).filter(|cell| cell.version > since) {
        match read::delta_of(ctx, board, newer.version, obj.id)?.before {
            Some(before) => seen = before,
            None => return Ok(String::new()),
        }
    }
    Ok(seen.text().to_owned())
}

fn joined(
    ctx: &QueryCtx,
    board: u64,
    was: &Object,
    since: u64,
    mut values: Vec<Value>,
) -> Result<Vec<Value>, Error> {
    for value in &mut values {
        if let Value::Text(words) = value {
            let read = words_at(ctx, board, was, since)?;
            *words = both_edits::both(&read, was.text(), words);
        }
    }
    Ok(values)
}

fn set(
    ctx: &QueryCtx,
    board: &Board,
    id: u64,
    since: u64,
    values: Vec<Value>,
    seq: u64,
    names: &BTreeMap<String, u64>,
) -> Result<Option<Delta>, Error> {
    past(board, since)?;
    let was = object(ctx, board.id, id)?;
    standing(ctx, board.id, &was)?;
    let values = joined(ctx, board.id, &was, since, values)?;
    let Some(delta) = change(was.clone(), values, seq, names)? else {
        return Ok(None);
    };
    let written = delta.after.cells.iter().filter(|cell| {
        let guarded = cell.value.field() != Field::Text;
        guarded && cell.version == seq
    });
    let over = written.filter_map(|cell| was.cell(cell.value.field()));
    unchanged(ctx, board.id, &was, since, over)?;
    Ok(Some(delta))
}

fn put(
    ctx: &QueryCtx,
    board: &Board,
    id: u64,
    values: Vec<Value>,
    seq: u64,
    names: &BTreeMap<String, u64>,
) -> Result<Option<Delta>, Error> {
    if values.iter().any(|value| value.field() == Field::Text) {
        return Err(invalid(
            "a text goes by set, with the change it was read at, so nobody's words are written over unseen",
        ));
    }
    let was = object(ctx, board.id, id)?;
    standing(ctx, board.id, &was)?;
    change(was, values, seq, names)
}

fn place(
    ctx: &QueryCtx,
    board: &Board,
    id: u64,
    to: Point,
    seq: u64,
) -> Result<Option<Delta>, Error> {
    let was = object(ctx, board.id, id)?;
    standing(ctx, board.id, &was)?;
    let Some(area) = was.area() else {
        return Err(invalid(format!(
            "object {id} is a line or an arrow, placed by its ends: put its start and end"
        )));
    };
    let moved = Value::Area(Area { origin: to, ..area });
    change(was, vec![moved], seq, &BTreeMap::new())
}

fn delete(
    ctx: &QueryCtx,
    board: &Board,
    id: u64,
    since: u64,
    seq: u64,
) -> Result<Option<Delta>, Error> {
    past(board, since)?;
    let before = object(ctx, board.id, id)?;
    if !before.alive() {
        return Ok(None);
    }
    unchanged(ctx, board.id, &before, since, &before.cells)?;
    let mut after = before.clone();
    after.write(Cell {
        value: Value::Life(false),
        version: seq,
        origin: seq,
    });
    Ok(Some(Delta {
        before: Some(before),
        after,
    }))
}

fn renamed(ctx: &QueryCtx, board: &Board, title: &str, since: u64) -> Result<(), Error> {
    past(board, since)?;
    let written_over = board.titled > since && board.title != title;
    if !written_over {
        return Ok(());
    }
    let who = author(ctx, board.id, board.titled)?;
    Err(stale(format!(
        "{who} renamed the board “{}” at change {}",
        board.title, board.titled
    )))
}

fn once(slot: &mut Option<String>, title: String) -> Result<(), Error> {
    match slot.replace(title) {
        Some(_) => Err(invalid(
            "an edit names its sketch once: leave one Title or Rename in it",
        )),
        None => Ok(()),
    }
}

fn apply(ctx: &ExecCtx, by: u64, request: &str, edit: Edit) -> Result<Receipt, Error> {
    let mut board = read::board(ctx, edit.board)?;
    let deletes = edit.actions.iter().filter_map(|action| match action {
        Action::Delete { object, .. } => Some(*object),
        _ => None,
    });
    guards(ctx, &board, &edit.guards, &deletes.collect())?;
    if edit.actions.is_empty() {
        return Err(invalid("actions is empty: an edit holds at least one"));
    }
    let seq = next(board.change)?;
    let mut names = BTreeMap::new();
    for action in &edit.actions {
        if let Action::Add { name, .. } = action {
            board.last = next(board.last)?;
            let duplicate = names.insert(name.clone(), board.last).is_some();
            let bad_name = name.is_empty() || duplicate;
            if bad_name {
                return Err(invalid(format!(
                    "each Add takes a name of its own within the edit, not blank: {name:?} is not"
                )));
            }
        }
    }
    let mut title = None;
    let mut changes = Changes::new();
    let mut strokes = Vec::new();
    for action in edit.actions {
        let change = match action {
            Action::Title { title: after } => {
                once(&mut title, after)?;
                None
            }
            Action::Rename {
                title: after,
                since,
            } => {
                renamed(ctx, &board, &after, since)?;
                once(&mut title, after)?;
                None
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
                Some(delta)
            }
            Action::Set {
                object,
                since,
                values,
            } => set(ctx, &board, object, since, values, seq, &names)?,
            Action::Put { object, values } => put(ctx, &board, object, values, seq, &names)?,
            Action::Move { object, to } => place(ctx, &board, object, to, seq)?,
            Action::Delete { object, since } => delete(ctx, &board, object, since, seq)?,
        };
        let Some(change) = change else {
            continue;
        };
        let id = change.after.id;
        if changes.insert(id, change).is_some() {
            return Err(invalid(format!(
                "object {id} is in two actions of this edit: put all its changes in one"
            )));
        }
    }
    let title = title.filter(|after| *after != board.title);
    let stands = changes.is_empty() && title.is_none();
    if stands {
        return Ok(Receipt {
            board: board.id,
            change: 0,
            added: Vec::new(),
        });
    }
    board.change = seq;
    reconnect(ctx, &board, &mut changes, &Reason::Edit)?;
    history::push(ctx, board.id, by, seq)?;
    if let Some(after) = title {
        let written = Title {
            before: std::mem::replace(&mut board.title, after.clone()),
            origin: board.title_origin,
            after,
        };
        board.title_origin = seq;
        board.titled = seq;
        TITLES.put(ctx, &(board.id, seq), &written);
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

fn attachable(ctx: &QueryCtx, board: &Board, target: &Object) -> Result<(), Error> {
    let life = target.cell(Field::Life);
    let deleted_here = life.is_some_and(|life| life.version == board.change);
    let goes_now = deleted_here && !target.alive();
    if goes_now {
        return Err(invalid(format!(
            "object {} is deleted in this same edit: nothing attaches to it",
            target.id
        )));
    }
    standing(ctx, board.id, target)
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
                    match changes.get(&id) {
                        Some(delta) => attachable(ctx, board, &delta.after)?,
                        None => attachable(ctx, board, &object(ctx, board.id, id)?)?,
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
        if !target.kind.anchor() {
            return Err(invalid(format!(
                "object {id} is a {:?}: a connector attaches to a shape, a note or a text",
                target.kind
            )));
        }
        if !attach.is_empty() {
            attachable(ctx, board, target)?;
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
                return Err(stale(format!(
                    "undoing this takes object {} away, and a line drawn since ends on it: move that line first",
                    o.id
                )));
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
