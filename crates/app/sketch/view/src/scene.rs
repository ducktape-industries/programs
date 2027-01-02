//! Board geometry in document coordinates; a camera belongs to one reader.
pub mod align;
mod grid;
mod laid;

pub use laid::Rank;

use grid::Grid;
use laid::Laid;
use sketch_contract::{Area, End, Field, Kind, Object, Point, Side, Snapshot, Target};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use view::design;

pub type Selection = BTreeSet<u64>;

pub const SIDES: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];

const LEAST_SCALE_THAT_READS: f32 =
    (design::type_scale::Step::Secondary.pointer().size / design::ink::TEXT[0]) as f32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub pan: [f32; 2],
    pub scale: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: [0.; 2],
            scale: 1.,
        }
    }
}
impl Camera {
    pub fn screen(self, p: Point) -> [f32; 2] {
        [
            self.pan[0] + p.x as f32 * self.scale,
            self.pan[1] + p.y as f32 * self.scale,
        ]
    }
    pub fn paper(self, p: [f32; 2]) -> Point {
        Point {
            x: ((p[0] - self.pan[0]) / self.scale).round() as i32,
            y: ((p[1] - self.pan[1]) / self.scale).round() as i32,
        }
    }
    pub fn zoom(&mut self, p: [f32; 2], factor: f32) {
        let scale = self.scale * factor;
        let valid = scale.is_normal() && scale > 0.;
        if !valid {
            return;
        }
        let shift = std::array::from_fn(|i| p[i] - (p[i] - self.pan[i]) * factor);
        if shift.iter().all(|v| v.is_finite()) {
            self.pan = shift;
            self.scale = scale;
        }
    }
    pub fn fit(area: Area, size: [f32; 2], margin: f32) -> Self {
        let span = |v: f32, n: u32| (v - margin * 2.).max(1.) / n.max(1) as f32;
        let scale = span(size[0], area.width)
            .min(span(size[1], area.height))
            .min(1.);
        let center = middle(area);
        Self {
            pan: [
                size[0] / 2. - center.x as f32 * scale,
                size[1] / 2. - center.y as f32 * scale,
            ],
            scale,
        }
    }
    pub fn open(area: Area, first: Area, is_all: bool, size: [f32; 2], corner: [f32; 2]) -> Self {
        let [margin, _] = corner;
        let whole = Self::fit(area, size, margin);
        if whole.scale >= LEAST_SCALE_THAT_READS {
            return whole;
        }
        let [lo, hi, from, to] = [area.origin, area.corner(), first.origin, first.corner()]
            .map(|p| [p.x as f32, p.y as f32]);
        let pan = std::array::from_fn(|i| {
            let room = (size[i] - corner[i] - margin) / LEAST_SCALE_THAT_READS;
            let spare = room - (hi[i] - lo[i]);
            let start = match is_all & (spare > 0.) {
                true => lo[i] - spare / 2.,
                false => lo[i].max(to[i] - room).min(from[i]),
            };
            corner[i] - start * LEAST_SCALE_THAT_READS
        });
        Self {
            pan,
            scale: LEAST_SCALE_THAT_READS,
        }
    }
}

pub fn middle(area: Area) -> Point {
    let lo = area.origin;
    let hi = area.corner();
    Point {
        x: lo.x.midpoint(hi.x),
        y: lo.y.midpoint(hi.y),
    }
}
pub fn between(a: Point, b: Point) -> Area {
    Area {
        origin: Point {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
        },
        width: a.x.abs_diff(b.x),
        height: a.y.abs_diff(b.y),
    }
}
pub fn enclose(a: Area, b: Area) -> Area {
    let lo = between(a.origin, b.origin).origin;
    let hi = between(a.corner(), b.corner()).corner();
    between(lo, hi)
}
pub fn minus(a: Point, b: Point) -> Point {
    Point {
        x: a.x.saturating_sub(b.x),
        y: a.y.saturating_sub(b.y),
    }
}
pub fn overlap(a: Area, b: Area) -> bool {
    let high = a.corner();
    let other = b.corner();
    a.origin.x <= other.x && a.origin.y <= other.y && high.x >= b.origin.x && high.y >= b.origin.y
}
pub fn covers(a: Area, b: Area) -> bool {
    let (high, other) = (a.corner(), b.corner());
    a.origin.x <= b.origin.x && a.origin.y <= b.origin.y && high.x >= other.x && high.y >= other.y
}
fn and_a_quarter_around(area: Area) -> Area {
    let (x, y) = (area.width / 4, area.height / 4);
    let (lo, hi) = (area.origin, area.corner());
    let lo = Point {
        x: lo.x.saturating_sub_unsigned(x),
        y: lo.y.saturating_sub_unsigned(y),
    };
    let hi = Point {
        x: hi.x.saturating_add_unsigned(x),
        y: hi.y.saturating_add_unsigned(y),
    };
    between(lo, hi)
}
fn is_in_the_middle(area: Area, p: Point) -> bool {
    let off = minus(p, middle(area));
    let is_near = |off: i32, side: u32| off.unsigned_abs() <= side / 4;
    is_near(off.x, area.width) & is_near(off.y, area.height)
}
/// The side of `area`, turned by `rotation`, whose middle is nearest `p`.
pub fn side_nearest(area: Area, rotation: i32, p: Point) -> Side {
    let far = |side: &Side| d2(area.turned_site(*side, rotation), p);
    let nearest = SIDES.into_iter().min_by(|l, r| far(l).total_cmp(&far(r)));
    nearest.unwrap_or(Side::Top)
}
fn d2(a: Point, b: Point) -> f64 {
    let x = a.x as f64 - b.x as f64;
    let y = a.y as f64 - b.y as f64;
    x * x + y * y
}
fn near(p: Point, a: Point, b: Point, r: f64) -> bool {
    let dx = b.x as f64 - a.x as f64;
    let dy = b.y as f64 - a.y as f64;
    let t = (((p.x as f64 - a.x as f64) * dx + (p.y as f64 - a.y as f64) * dy) / d2(a, b).max(1.))
        .clamp(0., 1.);
    let x = a.x as f64 + dx * t - p.x as f64;
    let y = a.y as f64 + dy * t - p.y as f64;
    x * x + y * y <= r * r
}

#[derive(Default)]
pub struct Scene {
    pub objects: BTreeMap<u64, Object>,
    pub ink: BTreeMap<u64, Vec<Point>>,
    pub detached: BTreeMap<u64, Area>,
    groups: BTreeMap<String, Selection>,
    incoming: BTreeMap<u64, Selection>,
    bounds: BTreeMap<u64, Area>,
    reach: BTreeMap<u64, Area>,
    pub layers: BTreeSet<(i64, u64)>,
    pub order: Vec<u64>,
    left: BTreeSet<(i32, u64)>,
    right: BTreeSet<(i32, u64)>,
    top: BTreeSet<(i32, u64)>,
    bottom: BTreeSet<(i32, u64)>,
    grid: Grid,
    pub laid: Laid,
    pub last_change: u64,
}

fn drop_from<K: Ord + Clone>(index: &mut BTreeMap<K, Selection>, key: &K, id: u64) {
    if let Some(set) = index.get_mut(key) {
        set.remove(&id);
        if set.is_empty() {
            index.remove(key);
        }
    }
}

impl Scene {
    pub fn apply(&mut self, rows: impl IntoIterator<Item = Snapshot>) {
        let mut dirty = Selection::new();
        for Snapshot {
            object,
            ink,
            detached,
        } in rows
        {
            let id = object.id;
            dirty.insert(id);
            if object.alive() != self.objects.contains_key(&id) {
                match self.order.binary_search(&id) {
                    Ok(i) => {
                        self.order.remove(i);
                    }
                    Err(i) => self.order.insert(i, id),
                }
            }
            if let Some(ends) = self.incoming.get(&id) {
                dirty.extend(ends)
            }
            if let Some(was) = self.objects.remove(&id) {
                self.layers.remove(&(was.layer(), id));
                for other in was.ends().filter_map(End::bound) {
                    drop_from(&mut self.incoming, &other, id);
                }
                if let Some(g) = was.group() {
                    drop_from(&mut self.groups, &g.to_owned(), id);
                }
            }
            self.detached.extend(detached);
            if !ink.is_empty() {
                self.ink.insert(id, ink);
            }
            if object.alive() {
                self.detached.remove(&id);
                if let Some(g) = object.group() {
                    self.groups.entry(g.into()).or_default().insert(id);
                }
                for other in object.ends().filter_map(End::bound) {
                    self.incoming.entry(other).or_default().insert(id);
                }
                self.layers.insert((object.layer(), id));
                self.objects.insert(id, object);
            } else if let Some(area) = object.area() {
                self.detached.insert(id, area);
            }
        }
        for id in dirty {
            self.reindex(id);
            self.laid.put(id, self.rank(id));
        }
        self.last_change = laid::next_change();
    }
    fn rank(&self, id: u64) -> Option<Rank> {
        let over = self.laid.over?;
        let is_shown = overlap(*self.reach.get(&id)?, over);
        is_shown.then(|| (self.objects[&id].layer(), id))
    }
    pub fn show(&mut self, view: Area, scale: f32) {
        let is_zoomed = self.laid.scale != scale;
        let is_laid = self.laid.over.is_some_and(|over| covers(over, view));
        let stands = is_laid && !is_zoomed;
        if stands {
            return;
        }
        let over = match is_zoomed {
            true => view,
            false => and_a_quarter_around(view),
        };
        let shown = self.within(over).into_iter();
        let shown = shown.map(|id| (self.objects[&id].layer(), id)).collect();
        self.laid.lay(over, scale, &shown);
    }
    pub fn bound_to(&self, id: u64) -> impl Iterator<Item = u64> {
        self.incoming.get(&id).into_iter().flatten().copied()
    }
    pub fn forget(&mut self, id: u64) {
        self.ink.remove(&id);
        self.detached.remove(&id);
    }
    pub fn point(&self, end: &End) -> Option<Point> {
        end.position(|id| match self.objects.get(&id) {
            Some(o) => Some((o.area()?, o.rotation())),
            None => Some((*self.detached.get(&id)?, 0)),
        })
    }
    pub fn line(&self, object: &Object) -> Option<(Point, Point)> {
        let mut ends = object.ends();
        Some((self.point(ends.next()?)?, self.point(ends.next()?)?))
    }
    pub fn area(&self, id: u64) -> Option<Area> {
        self.bounds.get(&id).copied()
    }
    pub fn whole(&self) -> Option<Area> {
        Some(between(
            Point {
                x: self.left.first()?.0,
                y: self.top.first()?.0,
            },
            Point {
                x: self.right.last()?.0,
                y: self.bottom.last()?.0,
            },
        ))
    }
    pub fn first(&self) -> Option<Area> {
        let begins = self.whole()?.origin;
        let off = |area: &Area| d2(area.origin, begins);
        let areas = self.reach.values().copied();
        areas.min_by(|a, b| off(a).total_cmp(&off(b)))
    }
    pub fn group(&self, id: u64) -> Selection {
        self.objects
            .get(&id)
            .and_then(Object::group)
            .and_then(|k| self.groups.get(k))
            .cloned()
            .unwrap_or_else(|| Selection::from([id]))
    }
    pub fn with_their_groups(&self, ids: impl IntoIterator<Item = u64>) -> Selection {
        let mut all = Selection::new();
        for id in ids {
            if !all.contains(&id) {
                all.extend(self.group(id));
            }
        }
        all
    }
    pub fn covering(&self, ids: &Selection) -> Option<Area> {
        ids.iter().filter_map(|id| self.area(*id)).reduce(enclose)
    }
    pub fn local(&self, id: u64, p: Point) -> Point {
        match (self.objects.get(&id), self.bounds.get(&id)) {
            (Some(obj), Some(a)) if !obj.kind.connector() => a.turn(p, -obj.rotation()),
            _ => p,
        }
    }
    fn reindex(&mut self, id: u64) {
        self.bounds.remove(&id);
        if let Some(a) = self.reach.remove(&id) {
            self.left.remove(&(a.origin.x, id));
            self.right.remove(&(a.corner().x, id));
            self.top.remove(&(a.origin.y, id));
            self.bottom.remove(&(a.corner().y, id));
            self.grid.take(id, a);
        }
        let Some(o) = self.objects.get(&id) else {
            return;
        };
        let Some(a) = o
            .area()
            .or_else(|| self.line(o).map(|(a, b)| between(a, b)))
        else {
            return;
        };
        let turned = if o.kind.connector() { 0 } else { o.rotation() };
        let (lo, hi) = (a.origin, a.corner());
        let reach = [
            lo,
            Point { x: hi.x, y: lo.y },
            hi,
            Point { x: lo.x, y: hi.y },
        ]
        .map(|p| a.turn(p, turned))
        .into_iter()
        .map(|p| between(p, p))
        .reduce(enclose)
        .unwrap_or(a);
        self.bounds.insert(id, a);
        self.reach.insert(id, reach);
        self.left.insert((reach.origin.x, id));
        self.right.insert((reach.corner().x, id));
        self.top.insert((reach.origin.y, id));
        self.bottom.insert((reach.corner().y, id));
        self.grid.put(id, reach);
    }
    pub fn within(&self, area: Area) -> Vec<u64> {
        let mut ids = self.grid.whatever_may_touch(area);
        ids.retain(|id| overlap(self.reach[id], area));
        ids.sort_by_cached_key(|id| (self.objects[id].layer(), *id));
        ids
    }
    /// The boxes that reach into `area`, in no order, with how far each reaches.
    pub fn boxes(&self, area: Area) -> impl Iterator<Item = (u64, Area)> {
        let ids = self.grid.whatever_may_touch(area).into_iter();
        let boxes = ids.filter(|id| self.objects[id].kind.anchor());
        let boxes = boxes.map(|id| (id, self.reach[&id]));
        boxes.filter(move |(_, reach)| overlap(*reach, area))
    }
    /// The smallest box around `p`, so that one drawn around others hides none of them.
    pub fn box_at(&self, p: Point, is_one: impl Fn(&Object) -> bool) -> Option<u64> {
        let at = |p| between(p, p);
        let holds = |id: &u64| {
            let is_around = overlap(self.bounds[id], at(self.local(*id, p)));
            is_around & is_one(&self.objects[id])
        };
        let around = self.boxes(at(p)).map(|(id, _)| id).filter(holds);
        around.min_by_key(|id| {
            let Area { width, height, .. } = self.bounds[id];
            let size = u64::from(width) * u64::from(height);
            (size, Reverse((self.objects[id].layer(), *id)))
        })
    }
    /// Where a line ends that is let go of at `p`: at the side nearest `p`, or, in the middle of a box,
    /// at the one nearest `towards`.
    pub fn end_at(&self, p: Point, towards: Point) -> End {
        match self.box_at(p, |_| true) {
            Some(id) => self.end_on(id, p, towards),
            None => End::Free(p),
        }
    }
    pub fn end_on(&self, id: u64, p: Point, towards: Point) -> End {
        let placed = self.objects.get(&id).zip(self.area(id));
        let Some((object, area)) = placed else {
            return End::Free(p);
        };
        let nearest = match is_in_the_middle(area, self.local(id, p)) {
            true => towards,
            false => p,
        };
        End::Bound {
            target: Target::Object(id),
            side: side_nearest(area, object.rotation(), nearest),
        }
    }
    /// Where the end `field` of the line `id` comes to lie when it is let go of at `p`.
    pub fn reconnected(&self, id: u64, field: Field, p: Point) -> End {
        let line = self.objects.get(&id).and_then(|line| self.line(line));
        let other = line.map(|(start, end)| match field {
            Field::Start => end,
            _ => start,
        });
        self.end_at(p, other.unwrap_or(p))
    }
    /// How far `id` reaches as it is turned.
    pub fn reach(&self, id: u64) -> Option<Area> {
        self.reach.get(&id).copied()
    }
    pub fn reached(&self, ids: &Selection) -> Option<Area> {
        ids.iter().filter_map(|id| self.reach(*id)).reduce(enclose)
    }
    /// `area` moved right, or else down, until it lies `apart` from all that `is_in_the_way` there.
    pub fn past(
        &self,
        mut area: Area,
        is_rightwards: bool,
        apart: i32,
        is_in_the_way: impl Fn(u64) -> bool,
    ) -> Area {
        let along = |p: Point| match is_rightwards {
            true => p.x,
            false => p.y,
        };
        loop {
            let there = self.within(area).into_iter();
            let there = there.filter(|id| is_in_the_way(*id));
            let end = there.map(|id| along(self.reach[&id].corner())).max();
            let next = end.map(|end| end.saturating_add(apart));
            let Some(next) = next.filter(|next| *next > along(area.origin)) else {
                return area;
            };
            match is_rightwards {
                true => area.origin.x = next,
                false => area.origin.y = next,
            }
        }
    }
    pub fn stroke(&self, id: u64, area: Area) -> Vec<Point> {
        let Some(points) = self.ink.get(&id) else {
            return vec![];
        };
        let Some(bounds) = points.iter().map(|p| between(*p, *p)).reduce(enclose) else {
            return vec![];
        };
        let scale = |v: i32, lo: i32, len: u32, span: u32| {
            (u64::from(v.abs_diff(lo)) * u64::from(span) / u64::from(len.max(1))) as u32
        };
        points
            .iter()
            .map(|p| Point {
                x: area.origin.x.saturating_add_unsigned(scale(
                    p.x,
                    bounds.origin.x,
                    bounds.width,
                    area.width,
                )),
                y: area.origin.y.saturating_add_unsigned(scale(
                    p.y,
                    bounds.origin.y,
                    bounds.height,
                    area.height,
                )),
            })
            .collect()
    }
    pub fn hit(&self, p: Point, tolerance: i32) -> Option<u64> {
        let span = Point {
            x: tolerance,
            y: tolerance,
        };
        let area = between(minus(p, span), p.shift(span));
        self.within(area).into_iter().rev().find(|id| {
            let obj = &self.objects[id];
            let r = tolerance as f64;
            if let Some((a, b)) = self.line(obj) {
                return near(p, a, b, r);
            }
            let p = self.local(*id, p);
            let a = self.bounds[id];
            if obj.kind == Kind::Stroke {
                let points = self.stroke(*id, a);
                return points.first().is_some_and(|first| d2(*first, p) <= r * r)
                    || points.windows(2).any(|v| near(p, v[0], v[1], r));
            }
            let c = middle(a);
            let inside = |grow: f64| {
                let (w, h) = (a.width as f64 / 2. + grow, a.height as f64 / 2. + grow);
                if w <= 0. || h <= 0. {
                    return false;
                }
                let x = c.x.abs_diff(p.x) as f64 / w;
                let y = c.y.abs_diff(p.y) as f64 / h;
                match obj.kind {
                    Kind::Ellipse => x * x + y * y <= 1.,
                    Kind::Diamond => x + y <= 1.,
                    _ => x <= 1. && y <= 1.,
                }
            };
            let hollow = matches!(obj.kind, Kind::Rectangle | Kind::Ellipse | Kind::Diamond)
                && obj.text().is_empty()
                && !matches!(
                    obj.value(sketch_contract::Field::Fill),
                    Some(sketch_contract::Value::Fill(Some(_)))
                );
            inside(r) && !(hollow && inside(-r))
        })
    }
}
