//! A board worked by keys: Enter does with the tool in hand what a press on the paper does, a
//! connection picks its ends from the list of objects, and the keys follow what a press opened.
use crate::scene::{Scene, middle, minus};
use crate::*;
use design::spacing;
use sketch_contract::{Area, End, Side, Target};
use std::mem::discriminant;
use view::Modifiers;

pub const OBJECTS: &str = "objects";
const NOTHING_TO_JOIN: &str = "Connecting needs two shapes on the board.";
const NEEDS_A_POINTER: &str = "Drawing by hand and the eraser need a pointer. Enter places shapes.";

fn facing(scene: &Scene, id: u64, there: Point) -> End {
    let area = scene.area(id).unwrap_or(Area {
        origin: there,
        width: 0,
        height: 0,
    });
    let away = minus(scene.local(id, there), middle(area));
    let across = away.x.unsigned_abs() >= away.y.unsigned_abs();
    let side = match (across, away.x > 0, away.y > 0) {
        (true, true, _) => Side::Right,
        (true, false, _) => Side::Left,
        (false, _, true) => Side::Bottom,
        (false, _, false) => Side::Top,
    };
    End::Bound {
        target: Target::Object(id),
        side,
    }
}

impl Editor {
    pub fn joins_from(&self) -> Option<u64> {
        match &self.hand.join.as_ref()?.drag {
            Drag::Join(_, from) => from.bound(),
            _ => None,
        }
    }

    pub fn listed(&self) -> Vec<u64> {
        let scene = &self.paper.scene;
        let from = self.joins_from();
        let ends = matches!(self.panel, Panel::Ends);
        let offered = scene.order.iter().copied().filter(|id| {
            let joins = scene.objects[id].kind.anchor() & (from != Some(*id));
            joins | !ends
        });
        offered.collect()
    }

    fn free_place(&self) -> Point {
        let scene = &self.paper.scene;
        let [width, height] = self.default_size();
        let shown = self
            .lens
            .camera
            .paper(self.lens.sheet.size.map(|side| side / 2.));
        let mut area = Area {
            origin: Point {
                x: shown.x.saturating_sub_unsigned(width / 2),
                y: shown.y.saturating_sub_unsigned(height / 2),
            },
            width,
            height,
        };
        loop {
            let over = scene.within(area).into_iter();
            let end = over.filter_map(|id| Some(scene.area(id)?.corner().x)).max();
            let next = end.map(|end| end.saturating_add(spacing::BLOCK as i32));
            let Some(next) = next.filter(|next| *next > area.origin.x) else {
                return area.origin;
            };
            area.origin.x = next;
        }
    }

    fn shows_the_chosen(&mut self) {
        let chosen = self.paper.scene.covering(&self.selected);
        if let Some(area) = chosen.filter(|area| !self.lens.shows(*area)) {
            self.fit_to(Some(area));
        }
    }
}

impl Sketches {
    pub fn enters(&mut self, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        if !e.panel.is_none() {
            return;
        }
        match e.hand.tool {
            Tool::Draw(kind) if kind.connector() => {
                e.panel = Panel::Ends;
                if e.listed().len() < 2 {
                    e.panel = Panel::None;
                    e.notice = Some(Notice::Said(NOTHING_TO_JOIN.to_owned()));
                }
            }
            Tool::Draw(Kind::Stroke) | Tool::Erase => {
                e.notice = Some(Notice::Said(NEEDS_A_POINTER.to_owned()));
            }
            Tool::Draw(kind) => {
                let at = e.free_place();
                let since = e.number();
                let placed = Gesture {
                    drag: Drag::Box(kind),
                    since,
                    start: at,
                    at,
                };
                self.let_go_of(placed, cx);
                self.editor.shows_the_chosen();
            }
            Tool::Select | Tool::Hand => match e.selected.first().copied() {
                Some(id) => self.label(Label::Object(id), cx),
                None => e.panel = Panel::Objects,
            },
        }
        cx.notify();
    }

    pub fn picks(&mut self, id: u64, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        if matches!(e.panel, Panel::Ends) {
            return self.ends_at(id, cx);
        }
        e.selected = e.paper.scene.group(id);
        e.panel = Panel::None;
        e.fit_to(e.paper.scene.area(id));
    }

    pub fn adds(&mut self, id: u64, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        if matches!(e.panel, Panel::Objects) {
            e.choose(id, true);
            cx.notify();
        }
    }

    fn ends_at(&mut self, id: u64, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let scene = &e.paper.scene;
        let Some(here) = scene.area(id).map(middle) else {
            return;
        };
        let Some(join) = e.hand.join.take() else {
            let Tool::Draw(kind) = e.hand.tool else {
                return;
            };
            e.hand.join = Some(Gesture {
                drag: Drag::Join(kind, facing(scene, id, here)),
                since: e.number(),
                start: here,
                at: here,
            });
            return;
        };
        let Drag::Join(kind, from) = join.drag else {
            return;
        };
        let there = from.bound().and_then(|from| scene.area(from)).map(middle);
        let from = match from.bound() {
            Some(from) => facing(scene, from, here),
            None => from,
        };
        let to = facing(scene, id, there.unwrap_or(join.start));
        let batch = Batch::joined(kind, from, to, &e.style);
        e.panel = Panel::None;
        if !e.hand.locked {
            e.hand.tool = Tool::Select;
        }
        self.commit(batch, cx);
    }

    pub fn arrow(&mut self, key: &str, held: Modifiers, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let by = match held.shift {
            true => spacing::BLOCK as i32,
            false => 1,
        };
        let along = |more: &str, less: &str| i32::from(key == more) - i32::from(key == less);
        let towards = [along("right", "left"), along("down", "up")];
        if e.selected.is_empty() {
            let step = match held.shift {
                true => e.lens.sheet.size,
                false => e.default_size().map(|side| side as f32),
            };
            let pan = e.lens.camera.pan;
            e.lens.camera.pan = std::array::from_fn(|i| pan[i] - step[i] * towards[i] as f32);
            return;
        }
        let [x, y] = towards.map(|towards| towards * by);
        if held.shift & held.alt {
            let batch = Batch::grow_by(&e.paper.scene, &e.selected, [x, y]);
            return self.commit(batch, cx);
        }
        self.move_by(Point { x, y }, cx);
    }

    pub fn presses(
        &mut self,
        pressed: &ClickEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        self.finish_text(cx);
        let stood = |v: &Self| {
            let place = (v.session.route.clone(), v.editable());
            (discriminant(&v.editor.panel), place)
        };
        let (panel, place) = stood(self);
        act(self, cx);
        cx.notify();
        if !matches!(pressed, ClickEvent::Keyboard(_)) {
            return self.focus_editor(w);
        }
        let is_making = matches!(self.creating, Creating::Sent(_));
        let (panel_now, place_now) = stood(self);
        if is_making | (place_now != place) {
            self.keys_owed.owe(());
        } else if panel_now != panel {
            self.keys_follow(w);
        }
    }

    pub fn keys_follow(&self, w: &mut Window) {
        let is_asked = !self.editor.question.locked() && self.editor.question.choosing.is_none();
        match self.editor.panel {
            Panel::None | Panel::Text(_) => self.focus_editor(w),
            Panel::Ask if is_asked => self.focus_editor(w),
            Panel::Objects | Panel::Ends => w.focus(OBJECTS),
            Panel::Ask | Panel::More | Panel::Style | Panel::History(_) => w.focus("dismiss"),
        }
    }

    pub fn settle_keys(&mut self, w: &mut Window) {
        let is_making = matches!(self.creating, Creating::Sent(_));
        let place = match self.session.route.board {
            Some(_) if self.editable() => "paper",
            Some(_) if self.offers_editing() => "edit",
            None if !is_making => "create",
            _ => return,
        };
        if self.keys_owed.to().is_some() {
            self.keys_owed.end();
            w.focus(place);
        }
    }
}
