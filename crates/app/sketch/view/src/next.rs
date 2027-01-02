//! The dots beside a box, each of which leads on: a press makes an arrow and the next box of its kind,
//! a drag takes the arrow where the hand lets go. A box that is made is typed into at once.
use crate::scene::{SIDES, align, covers, middle, minus, overlap, side_nearest};
use crate::{gesture::Dot, input::styled, *};
use design::spacing;
use sketch_contract::{Action, Area, End, Object, Target};

const AWAY: f32 = spacing::BLOCK as f32;
const REACH: f32 = spacing::LG as f32;
/// How far beside a box its dots and its handles take a press.
pub const ROOM: f32 = AWAY + REACH;
const LEAST_SIDE: f32 = spacing::XL as f32;
const GAP: i32 = 4 * spacing::XL as i32;
const NEXT: &str = "next";

/// Where a dot leads: on to a box that stands, or to where the next one comes to lie.
pub enum Goal {
    Stands(End),
    Next(Area),
}

fn leads_on(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Rectangle | Kind::Ellipse | Kind::Diamond | Kind::Note
    )
}

fn apart(a: Area, b: Area) -> i32 {
    let (from, to) = (minus(a.origin, b.corner()), minus(b.origin, a.corner()));
    from.x.max(to.x).max(from.y.max(to.y))
}

fn around(size: Area, at: Point) -> Area {
    Area {
        origin: Point {
            x: at.x.saturating_sub_unsigned(size.width / 2),
            y: at.y.saturating_sub_unsigned(size.height / 2),
        },
        ..size
    }
}

fn starts((id, side): Dot) -> End {
    End::Bound {
        target: Target::Object(id),
        side,
    }
}

impl Editor {
    fn is_near(&self, id: u64, p: Point) -> bool {
        let Some(area) = self.place(id) else {
            return false;
        };
        let room = (ROOM / self.lens.camera.scale) as i32;
        let (p, lo, hi) = (self.paper.scene.local(id, p), area.origin, area.corner());
        let is_within = |at: i32, lo: i32, hi: i32| {
            (lo.saturating_sub(room)..=hi.saturating_add(room)).contains(&at)
        };
        is_within(p.x, lo.x, hi.x) & is_within(p.y, lo.y, hi.y)
    }

    /// The box the hand is over, or the one it was over as long as it is beside that.
    pub fn nearest(&self, p: Point) -> Option<u64> {
        let scene = &self.paper.scene;
        let over = scene.box_at(p, |object| leads_on(object.kind));
        let left = self.dotted().filter(|id| self.is_near(*id, p));
        let is_another = |left: &u64| over.is_some_and(|over| !self.is_around(over, *left));
        left.filter(|left| !is_another(left)).or(over)
    }

    /// Whether others stand inside the box `id`, under the words it would hold.
    fn is_a_frame(&self, id: u64) -> bool {
        let scene = &self.paper.scene;
        let Some(area) = scene.reach(id) else {
            return false;
        };
        let is_words = scene.objects[&id].kind == Kind::Text;
        let is_inside = |(other, _)| (other != id) & self.is_around(id, other);
        !is_words & scene.boxes(area).any(is_inside)
    }

    fn is_around(&self, outer: u64, inner: u64) -> bool {
        let scene = &self.paper.scene;
        let reaches = scene.reach(outer).zip(scene.reach(inner));
        reaches.is_some_and(|(outer, inner)| covers(outer, inner))
    }

    fn dotted(&self) -> Option<u64> {
        let typed = match &self.panel {
            Panel::None => None,
            Panel::Text(typing) => match typing.label {
                Label::Object(id) => Some(id),
                Label::Title | Label::New(_) => return None,
            },
            _ => return None,
        };
        let hand = &self.hand;
        let is_picking = (hand.tool == Tool::Select) & !hand.space & !hand.multi;
        let is_free = is_picking & hand.gesture.is_none() & hand.join.is_none();
        let id = hand.near.or(typed)?;
        let object = self.paper.scene.objects.get(&id)?;
        let Area { width, height, .. } = self.paper.scene.area(id)?;
        let least = width.min(height) as f32 * self.lens.camera.scale;
        let has_dots = leads_on(object.kind) & (least >= LEAST_SIDE) & (self.selected.len() < 2);
        (is_free & has_dots).then_some(id)
    }

    fn is_an_entrance(&self, (id, side): Dot) -> bool {
        let scene = &self.paper.scene;
        let here = Value::End(starts((id, side)));
        scene.bound_to(id).any(|line| {
            let line = &scene.objects[&line];
            (line.kind == Kind::Arrow) & (line.value(Field::End) == Some(&here))
        })
    }

    /// The dots shown, and where each lies on the paper.
    pub fn dots(&self) -> Vec<(Dot, [f32; 2])> {
        let placed = self.dotted().and_then(|id| {
            let object = self.paper.scene.objects.get(&id)?;
            Some((id, self.place(id)?, object.rotation()))
        });
        let Some((id, area, turned)) = placed else {
            return Vec::new();
        };
        let camera = self.lens.camera;
        let center = camera.screen(middle(area));
        let dots = SIDES.map(|side| {
            let site = camera.screen(area.turned_site(side, turned));
            let [x, y] = [site[0] - center[0], site[1] - center[1]];
            let out = (x.hypot(y) + AWAY) / x.hypot(y).max(1.);
            ((id, side), [center[0] + x * out, center[1] + y * out])
        });
        let dots = dots.into_iter();
        dots.filter(|(dot, _)| !self.is_an_entrance(*dot)).collect()
    }

    pub fn dot_at(&self, [x, y]: [f32; 2]) -> Option<Dot> {
        let mut dots = self.dots().into_iter();
        let at = dots.find(|(_, [u, v])| (x - u).hypot(y - v) <= REACH)?;
        Some(at.0)
    }

    /// What the boxes `held` can line up with: every other in sight.
    pub fn others(&self, held: &Selection) -> Vec<Area> {
        let boxes = self.paper.scene.boxes(self.lens.view());
        let others = boxes.filter(|(id, _)| !held.contains(id));
        others.map(|(_, reach)| reach).collect()
    }

    /// The boxes a move holds, as far as they reach together where they stand.
    pub fn held_boxes(&self, held: &Selection) -> Option<Area> {
        let scene = &self.paper.scene;
        let is_a_box = |id: &u64| scene.objects.get(id).is_some_and(|o| o.kind.anchor());
        let boxes = held.iter().copied().filter(is_a_box).collect();
        scene.reached(&boxes)
    }

    fn lined_up(&self, area: Area, held: &Selection) -> Area {
        let off = align::off(area, &self.others(held), self.lens.tolerance());
        Area {
            origin: area.origin.shift(off),
            ..area
        }
    }

    /// Where a gesture has gone with the hand at `p`: nowhere while it only presses, and where what it
    /// moves is in line, when that is near.
    pub fn goes_to(&self, g: &Gesture, p: Point) -> Point {
        if g.is_a_press(p, self.lens.tolerance()) {
            return g.start;
        }
        let Drag::Move(held) = &g.drag else {
            return p;
        };
        let Some(stood) = self.held_boxes(held) else {
            return p;
        };
        let origin = stood.origin.shift(minus(p, g.start));
        let lined = self.lined_up(Area { origin, ..stood }, held);
        g.start.shift(minus(lined.origin, stood.origin))
    }

    /// How far the box that leads to `id` is from it, where its row goes on as it has begun.
    fn gap_before(&self, id: u64) -> Option<i32> {
        let scene = &self.paper.scene;
        let here = scene.reach(id)?;
        let before = scene.bound_to(id).find_map(|line| {
            let line = &scene.objects[&line];
            let mut ends = line.ends().map(End::bound);
            let (from, to) = (ends.next()??, ends.next()??);
            ((line.kind == Kind::Arrow) & (to == id)).then_some(from)
        });
        let gap = apart(scene.reach(before?)?, here);
        Some(gap).filter(|gap| (1..=3 * GAP).contains(gap))
    }

    fn beside(&self, (id, side): Dot) -> Option<Area> {
        let scene = &self.paper.scene;
        let (size, reach) = (scene.area(id)?, scene.reach(id)?);
        let turned = scene.objects.get(&id)?.rotation();
        let gap = self.gap_before(id).unwrap_or(GAP);
        let out = minus(size.turned_site(side, turned), middle(size));
        let is_across = out.x.unsigned_abs() >= out.y.unsigned_abs();
        let center = around(size, middle(reach)).origin;
        let (lo, hi) = (reach.origin, reach.corner());
        let after = |hi: i32| hi.saturating_add(gap);
        let before = |lo: i32, side: u32| lo.saturating_sub(gap).saturating_sub_unsigned(side);
        let (x, y) = match (is_across, out.x > 0, out.y > 0) {
            (true, true, _) => (after(hi.x), center.y),
            (true, false, _) => (before(lo.x, size.width), center.y),
            (false, _, true) => (center.x, after(hi.y)),
            (false, _, false) => (center.x, before(lo.y, size.height)),
        };
        let area = Area {
            origin: Point { x, y },
            ..size
        };
        let is_in_the_way =
            |other: u64| !self.is_around(other, id) & !scene.objects[&other].kind.connector();
        Some(scene.past(area, !is_across, gap / 2, is_in_the_way))
    }

    /// Where `dot` leads with the gesture that began on it; nowhere where the hand is back on its box.
    pub fn goal(&self, dot: Dot, g: &Gesture) -> Option<Goal> {
        let scene = &self.paper.scene;
        let from = dot.0;
        let is_open = |object: &Object| (object.id == from) | !self.is_around(object.id, from);
        let on = scene.box_at(g.at, is_open);
        if let Some(on) = on.filter(|_| g.has_moved()) {
            let end = scene.end_on(on, g.at, g.start);
            return (on != from).then_some(Goal::Stands(end));
        }
        let there = self.lined_up(around(scene.area(from)?, g.at), &Selection::new());
        let is_free = g.has_moved() & !overlap(there, scene.reach(from)?);
        match is_free {
            true => Some(Goal::Next(there)),
            false => self.beside(dot).map(Goal::Next),
        }
    }

    /// The line `dot` draws to `goal`, from end to end.
    pub fn led(&self, dot: Dot, g: &Gesture, goal: &Goal) -> Option<(Point, Point)> {
        let scene = &self.paper.scene;
        let to = match goal {
            Goal::Stands(end) => scene.point(end)?,
            Goal::Next(area) => area.site(side_nearest(*area, 0, g.start)),
        };
        Some((scene.point(&starts(dot))?, to))
    }

    fn leads_to(&self, dot: Dot, g: &Gesture, goal: &Goal) -> Batch {
        let arrow = |to| Batch::joined(Kind::Arrow, starts(dot), to, &self.style);
        let (area, object) = match (goal, self.paper.scene.objects.get(&dot.0)) {
            (Goal::Stands(end), _) => return arrow(end.clone()),
            (Goal::Next(_), None) => return Batch::default(),
            (Goal::Next(area), Some(object)) => (*area, object),
        };
        let looks = object.cells.iter().map(|cell| &cell.value);
        let looks = looks.filter(|value| styled(value.field()) & (value.field() != Field::Dash));
        let mut values = vec![Value::Area(area), Value::Dash(object.dash())];
        values.extend(looks.cloned());
        let next = Action::Add {
            name: NEXT.into(),
            kind: object.kind,
            values,
            points: Vec::new(),
        };
        let mut batch = arrow(End::Bound {
            target: Target::New(NEXT.into()),
            side: side_nearest(area, 0, g.start),
        });
        batch.actions.insert(0, next);
        batch
    }
}

impl Sketches {
    pub fn leads(&mut self, dot: Dot, g: &Gesture, cx: &mut Context<Self>) {
        let e = &self.editor;
        let Some(goal) = e.goal(dot, g) else {
            return;
        };
        self.commit(e.leads_to(dot, g, &goal), cx);
        if let Goal::Next(area) = goal {
            self.types_into_what_was_made(cx);
            if !g.has_moved() {
                self.editor.lens.brings(area);
            }
        }
    }

    pub fn types_into_what_was_made(&mut self, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let objects = &e.paper.scene.objects;
        let is_a_box = |id: &u64| objects.get(id).is_some_and(|o| o.kind.anchor());
        let Some(made) = e.selected.iter().copied().find(is_a_box) else {
            return;
        };
        e.selected = Selection::from([made]);
        e.hand.near = Some(made);
        if e.is_a_frame(made) {
            return;
        }
        e.hand.has_made = true;
        self.label(Label::Object(made), cx);
    }

    /// Opens again what the first of two presses made and the second closed.
    pub fn types_again(&mut self, cx: &mut Context<Self>) {
        if let Some(made) = self.editor.selected.first().copied() {
            self.label(Label::Object(made), cx);
        }
    }
}
