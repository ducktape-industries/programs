//! Pending gestures project over committed objects. Only their own change can advance the fields
//! a dependent gesture saw.
use crate::{
    gesture::Batch,
    scene::{Scene, Selection},
};
use sketch::{
    Action, Cell, Edit, End, Field, Guard, Object, Op, Reversal, Snapshot, Target, Value,
};
use std::collections::{BTreeMap, BTreeSet};

type Versions = BTreeMap<(u64, Field), u64>;
#[derive(Default)]
pub struct Basis {
    pub since: u64,
    pub ids: Selection,
    pub waiting: BTreeSet<String>,
    pub failed: bool,
    versions: Versions,
}

pub struct Settlement {
    pub request: String,
    pub aliases: BTreeMap<u64, u64>,
    change: Option<u64>,
    changed: Option<Versions>,
}
impl Settlement {
    pub fn version(&self, id: u64, field: Field, since: u64) -> u64 {
        self.changed
            .as_ref()
            .and_then(|map| map.get(&(id, field)))
            .copied()
            .unwrap_or(since)
    }
    pub fn id(&self, id: &mut u64) {
        if let Some(n) = self.aliases.get(id) {
            *id = *n;
        }
    }
    pub fn selection(&self, ids: &mut Selection) {
        for (temp, id) in &self.aliases {
            if ids.remove(temp) {
                ids.insert(*id);
            }
        }
    }
    pub fn end(&self, end: &mut End) {
        if let End::Bound {
            target: Target::Object(id),
            ..
        } = end
        {
            self.id(id)
        }
    }
    fn batch(&self, batch: &mut Batch) {
        for g in &mut batch.guards {
            self.id(&mut g.object)
        }
        for a in &mut batch.actions {
            let fields = match a {
                Action::Add { values, .. } => values,
                Action::Set { object, values, .. } => {
                    self.id(object);
                    values
                }
                Action::Delete { object, .. } => {
                    self.id(object);
                    continue;
                }
                Action::Rename { .. } => continue,
            };
            for v in fields {
                if let Value::Start(end) | Value::End(end) = v {
                    self.end(end)
                }
            }
        }
    }
}

impl Basis {
    pub fn settle(&mut self, s: &Settlement) {
        if !self.waiting.remove(&s.request) {
            return;
        }
        s.selection(&mut self.ids);
        match &s.changed {
            Some(versions) => {
                for (&key, &number) in versions {
                    if self.ids.contains(&key.0) {
                        self.versions.insert(key, number);
                    }
                }
            }
            None => self.failed = true,
        }
    }
    fn version(&self, id: u64, field: Field, since: u64) -> u64 {
        self.versions
            .get(&(id, field))
            .copied()
            .unwrap_or(since)
            .max(since)
    }
    pub fn guards(&self, scene: &Scene) -> Vec<Guard> {
        let mut guards = Vec::new();
        for &id in &self.ids {
            let fields = scene
                .objects
                .get(&id)
                .map(|o| o.cells.iter().map(|c| c.value.field()).collect())
                .unwrap_or_default();
            self.guard(id, fields, self.since, &mut guards);
        }
        guards
    }
    fn guard(&self, id: u64, fields: Vec<Field>, since: u64, out: &mut Vec<Guard>) -> u64 {
        let mut buckets: BTreeMap<u64, Vec<Field>> = BTreeMap::new();
        if fields.is_empty() {
            buckets.insert(since, vec![]);
        }
        for f in fields {
            buckets
                .entry(self.version(id, f, since))
                .or_default()
                .push(f);
        }
        let last = buckets.last_key_value().map(|(n, _)| *n).unwrap_or(since);
        out.extend(buckets.into_iter().map(|(since, fields)| Guard {
            object: id,
            fields,
            since,
        }));
        last
    }
    fn edit(&self, board: u64, batch: &Batch, scene: &Scene) -> Edit {
        let mut guards = Vec::new();
        let mut actions = batch.actions.clone();
        let all = |id: &u64| {
            scene
                .objects
                .get(id)
                .map(|o| o.cells.iter().map(|c| c.value.field()).collect::<Vec<_>>())
                .unwrap_or_default()
        };
        for g in &batch.guards {
            let fields = if g.fields.is_empty() {
                all(&g.object)
            } else {
                g.fields.clone()
            };
            self.guard(g.object, fields, g.since, &mut guards);
        }
        for a in &mut actions {
            match a {
                Action::Set {
                    object,
                    since,
                    values,
                } => {
                    *since = self.guard(
                        *object,
                        values.iter().map(Value::field).collect(),
                        *since,
                        &mut guards,
                    )
                }
                Action::Delete { object, since } => {
                    *since = self.guard(*object, all(object), *since, &mut guards)
                }
                _ => {}
            }
        }
        Edit {
            board,
            actions,
            guards,
        }
    }
}

#[derive(Default, PartialEq)]
pub enum Status {
    #[default]
    Waiting,
    Sent,
    Applied,
}
#[derive(Default)]
pub struct Draft {
    pub request: String,
    pub batch: Batch,
    pub reverse: Option<Reversal>,
    undoes: Option<String>,
    pub basis: Basis,
    pub status: Status,
    pub names: Vec<(String, u64)>,
    touched: Selection,
}
impl Draft {
    fn project(&self, scene: &mut Scene) {
        let mut rows = Vec::new();
        for action in &self.batch.actions {
            let (mut object, values, ink) = match action {
                Action::Add {
                    name,
                    kind,
                    values,
                    points,
                } => {
                    let Some((_, id)) = self.names.iter().find(|(key, _)| key == name) else {
                        continue;
                    };
                    let object = Object {
                        id: *id,
                        kind: *kind,
                        points: points.len() as u64,
                        cells: vec![local(Value::Life(true))],
                    };
                    (object, values.as_slice(), points.clone())
                }
                Action::Set { object, values, .. } => {
                    let Some(o) = scene.objects.get(object) else {
                        continue;
                    };
                    (o.clone(), values.as_slice(), vec![])
                }
                Action::Delete { object, .. } => {
                    let Some(o) = scene.objects.get(object) else {
                        continue;
                    };
                    let mut removed = o.clone();
                    removed.write(local(Value::Life(false)));
                    (removed, &[][..], vec![])
                }
                Action::Rename { .. } => continue,
            };
            for value in values {
                let mut v = value.clone();
                if let Value::Start(End::Bound { target, .. })
                | Value::End(End::Bound { target, .. }) = &mut v
                {
                    let key = match target {
                        Target::New(name) => self.names.iter().find(|(k, _)| k == name),
                        Target::Object(_) => None,
                    };
                    if let Some((_, id)) = key {
                        *target = Target::Object(*id);
                    }
                }
                object.write(local(v));
            }
            rows.push(Snapshot {
                object,
                ink,
                detached: vec![],
            });
        }
        scene.apply(rows);
    }
}
fn local(value: Value) -> Cell {
    Cell {
        value,
        version: 0,
        origin: 0,
    }
}

#[derive(Default)]
pub struct Paper {
    pub scene: Scene,
    pub pending: Vec<Draft>,
    originals: BTreeMap<u64, Option<Object>>,
    allocated: u64,
}
impl Paper {
    pub fn freeze(&self, ids: Selection, since: u64) -> Basis {
        let waiting = self
            .pending
            .iter()
            .filter(|d| !d.touched.is_disjoint(&ids))
            .map(|d| d.request.clone())
            .collect();
        Basis {
            ids,
            since,
            waiting,
            ..Basis::default()
        }
    }
    pub fn stage(&mut self, request: String, batch: Batch, since: u64) -> Selection {
        let mut reads: Selection = batch.guards.iter().map(|g| g.object).collect();
        let mut touched = Selection::new();
        let mut names = Vec::new();
        for a in &batch.actions {
            let values = match a {
                Action::Add { name, values, .. } => {
                    let id = u64::MAX - self.allocated;
                    self.allocated += 1;
                    names.push((name.clone(), id));
                    touched.insert(id);
                    values
                }
                Action::Set { object, values, .. } => {
                    reads.insert(*object);
                    touched.insert(*object);
                    values
                }
                Action::Delete { object, .. } => {
                    reads.insert(*object);
                    touched.insert(*object);
                    continue;
                }
                Action::Rename { .. } => continue,
            };
            for v in values {
                let id = match v {
                    Value::Start(end) | Value::End(end) => end.bound(),
                    _ => None,
                };
                if let Some(id) = id {
                    reads.insert(id);
                    touched.insert(id);
                }
            }
        }
        for id in touched.clone() {
            if let Some(obj) = self.scene.objects.get(&id) {
                touched.extend(obj.ends().filter_map(End::bound));
            }
        }
        let basis = self.freeze(reads, since);
        let added = names.iter().map(|(_, n)| *n).collect();
        let d = Draft {
            request,
            batch,
            basis,
            names,
            touched,
            ..Draft::default()
        };
        for id in &d.touched {
            self.originals
                .entry(*id)
                .or_insert_with(|| self.scene.objects.get(id).cloned());
        }
        d.project(&mut self.scene);
        self.pending.push(d);
        added
    }
    pub fn reverse(&mut self, request: String, action: Reversal) {
        self.pending.push(Draft {
            request,
            reverse: Some(action),
            ..Draft::default()
        });
    }
    pub fn undo_last(&mut self, request: String) -> bool {
        let Some(last) = self.pending.last().map(|d| d.request.clone()) else {
            return false;
        };
        self.pending.push(Draft {
            request,
            undoes: Some(last.clone()),
            basis: Basis {
                waiting: BTreeSet::from([last]),
                ..Basis::default()
            },
            ..Draft::default()
        });
        true
    }
    fn restore(&mut self) {
        let mut rows = Vec::new();
        for (id, before) in std::mem::take(&mut self.originals) {
            if let Some(object) = before {
                rows.push(Snapshot {
                    object,
                    ink: vec![],
                    detached: vec![],
                });
            } else if let Some(mut object) = self.scene.objects.get(&id).cloned() {
                object.write(local(Value::Life(false)));
                rows.push(Snapshot {
                    object,
                    ink: vec![],
                    detached: vec![],
                });
                self.scene.ink.remove(&id);
            }
        }
        self.scene.apply(rows);
        for draft in &self.pending {
            for (_, id) in &draft.names {
                self.scene.forget(*id);
            }
        }
    }
    fn project(&mut self) {
        for d in &self.pending {
            for id in &d.touched {
                self.originals
                    .entry(*id)
                    .or_insert_with(|| self.scene.objects.get(id).cloned());
            }
            d.project(&mut self.scene);
        }
    }
    pub fn ready(&mut self, board: u64) -> Vec<(String, Op)> {
        if !self
            .pending
            .iter()
            .any(|d| d.status == Status::Waiting && d.basis.waiting.is_empty())
        {
            return vec![];
        }
        self.restore();
        let mut sends = vec![];
        for d in &mut self.pending {
            let blocked =
                d.status != Status::Waiting || !d.basis.waiting.is_empty() || d.basis.failed;
            if blocked {
                continue;
            }
            d.status = Status::Sent;
            let request = d.request.clone();
            let op = match &d.reverse {
                Some(action) => Op::Reverse {
                    board,
                    request: request.clone(),
                    action: action.clone(),
                },
                None => Op::Edit {
                    request: request.clone(),
                    edit: d.basis.edit(board, &d.batch, &self.scene),
                },
            };
            sends.push((request, op));
        }
        self.project();
        sends
    }
    fn finish(&mut self, index: usize, result: Option<(u64, &[Snapshot])>) -> (Settlement, Draft) {
        let d = self.pending.remove(index);
        let mut aliases = BTreeMap::new();
        let changed = result.map(|(seq, rows)| {
            let added = rows
                .iter()
                .map(|r| &r.object)
                .filter(|o| o.alive() && o.cell(Field::Life).is_some_and(|c| c.origin == seq))
                .map(|o| o.id);
            aliases.extend(d.names.iter().map(|(_, id)| *id).zip(added));
            let mut changes = Versions::new();
            for row in rows {
                for c in &row.object.cells {
                    if c.version == seq {
                        changes.insert((row.object.id, c.value.field()), seq);
                    }
                }
            }
            changes
        });
        let s = Settlement {
            request: d.request.clone(),
            aliases,
            change: result.map(|(seq, _)| seq),
            changed,
        };
        for next in &mut self.pending {
            if next.undoes.as_ref() == Some(&s.request) {
                next.reverse = s.change.map(Reversal::Specific);
            }
            next.basis.settle(&s);
            s.batch(&mut next.batch);
            s.selection(&mut next.touched);
        }
        (s, d)
    }
    pub fn reject(&mut self, key: &str) -> Vec<(Settlement, Draft)> {
        let Some(i) = self.pending.iter().position(|d| d.request == key) else {
            return vec![];
        };
        self.restore();
        let mut rejected = vec![self.finish(i, None)];
        while let Some(i) = self.pending.iter().position(|d| d.basis.failed) {
            rejected.push(self.finish(i, None));
        }
        self.project();
        rejected
    }
    pub fn install(&mut self, account: u64, packets: Vec<sketch::Packet>) -> Vec<Settlement> {
        self.restore();
        let mut settled = Vec::new();
        let mut rows = Vec::new();
        for packet in packets {
            let c = packet.change;
            rows.extend(packet.objects);
            if rows.len() as u64 != c.objects {
                continue;
            }
            if let Some(i) = self
                .pending
                .iter()
                .position(|d| c.by == account && d.request == c.request)
            {
                settled.push(self.finish(i, Some((c.number, &rows))).0);
            }
            for r in &rows {
                if !r.object.alive() {
                    self.scene.ink.remove(&r.object.id);
                }
            }
            self.scene.apply(rows.drain(..));
        }
        self.project();
        settled
    }
}
