//! Input ownership starts at the drawing, never its paper-coloured surroundings.
use crate::{
    gesture::{self, TOOLS},
    scene::between,
    *,
};
use design::{spacing, width};
use sketch_contract::Area;
use view::{CursorStyle, Div, Stateful};

fn styled(field: Field) -> bool {
    matches!(
        field,
        Field::Color
            | Field::Fill
            | Field::Shade
            | Field::Dash
            | Field::Weight
            | Field::Size
            | Field::Font
    )
}

impl Editor {
    pub fn default_size(&self) -> [u32; 2] {
        [width::COLUMN as u32, width::NUMBER as u32]
    }
    fn tolerance(&self) -> i32 {
        (spacing::SM as f32 / self.camera.scale).ceil() as i32
    }
    fn local(&self, p: view::Point<Pixels>) -> [f32; 2] {
        [
            f32::from(p.x) - self.origin[0],
            f32::from(p.y) - self.origin[1],
        ]
    }
    pub fn choose(&mut self, id: u64, add: bool) {
        let group = self.paper.scene.group(id);
        if add {
            self.selected = self
                .selected
                .symmetric_difference(&group)
                .copied()
                .collect();
        } else if !self.selected.contains(&id) {
            self.selected = group;
        }
    }
    pub fn select_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.join = None;
        self.gesture = None;
        self.panel = Panel::None;
        if tool != Tool::Select {
            self.selected.clear();
        }
    }
    pub fn fit_to(&mut self, area: Option<Area>) {
        self.fit = true;
        self.target = area;
    }
    pub fn zoom(&mut self, factor: f32) {
        self.camera.zoom(self.size.map(|n| n / 2.), factor);
    }
    pub fn cursor(&self) -> CursorStyle {
        match self.gesture.as_ref().map(|g| &g.drag) {
            Some(Drag::Pan(_)) => return CursorStyle::ClosedHand,
            Some(Drag::Resize(..)) => return CursorStyle::ResizeUpLeftDownRight,
            Some(Drag::Rotate(..)) => return CursorStyle::PointingHand,
            _ => {}
        }
        match self.tool {
            _ if self.space => CursorStyle::OpenHand,
            Tool::Hand => CursorStyle::OpenHand,
            Tool::Draw(_) | Tool::Erase => CursorStyle::Crosshair,
            Tool::Select => self.grip.unwrap_or(CursorStyle::Arrow),
        }
    }
    fn aim(&mut self, local: [f32; 2]) -> bool {
        let p = self.camera.paper(local);
        let r = self.tolerance();
        let selecting = self.tool == Tool::Select && !self.space;
        let scene = &self.paper.scene;
        let hover = selecting.then(|| scene.hit(p, r)).flatten();
        let grip = selecting
            .then(|| gesture::handle(scene, &self.selected, p, r))
            .flatten()
            .map(|drag| match drag {
                Drag::Rotate(..) => CursorStyle::PointingHand,
                Drag::Reconnect(..) => CursorStyle::Crosshair,
                _ => CursorStyle::ResizeUpLeftDownRight,
            });
        let moved = (hover, grip) != (self.hover, self.grip);
        self.hover = hover;
        self.grip = grip;
        moved
    }
    pub fn cancel(&mut self) {
        if let Some(Gesture {
            drag: Drag::Pan(camera),
            ..
        }) = self.gesture.take()
        {
            self.camera = camera;
        }
        self.join = None;
        self.space = false;
    }
    fn motion(&mut self, local: [f32; 2]) {
        let r = self.tolerance();
        let Some(g) = &mut self.gesture else { return };
        if let Drag::Pan(initial) = g.drag {
            let start = initial.screen(g.start);
            self.camera.pan = std::array::from_fn(|i| initial.pan[i] + local[i] - start[i]);
        } else {
            g.motion(self.camera.paper(local), &self.paper.scene, r);
        }
    }
}
impl Sketches {
    pub fn start(&mut self, local: [f32; 2], extend: bool, double: bool, cx: &mut Context<Self>) {
        if !self.editable() {
            return;
        }
        if self.editor.panel == Panel::Text {
            self.finish_text(cx);
        }
        let e = &mut self.editor;
        if !matches!(e.panel, Panel::None | Panel::Ask) {
            e.panel = Panel::None;
        }
        e.hover = None;
        let p = e.camera.paper(local);
        let r = e.tolerance();
        let add = e.multi || extend;
        let tool = if e.space { Tool::Hand } else { e.tool };
        let hit = e.paper.scene.hit(p, r);
        let typing = double && tool == Tool::Select;
        if typing {
            self.label(hit.map(Label::Object).unwrap_or(Label::New(p)), cx);
            return;
        }
        let drag = match tool {
            Tool::Hand => Drag::Pan(e.camera),
            Tool::Erase => Drag::Erase(hit.into_iter().collect()),
            Tool::Draw(Kind::Stroke) => Drag::Ink(vec![p]),
            Tool::Draw(kind) if kind.connector() => {
                if let Some(mut g) = e.join.take() {
                    g.at = p;
                    e.gesture = Some(g);
                    cx.notify();
                    return;
                }
                Drag::Join(kind, e.paper.scene.anchor(p))
            }
            Tool::Draw(kind) => Drag::Box(kind),
            Tool::Select => {
                if let Some(handle) = gesture::handle(&e.paper.scene, &e.selected, p, r) {
                    handle
                } else if let Some(id) = hit {
                    e.choose(id, add);
                    Drag::Move(e.selected.clone())
                } else {
                    if !add {
                        e.selected.clear();
                    }
                    Drag::Marquee(e.selected.clone())
                }
            }
        };
        e.gesture = Some(Gesture {
            drag,
            since: e.number(),
            start: p,
            at: p,
        });
        cx.notify();
    }
    pub fn release(&mut self, local: [f32; 2], cx: &mut Context<Self>) {
        let e = &mut self.editor;
        e.motion(local);
        let Some(g) = e.gesture.take() else { return };
        cx.notify();
        match &g.drag {
            Drag::Marquee(initial) => {
                let ids = e
                    .paper
                    .scene
                    .within(between(g.start, g.at))
                    .into_iter()
                    .flat_map(|id| e.paper.scene.group(id))
                    .collect::<Selection>();
                e.selected = initial.symmetric_difference(&ids).copied().collect();
                return;
            }
            Drag::Join(..) if g.start == g.at => {
                e.join = Some(g);
                return;
            }
            Drag::Reconnect(..) if g.start == g.at => return,
            Drag::Box(Kind::Text) if g.start == g.at => {
                if !e.locked {
                    e.tool = Tool::Select;
                }
                self.label(Label::New(g.start), cx);
                return;
            }
            _ => {}
        }
        let write = matches!(g.drag, Drag::Box(Kind::Note | Kind::Text));
        let once = !e.locked && matches!(g.drag, Drag::Box(_) | Drag::Join(..));
        if once {
            e.tool = Tool::Select;
        }
        let batch = g.release(&e.paper.scene, &e.style, e.default_size());
        self.commit(batch, cx);
        if let Some(id) = self.editor.selected.first().filter(|_| write) {
            self.label(Label::Object(*id), cx);
        }
    }
    pub fn move_by(&mut self, delta: Point, cx: &mut Context<Self>) {
        let e = &self.editor;
        self.commit(
            Batch::move_by(&e.paper.scene, &e.selected, delta, e.number()),
            cx,
        );
    }
    pub fn erase(&mut self, cx: &mut Context<Self>) {
        self.commit(
            Batch::delete(&self.editor.selected, self.editor.number()),
            cx,
        );
        self.editor.selected.clear();
        cx.notify();
    }
    pub fn copy(&mut self) {
        let e = &mut self.editor;
        let offset = spacing::BLOCK as i32;
        let mut batch = gesture::duplicate(
            &e.paper.scene,
            &e.selected,
            Point {
                x: offset,
                y: offset,
            },
            e.number(),
            &self.session.request(),
        );
        batch.guards.clear();
        e.copy = Some(batch);
    }
    pub fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(batch) = self.editor.copy.clone() {
            self.commit(batch, cx);
            self.copy();
        }
    }
    pub fn style(&mut self, values: Vec<Value>, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let fill_given = values.iter().any(|v| v.field() == Field::Fill);
        let refill = values.iter().find_map(|v| match v {
            Value::Color(c) if !fill_given => Some(*c),
            _ => None,
        });
        for value in values.iter().filter(|v| styled(v.field())) {
            e.style.retain(|v| v.field() != value.field());
            e.style.push(value.clone());
        }
        if let Some(c) = refill {
            for v in &mut e.style {
                if let Value::Fill(Some(fill)) = v {
                    *fill = c;
                }
            }
        }
        let mut batch = Batch::default();
        for &id in &e.selected {
            let Some(o) = e.paper.scene.objects.get(&id) else {
                continue;
            };
            let mut changed: Vec<Value> = values
                .iter()
                .filter(|v| o.kind.takes(v) && o.value(v.field()) != Some(v))
                .cloned()
                .collect();
            if let (Some(c), Some(Value::Fill(Some(fill)))) = (refill, o.value(Field::Fill))
                && *fill != c
            {
                changed.push(Value::Fill(Some(c)));
            }
            batch.set(id, e.number(), changed);
        }
        cx.notify();
        self.commit(batch, cx);
    }
    pub fn align(&mut self, left: bool, cx: &mut Context<Self>) {
        let e = &self.editor;
        let scene = &e.paper.scene;
        let Some(all) = scene.covering(&e.selected) else {
            return;
        };
        let mut batch = Batch::default();
        for &id in &e.selected {
            let Some(a) = scene.area(id) else { continue };
            let delta = Point {
                x: if left {
                    all.origin.x.saturating_sub(a.origin.x)
                } else {
                    0
                },
                y: if left {
                    0
                } else {
                    all.origin.y.saturating_sub(a.origin.y)
                },
            };
            batch
                .actions
                .extend(Batch::move_by(scene, &Selection::from([id]), delta, e.number()).actions);
            batch.guards.push(sketch_contract::Guard {
                object: id,
                since: e.number(),
                fields: vec![Field::Area, Field::Start, Field::End],
            });
        }
        self.commit(batch, cx);
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let m = stroke.modifiers;
        if key == "escape" {
            let e = &mut self.editor;
            if e.panel != Panel::None {
                e.panel = Panel::None;
                e.editing = None;
                e.question.queued = false;
            } else if e.gesture.as_ref().or(e.join.as_ref()).is_some() {
                e.cancel();
            } else if !e.selected.is_empty() {
                e.selected.clear();
            } else {
                e.select_tool(Tool::Select);
            }
            window.focus("paper");
            cx.notify();
            return;
        }
        let owns_keys =
            !window.key_from_inside() && self.editor.panel == Panel::None && self.editable();
        if !owns_keys {
            return;
        }
        let e = &mut self.editor;
        if window.secondary_held(m) {
            match key {
                "z" => self.reverse(m.shift, cx),
                "c" => self.copy(),
                "v" => self.paste(cx),
                "d" => {
                    self.copy();
                    self.paste(cx)
                }
                "a" => e.selected = e.paper.scene.objects.keys().copied().collect(),
                _ => return,
            }
        } else if let Some((tool, ..)) = TOOLS.iter().find(|(_, _, _, k)| *k == key) {
            e.select_tool(*tool);
        } else {
            match key {
                "q" => e.locked = !e.locked,
                "space" => e.space = true,
                "backspace" | "delete" => self.erase(cx),
                "left" | "right" | "up" | "down" => self.move_by(
                    Point {
                        x: i32::from(key == "right") - i32::from(key == "left"),
                        y: i32::from(key == "down") - i32::from(key == "up"),
                    },
                    cx,
                ),
                "enter" => {
                    if let Some(id) = e.selected.first().copied() {
                        self.label(Label::Object(id), cx)
                    } else {
                        e.panel = Panel::Objects;
                    }
                }
                _ => return,
            }
        }
        cx.notify();
    }
    pub fn interactive(
        &self,
        paper: Stateful<Div>,
        touch: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if !self.editable() {
            return paper;
        }
        let mut paper = paper
            .focusable()
            .tab_index(0)
            .on_key_down(cx.listener(|v, event: &KeyDownEvent, w, cx| {
                v.key(event, w, cx);
                if v.editor.panel == Panel::Text {
                    v.focus_editor(w);
                }
            }))
            .on_key_up(cx.listener(|v, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key.as_str() == "space" {
                    v.editor.space = false;
                    cx.notify();
                }
            }));
        if !self.session.inline {
            paper = paper
                .on_scroll_wheel(cx.listener(|v, event: &ScrollEvent, w, cx| {
                    let e = &mut v.editor;
                    if e.gesture.is_some() {
                        return;
                    }
                    let delta = event.delta.pixel_delta(w.rem_size());
                    let zoom = w.secondary_held(event.modifiers) || event.modifiers.control;
                    if zoom {
                        let factor = (f32::from(delta.y) / e.size[1].max(1.)).exp();
                        e.camera.zoom(e.local(event.position), factor);
                    } else {
                        e.camera.pan[0] += f32::from(delta.x);
                        e.camera.pan[1] += f32::from(delta.y);
                    }
                    cx.notify();
                }))
                .on_pinch(cx.listener(|v, event: &PinchEvent, _, cx| {
                    let e = &mut v.editor;
                    e.camera.zoom(e.local(event.position), 1. + event.delta);
                    cx.notify();
                }));
        }
        if touch {
            paper = paper.on_click(cx.listener(|v, event: &ClickEvent, w, cx| {
                w.focus("paper");
                let local = v.editor.local(event.position());
                v.start(local, false, event.click_count() == 2, cx);
                v.release(local, cx);
                v.focus_editor(w);
            }));
            if !self.session.cancel {
                return paper;
            }
            paper = paper
                .on_aux_click(cx.listener(|v, event: &ClickEvent, w, cx| {
                    w.focus("paper");
                    v.start(v.editor.local(event.position()), false, false, cx);
                }))
                .on_press_cancel(cx.listener(|v, _, _, cx| {
                    v.editor.cancel();
                    cx.notify();
                }));
        } else {
            paper = paper.on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, event: &MouseDownEvent, w, cx| {
                    w.focus("paper");
                    v.start(
                        v.editor.local(event.position),
                        event.modifiers.shift,
                        event.click_count == 2,
                        cx,
                    );
                    v.focus_editor(w);
                }),
            );
        }
        paper
            .on_mouse_move(cx.listener(|v, event: &MouseMoveEvent, _, cx| {
                let e = &mut v.editor;
                let local = e.local(event.position);
                if e.gesture.is_some() {
                    e.motion(local);
                    cx.notify();
                } else if e.aim(local) {
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, event: &MouseUpEvent, _, cx| {
                    v.release(v.editor.local(event.position), cx)
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v, event: &MouseUpEvent, _, cx| {
                    v.release(v.editor.local(event.position), cx)
                }),
            )
    }
}
