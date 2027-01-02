//! A gesture has one owner until release or cancellation; commits carry its starting revision.
use crate::scene::{Camera, Scene, Selection, between, minus};
use crate::shortcuts;
use borsh::{BorshDeserialize, BorshSerialize};
use sketch_contract::{Action, Area, End, Field, Guard, Kind, Point, Side, Value};
use std::collections::BTreeMap;
use view::{CursorStyle, Shortcut};

/// A box, and the side of it whose dot leads on.
pub type Dot = (u64, Side);

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Hand,
    Draw(Kind),
    Erase,
}

pub const TOOLS: &[(Tool, &str, Shortcut)] = &[
    (Tool::Select, "mouse-pointer-2", shortcuts::SELECT),
    (Tool::Hand, "hand", shortcuts::HAND),
    (Tool::Draw(Kind::Stroke), "pencil", shortcuts::DRAW),
    (Tool::Erase, "eraser", shortcuts::ERASER),
    (Tool::Draw(Kind::Arrow), "arrow-up-right", shortcuts::ARROW),
    (Tool::Draw(Kind::Text), "type", shortcuts::TEXT),
    (Tool::Draw(Kind::Note), "sticky-note", shortcuts::NOTE),
    (Tool::Draw(Kind::Rectangle), "square", shortcuts::RECTANGLE),
    (Tool::Draw(Kind::Ellipse), "circle", shortcuts::ELLIPSE),
    (Tool::Draw(Kind::Diamond), "diamond", shortcuts::DIAMOND),
    (Tool::Draw(Kind::Line), "minus", shortcuts::LINE),
];

pub fn turned(area: Area, from: i32, start: Point, at: Point) -> i32 {
    let c = crate::scene::middle(area);
    let angle = |p: Point| ((p.y - c.y) as f64).atan2((p.x - c.x) as f64).to_degrees();
    let by = ((angle(at) - angle(start)) * 1000.).round() as i64;
    (i64::from(from) + by).rem_euclid(360_000) as i32
}

#[derive(Default, Clone, BorshSerialize, BorshDeserialize)]
pub struct Batch {
    pub actions: Vec<Action>,
    /// What a draft an earlier view left on this device was checked against; none is added now.
    pub guards: Vec<Guard>,
}

impl Batch {
    /// Asks for the choices `object` does not hold in `scene` yet, and for none once it is gone.
    pub fn put(&mut self, scene: &Scene, object: u64, mut values: Vec<Value>) {
        let Some(held) = scene.objects.get(&object) else {
            return;
        };
        values.retain(|value| held.value(value.field()) != Some(value));
        if !values.is_empty() {
            self.actions.push(Action::Put { object, values });
        }
    }
    pub fn delete(ids: &Selection, since: u64) -> Self {
        let actions = ids
            .iter()
            .map(|object| Action::Delete {
                object: *object,
                since,
            })
            .collect();
        Self {
            actions,
            guards: Vec::new(),
        }
    }
    pub fn joined(kind: Kind, from: End, to: End, style: &[Value]) -> Self {
        let mut batch = Self::default();
        let mut values = vec![Value::Start(from), Value::End(to)];
        values.extend(style.iter().filter(|v| kind.takes(v)).cloned());
        batch.actions.push(Action::Add {
            name: "shape".into(),
            kind,
            values,
            points: Vec::new(),
        });
        batch
    }
    pub fn grow_by(scene: &Scene, ids: &Selection, by: [i32; 2]) -> Self {
        let mut batch = Self::default();
        let side = |side: u32, by: i32| side.saturating_add_signed(by).max(1);
        for id in ids {
            let Some(area) = scene.objects.get(id).and_then(|object| object.area()) else {
                continue;
            };
            let area = Area {
                width: side(area.width, by[0]),
                height: side(area.height, by[1]),
                ..area
            };
            batch.put(scene, *id, vec![Value::Area(area)]);
        }
        batch
    }
    pub fn move_by(scene: &Scene, ids: &Selection, delta: Point) -> Self {
        let mut batch = Self::default();
        for id in ids {
            let Some(obj) = scene.objects.get(id) else {
                continue;
            };
            if let Some(area) = obj.area() {
                let to = area.origin.shift(delta);
                if to != area.origin {
                    batch.actions.push(Action::Move { object: *id, to });
                }
                continue;
            }
            let mut values = Vec::new();
            for cell in &obj.cells {
                match cell.value {
                    Value::Start(End::Free(p)) => {
                        values.push(Value::Start(End::Free(p.shift(delta))))
                    }
                    Value::End(End::Free(p)) => values.push(Value::End(End::Free(p.shift(delta)))),
                    _ => {}
                }
            }
            batch.put(scene, *id, values);
        }
        batch
    }
}

pub enum Drag {
    Pan(Camera),
    Ink(Vec<Point>),
    Box(Kind),
    Join(Kind, End),
    Move(Selection),
    Resize(u64, Point),
    Rotate(u64, i32),
    Reconnect(u64, Field),
    Next(Dot),
    Erase(Selection),
    Marquee(Selection),
}
/// What tells one step of a gesture from the next: where it began, where it is, how many it holds.
pub type Bend = (Point, Point, usize);
pub struct Gesture {
    pub drag: Drag,
    pub since: u64,
    pub start: Point,
    pub at: Point,
}

/// The hand over the paper: the tool it holds, what it is doing and what it is over.
#[derive(Default)]
pub struct Hand {
    pub tool: Tool,
    pub locked: bool,
    pub multi: bool,
    pub space: bool,
    pub gesture: Option<Gesture>,
    pub join: Option<Gesture>,
    pub hover: Option<u64>,
    pub grip: Option<CursorStyle>,
    /// The box whose dots are shown, and the dot under the pointer.
    pub near: Option<u64>,
    pub dot: Option<Dot>,
    /// Whether the last press made a box, so that a second one right after it opens nothing else.
    pub has_made: bool,
}

impl Hand {
    pub fn gestures(&mut self) -> impl Iterator<Item = &mut Gesture> {
        self.gesture.iter_mut().chain(self.join.iter_mut())
    }
    /// Whether nothing on the board follows the hand, as before a press has moved.
    pub fn is_still(&self) -> bool {
        self.gesture.as_ref().is_none_or(|g| !g.has_moved())
    }
    pub fn leaves(&mut self) {
        (self.hover, self.near, self.dot) = (None, None, None);
    }
}

pub fn handle(scene: &Scene, ids: &Selection, p: Point, r: i32) -> Option<Drag> {
    if ids.len() != 1 {
        return None;
    }
    let id = *ids.first()?;
    let object = scene.objects.get(&id)?;
    let near = |a: Point, p: Point| {
        a.x.abs_diff(p.x) <= r.unsigned_abs() && a.y.abs_diff(p.y) <= r.unsigned_abs()
    };
    if let Some((a, b)) = scene.line(object) {
        if near(a, p) {
            return Some(Drag::Reconnect(id, Field::Start));
        }
        return near(b, p).then_some(Drag::Reconnect(id, Field::End));
    }
    let area = object.area()?;
    let p = scene.local(id, p);
    let close = |a: Point| near(a, p);
    let lo = area.origin;
    let hi = area.corner();
    let off = r.saturating_mul(2);
    let knob = Point {
        x: hi.x.saturating_add(off),
        y: lo.y.saturating_sub(off),
    };
    if close(knob) {
        return Some(Drag::Rotate(id, object.rotation()));
    }
    for x in [lo.x, hi.x] {
        for y in [lo.y, hi.y] {
            if close(Point { x, y }) {
                return Some(Drag::Resize(
                    id,
                    Point {
                        x: if x == lo.x { hi.x } else { lo.x },
                        y: if y == lo.y { hi.y } else { lo.y },
                    },
                ));
            }
        }
    }
    None
}

impl Gesture {
    pub fn held(&self) -> Vec<u64> {
        match &self.drag {
            Drag::Move(ids) | Drag::Erase(ids) => ids.iter().copied().collect(),
            Drag::Resize(id, _) | Drag::Rotate(id, _) | Drag::Reconnect(id, _) => vec![*id],
            Drag::Pan(_)
            | Drag::Ink(_)
            | Drag::Box(_)
            | Drag::Join(..)
            | Drag::Next(_)
            | Drag::Marquee(_) => vec![],
        }
    }
    pub fn has_moved(&self) -> bool {
        self.start != self.at
    }
    /// Whether the hand at `p` has gone no further than one that only presses.
    pub fn is_a_press(&self, p: Point, r: i32) -> bool {
        let is_free = matches!(
            self.drag,
            Drag::Pan(_) | Drag::Ink(_) | Drag::Erase(_) | Drag::Marquee(_)
        );
        let off = minus(p, self.start);
        let far = off.x.unsigned_abs().max(off.y.unsigned_abs());
        !is_free & (far <= r.unsigned_abs() / 2)
    }
    /// What it changes of how the board is drawn; nothing as long as it is a press.
    pub fn bending(&self) -> Option<&Drag> {
        let is_bent = self.has_moved() | matches!(self.drag, Drag::Erase(_));
        is_bent.then_some(&self.drag)
    }
    /// The ends of the line it draws.
    pub fn joins(&self, scene: &Scene) -> Option<(End, End)> {
        let Drag::Join(_, first) = &self.drag else {
            return None;
        };
        let held = first.bound().filter(|id| scene.objects.contains_key(id));
        let first = match held {
            Some(id) => scene.end_on(id, self.start, self.at),
            None => first.clone(),
        };
        Some((first, scene.end_at(self.at, self.start)))
    }
    pub fn bend(&self) -> Option<Bend> {
        let held = self.held().len();
        let at = match self.drag {
            Drag::Erase(_) => self.start,
            _ => self.at,
        };
        (held > 0).then_some((self.start, at, held))
    }
    pub fn motion(&mut self, p: Point, scene: &Scene, r: i32) {
        if p == self.at {
            return;
        }
        self.at = p;
        match &mut self.drag {
            Drag::Resize(id, _) if p != self.start => self.at = scene.local(*id, p),
            Drag::Ink(points) => points.push(p),
            Drag::Erase(ids) => {
                if let Some(id) = scene.hit(p, r) {
                    ids.insert(id);
                }
            }
            _ => {}
        }
    }
    pub fn release(self, scene: &Scene, style: &[Value], default_size: [u32; 2]) -> Batch {
        let joined = self.joins(scene);
        let Self {
            start,
            at,
            since,
            drag,
        } = self;
        let mut batch = Batch::default();
        let mut values = Vec::new();
        let mut points = Vec::new();
        let kind = match drag {
            Drag::Pan(_) | Drag::Marquee(_) | Drag::Next(_) => return batch,
            Drag::Move(ids) => {
                return if start == at {
                    batch
                } else {
                    Batch::move_by(scene, &ids, minus(at, start))
                };
            }
            Drag::Erase(ids) => return Batch::delete(&ids, since),
            Drag::Resize(object, fixed) => {
                if start != at {
                    batch.put(scene, object, vec![Value::Area(between(fixed, at))]);
                }
                return batch;
            }
            Drag::Rotate(object, from) => {
                let area = scene
                    .objects
                    .get(&object)
                    .and_then(sketch_contract::Object::area);
                if let Some(area) = area.filter(|_| start != at) {
                    let to = turned(area, from, start, at);
                    batch.put(scene, object, vec![Value::Rotation(to)]);
                }
                return batch;
            }
            Drag::Reconnect(object, field) => {
                let end = scene.reconnected(object, field, at);
                let value = if field == Field::Start {
                    Value::Start(end)
                } else {
                    Value::End(end)
                };
                batch.put(scene, object, vec![value]);
                return batch;
            }
            Drag::Box(kind) => {
                let rect = if start == at {
                    Area {
                        origin: start,
                        width: default_size[0],
                        height: default_size[1],
                    }
                } else {
                    between(start, at)
                };
                values.push(Value::Area(rect));
                kind
            }
            Drag::Join(kind, _) => {
                let Some((first, last)) = joined else {
                    return batch;
                };
                return Batch::joined(kind, first, last, style);
            }
            Drag::Ink(path) => {
                let mut area = between(start, start);
                for p in &path {
                    area = crate::scene::enclose(area, between(*p, *p));
                }
                values.push(Value::Area(area));
                points = path.into_iter().map(|p| minus(p, area.origin)).collect();
                Kind::Stroke
            }
        };
        values.extend(style.iter().filter(|v| kind.takes(v)).cloned());
        batch.actions.push(Action::Add {
            name: "shape".into(),
            kind,
            values,
            points,
        });
        batch
    }
}

pub fn duplicate(scene: &Scene, ids: &Selection, by: Point, nonce: &str) -> Batch {
    let mut batch = Batch::default();
    let mut groups = BTreeMap::new();
    for id in ids {
        let Some(object) = scene.objects.get(id) else {
            continue;
        };
        let mut values = Vec::new();
        for cell in &object.cells {
            let mut value = cell.value.clone();
            match &mut value {
                Value::Life(_) | Value::Links(_) => continue,
                Value::Group(Some(group)) => {
                    let next = groups.len();
                    *group = groups
                        .entry(group.clone())
                        .or_insert_with(|| format!("{nonce}:{next}"))
                        .clone();
                }
                Value::Area(area) => area.origin = area.origin.shift(by),
                Value::Start(end) | Value::End(end) => {
                    if let Some(anchor) = end.bound().filter(|n| ids.contains(n)) {
                        if let End::Bound { target, .. } = end {
                            *target = sketch_contract::Target::New(anchor.to_string())
                        }
                    } else if let Some(p) = scene.point(end) {
                        *end = End::Free(p.shift(by));
                    }
                }
                _ => {}
            }
            values.push(value);
        }
        batch.actions.push(Action::Add {
            name: id.to_string(),
            kind: object.kind,
            values,
            points: scene.ink.get(id).cloned().unwrap_or_default(),
        });
    }
    batch
}
